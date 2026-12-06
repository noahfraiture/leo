//! Feature-gated launcher and UI driver for the desktop operator-flow E2E.

use std::{
    fs,
    net::{Ipv4Addr, TcpListener},
    path::PathBuf,
};

use backend::model::ProviderConnection;
use dioxus::{desktop::DesktopContext, prelude::*};

use crate::{
    inference::{DesktopModels, ModelConfiguration},
    preview::PreviewAddresses,
    settings::SettingsStore,
};

#[cfg(target_os = "macos")]
mod mouse;

/// Launches the desktop against the E2E-owned settings file.
pub fn launch(settings_path: PathBuf) {
    let default_data_root = settings_path
        .parent()
        .expect("E2E settings path should have a parent")
        .join("default-data");
    let fixture_path = settings_path.with_file_name("inference-fixture.json");
    let models = read_model_fixture(&fixture_path).expect("invalid desktop test inference fixture");
    // This scenario deliberately keeps its own HTTP port occupied through desktop startup.
    let occupied = (std::env::var("LEO_DESKTOP_E2E_SCENARIO").as_deref()
        == Ok(RECORD_WITHOUT_PREVIEW_SCENARIO))
    .then(|| TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("occupy a fixture preview port"));
    let http_port = occupied.as_ref().map_or(0, |listener| {
        listener
            .local_addr()
            .expect("read fixture preview port")
            .port()
    });
    crate::desktop::launch_with_store(
        SettingsStore::new(settings_path, default_data_root),
        models,
        PreviewAddresses::loopback(http_port, 0),
    );
}

const COMPLETE_ANALYSIS_SCENARIO: &str = "complete-analysis";
const SETTINGS_TEXT_SCENARIO: &str = "settings-text";
const CAMERA_EVENTS_SCENARIO: &str = "camera-events";
const ANALYSIS_RECOVERY_SCENARIO: &str = "analysis-recovery";
const RECORD_WITHOUT_PREVIEW_SCENARIO: &str = "record-without-preview";
const RECORDING_REHEARSAL_SCENARIO: &str = "recording-rehearsal";
const SAVE_PRESET_SCENARIO: &str = "save-preset";
const RELOAD_PRESET_SCENARIO: &str = "reload-preset";
const ANALYZE_EXISTING_SCENARIO: &str = "analyze-existing";
const EXERCISE_RECOVERY_SCENARIO: &str = "exercise-recovery";
const EXERCISE_PREPARATION_SCENARIO: &str = "exercise-preparation";
const DRIVER_SCRIPT: &str = include_str!("e2e/driver.js");

/// Drives the mounted production UI when the E2E result paths are configured.
#[component]
pub fn DesktopE2eDriver() -> Element {
    let desktop = consume_context::<DesktopContext>();
    let mut operator = consume_context::<Signal<crate::operator::OperatorState>>();
    use_hook(move || {
        let ready_path = environment_path("LEO_DESKTOP_E2E_READY")?;
        let result_path = environment_path("LEO_DESKTOP_E2E_RESULT")?;
        if let Err(error) = fs::write(&ready_path, b"ready\n") {
            tracing::error!(path = %ready_path.display(), %error, "desktop E2E ready handshake failed");
        }

        let configured_scenario = std::env::var("LEO_DESKTOP_E2E_SCENARIO").ok();
        let Some(scenario) = selected_driver_scenario(configured_scenario.as_deref()) else {
            if let Err(error) = fs::write(&result_path, b"error: unknown desktop E2E scenario\n") {
                tracing::error!(path = %result_path.display(), %error, "desktop E2E result write failed");
            }
            desktop.close();
            return None;
        };

        Some(spawn(async move {
            let preview_program =
                serde_json::to_string(include_str!("components/camera/reader.js"))
                    .expect("preview program serializes");
            let script = format!(
                "const previewReaderProgram = {preview_program};\n{}\n{}\n{}\n{}\n{}",
                include_str!("e2e/preview_lifecycle.js"),
                include_str!("media/pixel_probe.js"),
                include_str!("e2e/footage.js"),
                include_str!("e2e/editing.js"),
                DRIVER_SCRIPT
            );
            let mut driver = document::eval(&script);
            // Cargo test does not run dx's asset linker. Supply the same CSS the desktop bundle ships.
            let stylesheet = fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/tailwind.css"),
            )
            .expect("generate the desktop stylesheet with just css before running the native E2E");
            let mut result = match driver.send((scenario, stylesheet, cfg!(target_os = "macos"))) {
                Ok(()) => driver
                    .recv::<String>()
                    .await
                    .unwrap_or_else(|error| format!("error: desktop E2E driver failed: {error}")),
                Err(error) => format!("error: desktop E2E driver failed to start: {error}"),
            };
            #[cfg(target_os = "macos")]
            if result == "click-playback-control" && scenario == COMPLETE_ANALYSIS_SCENARIO {
                result = match driver.recv::<[f64; 2]>().await {
                    Ok(point) => match mouse::click(&desktop, point).await {
                        Ok(()) => driver
                            .recv::<String>()
                            .await
                            .unwrap_or_else(|e| format!("error: {e}")),
                        Err(error) => format!("error: {error}"),
                    },
                    Err(error) => format!("error: no location for the playback control: {error}"),
                };
            }
            if result == "inject-metadata-failure" && scenario == RECORD_WITHOUT_PREVIEW_SCENARIO {
                {
                    let mut state = operator.write();
                    if let crate::operator::SessionRunState::Active {
                        controller: Some(controller),
                        ..
                    } = &mut state.session
                    {
                        controller
                            .fail_writes_for_test()
                            .expect("inject metadata write failure into disposable E2E session");
                    }
                }
                result = match driver.send("metadata writes disabled") {
                    Ok(()) => driver
                        .recv::<String>()
                        .await
                        .unwrap_or_else(|error| format!("error: {error}")),
                    Err(error) => format!("error: {error}"),
                };
            }
            if let Some(path) = environment_path("LEO_DESKTOP_E2E_PIXEL_RESULT") {
                let mut inspection =
                    document::eval("dioxus.send(globalThis.leoPlaybackDiagnostics ?? null)");
                if let Ok(value) = inspection.recv::<serde_json::Value>().await
                    && !value.is_null()
                {
                    fs::write(
                        path,
                        serde_json::to_vec_pretty(&value).expect("pixel report serializes"),
                    )
                    .expect("write requested pixel diagnostic");
                }
            }
            if let Err(error) = fs::write(&result_path, result) {
                tracing::error!(path = %result_path.display(), %error, "desktop E2E result write failed");
            }
            desktop.close();
        }))
    });
    rsx! {}
}

fn selected_driver_scenario(configured: Option<&str>) -> Option<&'static str> {
    match configured.unwrap_or(COMPLETE_ANALYSIS_SCENARIO) {
        COMPLETE_ANALYSIS_SCENARIO => Some(COMPLETE_ANALYSIS_SCENARIO),
        SETTINGS_TEXT_SCENARIO => Some(SETTINGS_TEXT_SCENARIO),
        CAMERA_EVENTS_SCENARIO => Some(CAMERA_EVENTS_SCENARIO),
        ANALYSIS_RECOVERY_SCENARIO => Some(ANALYSIS_RECOVERY_SCENARIO),
        RECORD_WITHOUT_PREVIEW_SCENARIO => Some(RECORD_WITHOUT_PREVIEW_SCENARIO),
        RECORDING_REHEARSAL_SCENARIO => Some(RECORDING_REHEARSAL_SCENARIO),
        SAVE_PRESET_SCENARIO => Some(SAVE_PRESET_SCENARIO),
        RELOAD_PRESET_SCENARIO => Some(RELOAD_PRESET_SCENARIO),
        ANALYZE_EXISTING_SCENARIO => Some(ANALYZE_EXISTING_SCENARIO),
        EXERCISE_RECOVERY_SCENARIO => Some(EXERCISE_RECOVERY_SCENARIO),
        EXERCISE_PREPARATION_SCENARIO => Some(EXERCISE_PREPARATION_SCENARIO),
        _ => None,
    }
}

fn environment_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Only the disposable desktop test launcher reads connection details. The production launcher owns its runtime.
fn read_model_fixture(path: &std::path::Path) -> Result<DesktopModels, &'static str> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fixture {
        provider: ProviderConnection,
        profile: backend::model::ModelProfile,
        evidence: backend::analysis::EvidencePolicy,
    }
    let data = fs::read(path).map_err(|_| "could not read the test fixture")?;
    let fixture: Fixture = serde_json::from_slice(&data).map_err(|_| "invalid test fixture")?;
    let proxy_configured = [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ]
    .iter()
    .any(|name| std::env::var(name).is_ok_and(|value| !value.trim().is_empty()));
    let no_proxy = std::env::var("NO_PROXY")
        .or_else(|_| std::env::var("no_proxy"))
        .ok();
    if !provider_configuration_is_safe(
        &fixture.provider,
        std::env::var("LEO_E2E_REAL_OPENAI").ok().as_deref(),
        std::env::var("LEO_RUN_PAID_OPENAI_TEST").ok().as_deref(),
    ) || !loopback_proxy_is_bypassed(
        &fixture.provider.base_url,
        proxy_configured,
        no_proxy.as_deref(),
    ) {
        return Err("desktop E2E provider safety gate rejected the connection");
    }
    let model = fixture
        .profile
        .resolve(std::slice::from_ref(&fixture.provider))
        .map_err(|_| "invalid test model")?;
    Ok(DesktopModels::Fixture(std::sync::Arc::new((
        ModelConfiguration {
            model,
            execution: backend::model::ExecutionPolicy {
                request_timeout_seconds: 30,
                ..Default::default()
            },
            evidence: fixture.evidence,
        },
        fixture.provider,
    ))))
}

fn provider_configuration_is_safe(
    provider: &ProviderConnection,
    real_openai: Option<&str>,
    paid_openai: Option<&str>,
) -> bool {
    if provider.snapshot().is_err() {
        return false;
    }
    let Ok(url) = url::Url::parse(&provider.base_url) else {
        return false;
    };
    let local = match url.host() {
        Some(url::Host::Ipv4(address)) => address.is_loopback(),
        Some(url::Host::Ipv6(address)) => address.is_loopback(),
        _ => false,
    };
    local
        || (url.as_str().trim_end_matches('/') == "https://api.openai.com/v1"
            && !provider.api_key.trim().is_empty()
            && real_openai == Some("1")
            && paid_openai == Some("1"))
}

fn loopback_proxy_is_bypassed(
    base_url: &str,
    proxy_configured: bool,
    no_proxy: Option<&str>,
) -> bool {
    base_url.trim_end_matches('/') == "https://api.openai.com/v1"
        || !proxy_configured
        || no_proxy.is_some_and(|value| value.split(',').any(|entry| entry.trim() == "*"))
}

#[cfg(test)]
#[path = "e2e/tests.rs"]
mod tests;
