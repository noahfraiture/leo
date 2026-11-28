use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dioxus::prelude::*;

use super::selected_camera::SelectedCameraControls;
use crate::operator::{self, OperatorState, SessionRunState};

/// Session actions and the selected camera's controls beside the live previews.
#[component]
pub fn RecordingControls() -> Element {
    let operator = use_context::<Signal<OperatorState>>();
    let state = operator.read();
    let idle = matches!(state.session, SessionRunState::Idle);
    let active = matches!(state.session, SessionRunState::Active { .. });
    let (status, folder_label, directory) = match &state.session {
        SessionRunState::Idle => ("Session idle", "Session root", &state.session_root),
        SessionRunState::Starting { directory } => {
            ("Starting session", "Staging directory", directory)
        }
        SessionRunState::Active { directory, .. } => {
            ("Session active", "Session directory", directory)
        }
        SessionRunState::Stopping { directory } => {
            ("Finalizing session", "Session directory", directory)
        }
        SessionRunState::Faulted { directory } => {
            ("Session faulted", "Faulted session directory", directory)
        }
    };
    let selected = state
        .cameras
        .iter()
        .find(|camera| Some(camera.config.id) == state.selected_camera_id);
    rsx! {
        aside {
            class: "panel grid gap-3 min-[851px]:order-last",
            aria_labelledby: "recording-controls-title",
            h2 { id: "recording-controls-title", "Recording" }
            p { class: "text-sm font-medium", role: "status", aria_live: "polite", "{status}" }
            match &state.session {
                SessionRunState::Idle | SessionRunState::Starting { .. } => rsx! {
                    button {
                        class: "btn btn-primary",
                        r#type: "button",
                        disabled: !idle || state.running_analysis_id.is_some() || state.recorder_error.is_some(),
                        onclick: move |_| start_session(operator),
                        "Start session"
                    }
                    if idle && state.running_analysis_id.is_some() {
                        p { class: "text-sm", "Start is unavailable while analysis is running." }
                    }
                    if idle && let Some(error) = &state.recorder_error {
                        p { class: "text-error text-sm", role: "status",
                            "{error} Restart Leo before starting another session."
                        }
                    }
                },
                SessionRunState::Active { .. } | SessionRunState::Stopping { .. } => rsx! {
                    if let SessionRunState::Active { started_at, .. } = &state.session {
                        ElapsedTime { started_at: *started_at }
                    }
                    button {
                        class: "btn btn-error",
                        r#type: "button",
                        disabled: !active,
                        onclick: move |_| operator::spawn_stop_session(operator),
                        "Stop session"
                    }
                },
                SessionRunState::Faulted { .. } => rsx! {
                    p { class: "text-sm text-error",
                        "Recorder cleanup was attempted. Inspect the session directory, then restart Leo before starting another session."
                    }
                },
            }
            if (idle || active) && let Some(camera) = selected {
                SelectedCameraControls {
                    key: "{camera.config.id}",
                    camera_id: camera.config.id,
                    name: camera.config.name.clone(),
                    participating: camera.participating,
                }
            }
            details {
                class: "border-t border-base-300 pt-3 text-sm",
                open: matches!(state.session, SessionRunState::Faulted { .. }),
                summary { class: "cursor-pointer font-medium", "{folder_label}" }
                p { class: "mt-1 break-all", "{directory.display()}" }
            }
        }
    }
}

fn start_session(mut operator: Signal<OperatorState>) {
    let utc_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok());
    match utc_ms {
        Some(utc_ms) => operator::spawn_start_session(operator, utc_ms),
        None => operator
            .write()
            .set_transient_message(Some("The system clock cannot start a session.".into())),
    }
}

#[component]
fn ElapsedTime(started_at: Instant) -> Element {
    let mut elapsed = use_signal(|| started_at.elapsed());
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            elapsed.set(started_at.elapsed());
        }
    });
    rsx! { p { class: "font-mono text-sm", "Elapsed time: {format_elapsed(elapsed())}" } }
}

fn format_elapsed(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3_600,
        seconds / 60 % 60,
        seconds % 60
    )
}

#[cfg(test)]
#[path = "tests/recording.rs"]
mod tests;
