//! Participation and live zoom for the camera selected on Monitor.

use backend::zoom::{Error as ZoomError, ZoomDirection};
use dioxus::prelude::*;

use crate::operator::{self, OperatorState, SessionRunState, ZoomState};

/// Binds participation and zoom actions to the selected camera ID.
#[component]
pub fn SelectedCameraControls(camera_id: u32, name: String, participating: bool) -> Element {
    let operator_state = use_context::<Signal<OperatorState>>();
    let state = operator_state.read();
    let warning = state.metadata_error.clone().or_else(|| {
        state.participation_config_error.as_ref().map(|error| {
            format!("Recording remains available. Camera participation needs correction: {error}")
        })
    });
    let disabled = warning.is_some()
        || !matches!(
            state.session,
            SessionRunState::Idle
                | SessionRunState::Active {
                    controller: Some(_),
                    ..
                }
        );
    drop(state);
    let participation_action = if participating {
        "Exclude from analysis"
    } else {
        "Include in analysis"
    };
    rsx! {
        section { class: "flex flex-col gap-3 border-t border-base-300 pt-4",
            h3 { class: "font-medium", "Selected camera" }
            p { class: "text-sm", "{name}" }
            ZoomControls { camera_id, name }
            if let Some(warning) = warning {
                p { class: "alert alert-warning text-sm", role: "status", "{warning}" }
            }
            button {
                class: "btn btn-outline btn-sm w-full",
                r#type: "button",
                disabled,
                onclick: move |_| {
                    let _ = operator::set_participation(operator_state, camera_id, !participating);
                },
                "{participation_action}"
            }
        }
    }
}

/// Controls and feedback for the selected camera in the current recording.
#[component]
fn ZoomControls(camera_id: u32, name: String) -> Element {
    let operator_state = use_context::<Signal<OperatorState>>();
    let state = operator_state.read();
    let SessionRunState::Active { zoom, .. } = &state.session else {
        return rsx! {};
    };
    let status = zoom.get(&camera_id);
    let disabled = status.is_some_and(ZoomState::blocks_step);
    let message = match status {
        Some(ZoomState::Pending { .. }) => Some("Adjusting zoom…".to_owned()),
        Some(ZoomState::Failed(ZoomError::Unsupported)) => {
            Some("Zoom is unavailable on this camera.".to_owned())
        }
        Some(ZoomState::Failed(ZoomError::Unavailable)) => {
            Some("Zoom was not confirmed. Check the camera view before trying again.".to_owned())
        }
        Some(ZoomState::Failed(error)) => Some(error.to_string()),
        None => None,
    };
    rsx! {
        div { class: "grid grid-cols-2 gap-2", role: "group", aria_label: "Camera zoom",
            for (label, sign, direction) in [("Zoom out", "−", ZoomDirection::Out), ("Zoom in", "+", ZoomDirection::In)] {
                button {
                    key: "{label}",
                    class: "btn btn-outline btn-sm",
                    r#type: "button",
                    aria_label: "{label} on {name}",
                    disabled,
                    onclick: move |_| operator::spawn_zoom_camera(operator_state, camera_id, direction),
                    "{sign} {label}"
                }
            }
        }
        p { class: "text-sm empty:hidden", role: "status", aria_live: "polite", {message} }
    }
}
