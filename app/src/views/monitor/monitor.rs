use backend::recording::RecorderStatus;
use dioxus::prelude::*;

use super::{grid::CameraGrid, recording::RecordingControls};
use crate::{
    components::CameraFeed,
    operator::OperatorState,
    preview::{PreviewFeed, PreviewState},
};

const PREVIEW_ERROR_GUIDANCE: &str = "Check the MediaMTX version and PATH, free the preview ports if occupied, or fix the reported configuration or filesystem issue, then restart the app.";

/// Keeps session actions and camera selection available independently of live preview health.
#[component]
pub fn Monitor() -> Element {
    let operator = use_context::<Signal<OperatorState>>();
    let state = operator.read();
    let (feeds, bridge) = match use_context::<PreviewState>() {
        PreviewState::Ready { feeds, script_url } => {
            (feeds, rsx! { script { src: script_url, defer: true } })
        }
        PreviewState::Unavailable { message } => (
            vec![],
            rsx! {
                p { class: "alert alert-warning", role: "alert",
                    "Live preview is unavailable: {message}. {PREVIEW_ERROR_GUIDANCE}"
                }
            },
        ),
        PreviewState::NoCameras => {
            return rsx! { p { role: "status", "No cameras are configured" } };
        }
    };
    rsx! {
        section { class: "flex min-h-0 flex-1 flex-col gap-4", aria_labelledby: "camera-monitor-title",
            h1 { id: "camera-monitor-title", "Camera monitor" }
            div { class: "grid min-h-0 flex-1 grid-rows-[auto_minmax(0,1fr)] items-start gap-4 min-[851px]:grid-cols-[minmax(0,1fr)_clamp(15rem,24vw,20rem)] min-[851px]:grid-rows-1",
                RecordingControls {}
                div { class: "flex h-full min-w-0 flex-col gap-4",
                    {bridge}
                    CameraGrid { count: state.cameras.len(),
                        for camera in &state.cameras {
                            CameraCard {
                                key: "{camera.config.id}",
                                id: camera.config.id,
                                name: camera.config.name.clone(),
                                selected: state.selected_camera_id == Some(camera.config.id),
                                participating: camera.participating,
                                status: camera.recorder_status,
                                feed: feeds.iter().find(|feed| feed.camera_id == camera.config.id).cloned(),
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Shows recorder health and participation even when the camera has no preview.
#[component]
fn CameraCard(
    id: u32,
    name: String,
    selected: bool,
    participating: bool,
    status: RecorderStatus,
    feed: Option<PreviewFeed>,
) -> Element {
    let mut operator = use_context::<Signal<OperatorState>>();
    let participation = if participating {
        "Included"
    } else {
        "Excluded"
    };
    let (recording, badge) = match status {
        RecorderStatus::Starting => ("Starting", "badge badge-warning"),
        RecorderStatus::Recording => ("Recording", "badge badge-success"),
        RecorderStatus::Reconnecting => ("Reconnecting", "badge badge-warning"),
        RecorderStatus::Stopped => ("Idle", "badge badge-ghost"),
    };
    rsx! {
        article {
            class: "panel group relative overflow-hidden p-0",
            class: if selected { "border-primary bg-primary/10" } else { "hover:border-primary/70 hover:bg-primary/5" },
            aria_labelledby: "monitor-camera-{id}",
            if let Some(feed) = feed {
                CameraFeed { feed }
            }
            div { class: "grid gap-2 p-3",
                div { class: "flex items-center justify-between gap-2",
                    h2 { id: "monitor-camera-{id}", class: "min-w-0 break-words", "{name}" }
                    span {
                        class: "flex w-22 shrink-0 items-center justify-end gap-1.5 text-sm font-semibold text-primary",
                        aria_hidden: "true",
                        if selected {
                            span { class: "grid size-5 place-items-center rounded-full bg-primary text-xs text-primary-content", "✓" }
                            "Selected"
                        } else {
                            span { class: "invisible group-hover:visible group-focus-within:visible", "Select" }
                        }
                    }
                }
                div { class: "flex flex-wrap items-center gap-2 text-sm",
                    span { class: badge, role: "status", aria_label: "{name} recorder status: {recording}", "{recording}" }
                    span {
                        class: "opacity-75",
                        aria_label: "Analysis participation: {participation}",
                        if participating { "Included in analysis" } else { "Excluded from analysis" }
                    }
                }
            }
            // A single native button covers both the preview and caption without hiding their semantics.
            button {
                class: "absolute inset-0 h-full w-full cursor-pointer rounded-box -outline-offset-5! aria-pressed:inset-ring-2 aria-pressed:inset-ring-primary",
                r#type: "button",
                aria_label: "Select {name}",
                aria_pressed: selected,
                onclick: move |_| {
                    let mut state = operator.write();
                    if let Err(error) = state.select_camera(id) {
                        state.set_transient_message(Some(error.to_string()));
                    }
                },
            }
        }
    }
}
