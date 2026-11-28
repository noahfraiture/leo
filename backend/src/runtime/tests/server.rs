use super::*;
use rustix::process::test_kill_process;

// A real loopback child exercising the same readiness and authentication exchange as llama-server.
const FIXTURE: &str = r#"
import http.server, json, os, sys
class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path != '/v1/models' or self.headers.get('Authorization') != 'Bearer ' + os.environ['LLAMA_API_KEY']:
            self.send_error(401)
            return
        self.send_response(200)
        self.end_headers()
        self.wfile.write(json.dumps({'data': [{'id': sys.argv[1]}]}).encode())
server = http.server.HTTPServer(('127.0.0.1', 0), Handler)
print('listening on http://127.0.0.1:' + str(server.server_port), file=sys.stderr, flush=True)
server.serve_forever()
"#;

fn fixture(alias: &str) -> Command {
    let mut command = Command::new("python3");
    command.args(["-c", FIXTURE, alias]);
    command
}

#[tokio::test]
async fn verified_server_is_reused_without_files_or_network_until_shutdown() {
    let cache = tempfile::tempdir().unwrap();
    let runtime = ManagedRuntime::new(cache.path().into());
    let preset = ModelPreset::FastPreview;
    let first = runtime
        .launch(fixture(preset.served_model()), preset)
        .await
        .unwrap();
    let second = runtime
        .provider(preset, |_| panic!("already running"))
        .await
        .unwrap();
    assert_eq!(first, second);
    let pid = Pid::from_child(&runtime.state().server.as_ref().unwrap().child);
    runtime.shutdown();
    assert_eq!(test_kill_process(pid), Err(rustix::io::Errno::SRCH));
    assert!(matches!(
        runtime.provider(preset, |_| {}).await,
        Err(ServerError::ShuttingDown)
    ));
}

#[tokio::test]
async fn unexpected_model_fails_startup_and_allows_a_clean_retry() {
    let cache = tempfile::tempdir().unwrap();
    let runtime = ManagedRuntime::new(cache.path().into());
    let preset = ModelPreset::Standard;
    assert!(matches!(
        runtime.launch(fixture("different"), preset).await,
        Err(ServerError::UnverifiedModel)
    ));
    assert!(runtime.state().server.is_none());
    assert!(
        runtime
            .launch(fixture(preset.served_model()), preset)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn shutdown_can_reap_a_child_that_is_still_loading() {
    let cache = tempfile::tempdir().unwrap();
    let runtime = ManagedRuntime::new(cache.path().into());
    let mut sleeper = Command::new("sleep");
    sleeper.arg("30");
    let launch = runtime.launch(sleeper, ModelPreset::Standard);
    let shutdown = async {
        loop {
            let pid = runtime
                .state()
                .server
                .as_ref()
                .map(|server| Pid::from_child(&server.child));
            if let Some(pid) = pid {
                runtime.shutdown();
                assert_eq!(test_kill_process(pid), Err(rustix::io::Errno::SRCH));
                return;
            }
            tokio::task::yield_now().await;
        }
    };
    let (result, ()) = tokio::join!(launch, shutdown);
    assert!(matches!(result, Err(ServerError::ShuttingDown)));
}
