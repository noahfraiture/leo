//! Shared process fixtures for the recorder and segment tests.

use rustix::{
    io::Errno,
    process::{Pid, test_kill_process},
};

static PROCESS_TEST: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Prevents fake recorder processes from exhausting the host scheduler during parallel tests.
pub async fn process_test_guard() -> tokio::sync::MutexGuard<'static, ()> {
    PROCESS_TEST.lock().await
}

pub fn blocking_process_test_guard() -> tokio::sync::MutexGuard<'static, ()> {
    PROCESS_TEST.blocking_lock()
}

/// Probe a fixture child by PID without sending a signal. Only ESRCH proves it is gone.
pub fn process_exists(pid: &str) -> bool {
    let raw: i32 = pid.trim().parse().expect("expected a fixture PID");
    assert!(raw > 0, "invalid fixture PID {raw}");
    match test_kill_process(Pid::from_raw(raw).unwrap()) {
        Ok(()) => true,
        Err(Errno::SRCH) => false,
        Err(error) => panic!("could not check fixture PID {raw}: {error}"),
    }
}
