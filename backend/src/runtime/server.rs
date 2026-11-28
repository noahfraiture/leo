//! Owns one local server process and resolves its temporary address for the current task.
use std::{
    env, io,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process};
use tokio::sync::{Mutex as AsyncMutex, oneshot};
use uuid::Uuid;

use super::{ModelFiles, ModelPreset, ServerError, ensure_model};
use crate::model::{ProviderConnection, Transport};

/// Short-lived progress for the instructor operation awaiting a local provider.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeStatus {
    Preparing,
    Downloading { completed: u64, total: u64 },
    Loading,
}

/// Starts inference on demand. The desktop's inference gate holds one preset for an entire task.
pub struct ManagedRuntime {
    model_root: PathBuf,
    startup: Arc<AsyncMutex<()>>,
    // Shutdown can take ownership of a child even while startup awaits weights or a response.
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    closed: bool,
    server: Option<Server>,
}

struct Server {
    child: Child,
    preset: ModelPreset,
    connection: Option<ProviderConnection>,
}

impl ManagedRuntime {
    pub fn new(model_root: PathBuf) -> Self {
        Self {
            model_root,
            startup: Arc::default(),
            state: Arc::default(),
        }
    }

    /// Returns an authenticated loopback address after verifying the server's model identity.
    pub async fn provider(
        &self,
        preset: ModelPreset,
        mut report: impl FnMut(RuntimeStatus),
    ) -> Result<ProviderConnection, ServerError> {
        let admission = self.startup.clone().lock_owned().await;
        // Switching presets involves a bounded, synchronous child shutdown. Keep that wait
        // off the UI executor while retaining shutdown ownership until the child is reaped.
        let state = self.state.clone();
        // The worker keeps admission if the requesting future is cancelled during retirement.
        let (_startup, reused) = tokio::task::spawn_blocking(move || {
            let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
            if state.closed {
                return Err(ServerError::ShuttingDown);
            }
            if let Some(server) = &mut state.server
                && server.preset == preset
                && server.child.try_wait()?.is_none()
                && let Some(connection) = &server.connection
            {
                return Ok((admission, Some(connection.clone())));
            }
            state.server.take();
            Ok((admission, None))
        })
        .await
        .map_err(io::Error::other)??;
        if let Some(connection) = reused {
            return Ok(connection);
        }
        let executable = executable()?;
        report(RuntimeStatus::Preparing);
        let files = ensure_model(&self.model_root, preset, |completed, total| {
            report(RuntimeStatus::Downloading { completed, total });
        })
        .await?;
        report(RuntimeStatus::Loading);
        self.launch(command(&executable, preset, &files), preset)
            .await
    }

    /// Seal admission and synchronously stop and reap the owned process on window shutdown.
    pub fn shutdown(&self) {
        let mut state = self.state();
        state.closed = true;
        state.server.take();
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn launch(
        &self,
        mut command: Command,
        preset: ModelPreset,
    ) -> Result<ProviderConnection, ServerError> {
        let key = Uuid::new_v4().to_string();
        let stderr = {
            let mut state = self.state();
            if state.closed {
                return Err(ServerError::ShuttingDown);
            }
            let mut child = command
                .env("LLAMA_API_KEY", &key)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()?;
            let stderr = child.stderr.take().expect("requested piped stderr");
            state.server = Some(Server {
                child,
                preset,
                connection: None,
            });
            stderr
        };
        // An error or cancellation after spawn must also stop the unverified process.
        let mut pending = PendingLaunch {
            runtime: self,
            ready: false,
        };
        let (sender, receiver) = oneshot::channel();
        thread::Builder::new()
            .name("leo-model-listener".into())
            .spawn(move || read_listener(stderr, sender))?;
        let port = tokio::time::timeout(Duration::from_secs(300), receiver)
            .await
            .map_err(|_| ServerError::LoadTimeout)?
            .map_err(|_| {
                let mut state = self.state();
                if state.closed {
                    ServerError::ShuttingDown
                } else {
                    let status = state
                        .server
                        .as_mut()
                        .and_then(|server| server.child.try_wait().ok().flatten())
                        .map_or_else(String::new, |status| format!(" ({status})"));
                    ServerError::Exited(status)
                }
            })?;
        let connection = ProviderConnection {
            id: ModelPreset::PROVIDER_ID.into(),
            name: "Leo local runtime".into(),
            base_url: format!("http://127.0.0.1:{port}/v1"),
            transport: Transport::ChatCompletions,
            api_key: key,
        };
        verify_model(&connection, preset).await?;
        let mut state = self.state();
        let server = state.server.as_mut().ok_or(ServerError::ShuttingDown)?;
        server.connection = Some(connection.clone());
        pending.ready = true;
        Ok(connection)
    }
}

struct PendingLaunch<'a> {
    runtime: &'a ManagedRuntime,
    ready: bool,
}

impl Drop for PendingLaunch<'_> {
    fn drop(&mut self) {
        if !self.ready {
            self.runtime.state().server.take();
        }
    }
}

fn executable() -> Result<PathBuf, ServerError> {
    let app = env::current_exe()?;
    let folder = app.parent().ok_or(ServerError::MissingRuntime)?;
    #[cfg(target_os = "macos")]
    let folder = folder.join("../Resources");
    let bundled = folder.join("leo-runtime/llama-server");
    if bundled.is_file() {
        return Ok(bundled);
    }
    #[cfg(debug_assertions)]
    {
        let target = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(option_env!("CARGO_TARGET_DIR").unwrap_or("target"));
        let dev = target.join("leo-runtime/current/llama-server");
        if dev.is_file() {
            return Ok(dev);
        }
    }
    Err(ServerError::MissingRuntime)
}

fn command(executable: &Path, preset: ModelPreset, files: &ModelFiles) -> Command {
    let mut command = Command::new(executable);
    #[cfg(target_os = "linux")]
    if Path::new("/etc/NIXOS").exists()
        && let Some(loader) = env::var_os("NIX_LD")
    {
        // Stock NixOS does not install an ELF interpreter at the usual FHS location.
        command = Command::new(loader);
        if let Some(libraries) = env::var_os("NIX_LD_LIBRARY_PATH") {
            command.arg("--library-path").arg(libraries);
        }
        command.arg(executable);
    }
    // The binary's dynamic backends and vision encoder come from our package.
    command.current_dir(executable.parent().expect("absolute runtime executable"));
    // Keep unrelated llama.cpp/router settings in a developer's shell out of the owned process.
    for (key, _) in env::vars_os() {
        if key
            .to_str()
            .is_some_and(|key| key.starts_with("LLAMA_") || key.starts_with("AIP_"))
        {
            command.env_remove(key);
        }
    }
    command
        .arg("--model")
        .arg(&files.weights)
        .arg("--mmproj")
        .arg(&files.projector)
        .args([
            "--alias",
            preset.served_model(),
            "--host",
            "127.0.0.1",
            "--port",
            "0",
        ])
        .args([
            "--parallel",
            "1",
            "--ctx-size",
            "65536",
            "--offline",
            "--no-ui",
            "--log-colors",
            "off",
        ]);
    match preset {
        // Leave room for the structured answer within the 12,000-token response limit.
        ModelPreset::Standard => command.args(["--reasoning-budget", "4096"]),
        // Qwen's non-thinking settings limit repetitive output on short visual tasks.
        ModelPreset::FastPreview => command.args([
            "--reasoning",
            "off",
            "--temp",
            "0.7",
            "--top-p",
            "0.8",
            "--top-k",
            "20",
            "--min-p",
            "0",
            "--presence-penalty",
            "1.5",
        ]),
    };
    command
}

fn read_listener(stderr: impl io::Read, sender: oneshot::Sender<u16>) {
    let mut reader = BufReader::new(stderr);
    let mut line = String::new();
    // The pinned binary announces the OS-assigned port after loading the model and encoder.
    while reader.read_line(&mut line).is_ok_and(|n| n > 0) {
        if let Some((_, address)) = line.split_once("listening on http://127.0.0.1:")
            && let Ok(port) = address.trim().parse::<u16>()
            && port != 0
        {
            let _ = sender.send(port);
            // Discard subsequent logs. They can include request details and must not fill the pipe.
            let _ = io::copy(&mut reader, &mut io::sink());
            return;
        }
        line.clear();
    }
}

async fn verify_model(
    connection: &ProviderConnection,
    preset: ModelPreset,
) -> Result<(), ServerError> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|_| ServerError::UnverifiedModel)?;
    let response = client
        .get(format!("{}/models", connection.base_url))
        .bearer_auth(&connection.api_key)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| ServerError::UnverifiedModel)?;
    let body = response
        .bytes()
        .await
        .map_err(|_| ServerError::UnverifiedModel)?;
    let models: serde_json::Value =
        serde_json::from_slice(&body).map_err(|_| ServerError::UnverifiedModel)?;
    if models["data"].as_array().is_some_and(|models| {
        models
            .iter()
            .any(|model| model["id"].as_str() == Some(preset.served_model()))
    }) {
        Ok(())
    } else {
        Err(ServerError::UnverifiedModel)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if self.child.try_wait().is_ok_and(|status| status.is_some()) {
            return;
        }
        let _ = kill_process(Pid::from_child(&self.child), Signal::TERM);
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if self.child.try_wait().is_ok_and(|status| status.is_some()) {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        if let Err(error) = self.child.wait() {
            tracing::error!(%error, "could not reap local model process");
        }
    }
}

#[cfg(test)]
#[path = "tests/server.rs"]
mod tests;
