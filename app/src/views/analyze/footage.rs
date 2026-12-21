//! The review transport presents every angle on the recording's single clock.
use crate::{
    analysis::{AnalysisContext, PlaybackSource},
    media::MediaRegistry,
};
use dioxus::prelude::*;
use serde::Deserialize;
use std::{cell::Cell, rc::Rc, sync::Arc};
use uuid::Uuid;

const PROGRAM: &str = include_str!("footage.js");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum PlayerEvent {
    Window {
        #[serde(rename = "startMs")]
        start_ms: u64,
        cameras: Vec<u32>,
    },
    Pin {
        ms: u64,
        basis: String,
    },
}

/// Key this component by run and checkpoint. A pin always refers to the shared recording time.
#[component]
pub fn SynchronizedFootage(
    session_id: Uuid,
    run_id: Uuid,
    start_ms: u64,
    clip_end_ms: Option<u64>,
    pin_basis: Option<String>,
    on_pin: EventHandler<(u64, String)>,
) -> Element {
    let context = use_context::<AnalysisContext>();
    let cameras = use_context::<super::labels::RecordedCameras>();
    let source =
        use_hook(move || PlaybackSource::from_run(context, session_id, run_id).map(Arc::new));
    let Some(source) = source else {
        return rsx! {
            p { role: "status", "Recording unavailable." }
        };
    };
    if source.cameras.is_empty() {
        return rsx! {
            p { class: "text-sm", "No participating camera footage is available." }
        };
    }
    let duration_ms = source.duration_ms;
    let (id, error) = use_transport(
        context,
        session_id,
        run_id,
        source.clone(),
        start_ms,
        clip_end_ms,
        on_pin,
    );
    let mut enlarged = use_signal(|| None::<u32>);
    rsx! {
        section {
            id,
            class: "min-w-0",
            aria_label: "Synchronized student footage",
            div { class: if enlarged().is_none() && source.cameras.len() > 1 { "grid gap-2 sm:grid-cols-2" } else { "grid gap-2" },
                for (camera, label) in source.cameras.keys().map(|&id| (id, cameras.name(id))) {
                    figure {
                        key: "{camera}",
                        "data-footage-camera": "{camera}",
                        class: if enlarged().is_some_and(|other| other != camera) { "hidden" } else { "min-w-0" },
                        div {
                            "data-footage-surface": "",
                            class: "relative aspect-video cursor-pointer overflow-hidden rounded-box bg-neutral text-neutral-content",
                            video {
                                class: "absolute inset-0 h-full w-full object-contain",
                                muted: true,
                                playsinline: true,
                                preload: "auto",
                                aria_label: "{label}",
                            }
                            // Keep the video mounted and visible to WebKit while a paused seek decodes.
                            p {
                                "data-camera-state": "",
                                role: "status",
                                class: "absolute inset-0 grid place-items-center bg-neutral px-2 text-center text-sm",
                                "Loading footage…"
                            }
                        }
                        figcaption { class: "flex items-center justify-between py-1 text-sm",
                            span { "{label}" }
                            if source.cameras.len() > 1 {
                                button {
                                    class: "btn btn-ghost btn-xs",
                                    r#type: "button",
                                    aria_pressed: enlarged() == Some(camera),
                                    aria_label: if enlarged() == Some(camera) { "Show all cameras".to_string() } else { format!("Enlarge {label}") },
                                    onclick: move |_| {
                                        let next = (enlarged() != Some(camera)).then_some(camera);
                                        enlarged.set(next);
                                    },
                                    if enlarged() == Some(camera) {
                                        "Show all cameras"
                                    } else {
                                        "Enlarge"
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if let Some(message) = error() {
                p { class: "text-error", role: "alert", "{message}" }
            }
            div { class: "mt-2 flex flex-wrap items-center gap-3",
                input {
                    r#type: "button",
                    class: "btn btn-sm",
                    "data-transport": "play",
                    disabled: true,
                    value: "Play",
                }
                input {
                    r#type: "range",
                    class: "range range-sm min-w-24 flex-1",
                    aria_label: "Recording time",
                    "data-transport": "timeline",
                    disabled: true,
                    min: "0",
                    max: "{duration_ms}",
                    step: "1",
                    initial_value: "{start_ms}",
                }
                output { class: "font-mono text-sm", "data-transport": "clock" }
                button {
                    r#type: "button",
                    class: "btn btn-sm",
                    "data-transport": "retry",
                    hidden: true,
                    "Retry unavailable footage"
                }
                // The player enables its button on mount. Review state controls the fieldset.
                fieldset { disabled: pin_basis.is_none(),
                    button {
                        r#type: "button",
                        class: "btn btn-outline btn-sm",
                        "data-transport": "pin",
                        "data-review-basis": pin_basis.as_deref().unwrap_or_default(),
                        disabled: true,
                        "Attach timestamp"
                    }
                }
            }
        }
    }
}

// The webview owns continuous playback. Rust only prepares requested media and receives user pins.
fn use_transport(
    context: AnalysisContext,
    session_id: Uuid,
    run_id: Uuid,
    source: Arc<PlaybackSource>,
    start_ms: u64,
    clip_end_ms: Option<u64>,
    on_pin: EventHandler<(u64, String)>,
) -> (String, Signal<Option<String>>) {
    let media = use_context::<MediaRegistry>();
    let id = use_hook(|| format!("footage-{}", Uuid::new_v4()));
    let mut channel = use_signal(|| None::<document::Eval>);
    let mut error = use_signal(|| None::<String>);
    let duration_ms = source.duration_ms;
    let init = serde_json::json!({
        "id": id, "durationMs": duration_ms, "startMs": start_ms.min(duration_ms),
        "clipEndMs": clip_end_ms, "windowMs": PlaybackSource::WINDOW_MS
    });

    use_effect(move || {
        let mut player = document::eval(PROGRAM);
        if let Err(err) = player.send(&init) {
            error.set(Some(format!("Could not start recording playback: {err}")));
            return;
        }
        channel.set(Some(player));
        let media = media.clone();
        let source = source.clone();
        spawn(async move {
            while let Ok(event) = player.recv::<PlayerEvent>().await {
                match event {
                    PlayerEvent::Pin { ms, basis } => on_pin.call((ms.min(duration_ms), basis)),
                    PlayerEvent::Window {
                        start_ms: start,
                        cameras,
                    } => {
                        let media = media.clone();
                        let source = source.clone();
                        spawn(async move {
                            let reply = match source.prepare(start, cameras, media).await {
                                Ok(angles) => serde_json::json!({"startMs":start,"angles":angles}),
                                Err(message) => {
                                    serde_json::json!({"startMs":start,"error":message})
                                }
                            };
                            let _ = player.send(reply);
                        });
                    }
                }
            }
        });
    });

    // Ignore a command left behind by the previous checkpoint.
    let pending_request = move || {
        context
            .state
            .read()
            .sessions
            .get(&session_id)
            .and_then(|s| s.runs.get(&run_id))
            .and_then(|r| r.playback_request)
    };
    let last_request = use_hook(|| Rc::new(Cell::new(pending_request())));
    use_effect(move || {
        let next = pending_request();
        if next != last_request.get()
            && let Some(player) = *channel.read()
        {
            last_request.set(next);
            if let Some((_, command)) = next {
                let _ = player.send(command);
            }
        }
    });
    use_drop(move || {
        if let Some(player) = *channel.peek() {
            let _ = player.send(());
        }
    });

    (id, error)
}
