//! Mark ranges on the full instructional video and manage examples on the selected checkpoint.
use super::{
    asset_picker::{AssetPicker, VIDEO_FORMATS},
    state::ExerciseContext,
    tasks,
};
use crate::{components::play_reference_clip, media::timestamp};
use backend::exercise::{DemonstrationClip, DemonstrationVideo};
use dioxus::prelude::*;
use uuid::Uuid;

/// The playhead and its two boundary marks belong to the selected checkpoint and demonstration.
#[component]
pub fn ClipSelector(exercise_id: Uuid, criterion: Uuid, video: DemonstrationVideo) -> Element {
    let mut state = use_context::<ExerciseContext>().state;
    let mut start = use_signal(|| None::<u64>);
    let mut end = use_signal(|| None::<u64>);
    let mark_error = use_signal(|| None::<String>);
    let video_id = video.id;
    let duration = video.duration_ms;
    let player_id = format!("demonstration-{video_id}");
    let page = state.read();
    let editor = &page.configurations[&exercise_id];
    let selected = editor
        .draft
        .checklist
        .criteria
        .iter()
        .find(|c| c.id == criterion)
        .map(|c| c.display_title())
        .filter(|name| !name.is_empty())
        .unwrap_or("new checkpoint");
    let range = start().zip(end()).filter(|(a, b)| a < b);
    let duplicate = editor.draft.demonstration.as_ref().is_some_and(|demo| {
        demo.clips
            .iter()
            .any(|c| c.criterion_id == criterion && Some((c.start_ms, c.end_ms)) == range)
    });
    rsx! {
        div { class: "mt-3 grid gap-3 rounded-lg bg-base-200 p-3", aria_label: "Clip selection",
            div { class: "flex flex-wrap items-baseline justify-between gap-2",
                h3 { class: "min-w-0 break-words font-semibold", "Clip for {selected}" }
                span { class: "font-mono text-sm", "{format_mark(start())} – {format_mark(end())}" }
            }
            div { class: "flex flex-wrap items-center gap-2",
                for (signal, label) in [(start, "Set start here"), (end, "Set end here")] {
                    button {
                        class: "btn btn-outline btn-sm",
                        onclick: {
                            let id = player_id.clone();
                            move |_| { spawn(mark_playhead(id.clone(), signal, mark_error, duration)); }
                        },
                        "{label}"
                    }
                }
                button {
                    class: "btn btn-primary btn-sm",
                    disabled: range.is_none() || duplicate || editor.importing,
                    onclick: move |_| {
                        let Some((start_ms, end_ms)) = range else { return; };
                        let clip = DemonstrationClip { criterion_id: criterion, start_ms, end_ms };
                        let mut page = state.write();
                        let editor = page.configurations.get_mut(&exercise_id).unwrap();
                        if !editor.importing && editor.selected_checkpoint == Some(criterion)
                            && let Some(demo) = &mut editor.draft.demonstration
                            && demo.video.id == video_id && !demo.clips.contains(&clip)
                        {
                            demo.clips.push(clip);
                        }
                        start.set(None);
                        end.set(None);
                    },
                    "Attach clip"
                }
            }
            if let Some(error) = mark_error() {
                p { class: "text-warning text-sm", role: "alert", "{error}" }
            } else if start().zip(end()).is_some_and(|(a, b)| a >= b) {
                p { class: "text-warning text-sm", "Choose an end after the start." }
            } else if duplicate {
                p { class: "text-sm", role: "status", "This clip is already attached to this checkpoint." }
            } else {
                p { class: "text-sm opacity-75", "Scrub the video to mark the start and end of the correct sequence." }
            }
        }
    }
}

/// The selected checkpoint owns its list of ranges. A first clip can start with the file chooser.
#[component]
pub fn CheckpointClips(exercise_id: Uuid, criterion: Uuid) -> Element {
    let context = use_context::<ExerciseContext>();
    let mut state = context.state;
    let page = state.read();
    let editor = &page.configurations[&exercise_id];
    let busy = editor.importing || editor.saving;
    rsx! {
        section { class: "grid gap-2 rounded-lg border border-base-300 p-3", aria_label: "Sequence clips",
            h3 { class: "text-sm font-semibold", "Sequence clips" }
            if let Some(demo) = &editor.draft.demonstration {
                for clip in demo.clips.iter().filter(|c| c.criterion_id == criterion) {
                    {
                        let clip = clip.clone();
                        let (a, b) = (clip.start_ms, clip.end_ms);
                        let video_id = demo.video.id;
                        rsx! {
                            div { key: "{a}-{b}", class: "flex flex-wrap items-center gap-2 text-sm",
                                span { class: "mr-auto font-mono", "{timestamp(a)} – {timestamp(b)}" }
                                button {
                                    class: "btn btn-outline btn-xs",
                                    onclick: move |_| {
                                        focus_demonstration();
                                        play_reference_clip(format!("demonstration-{video_id}"), a, b);
                                    },
                                    "Play example"
                                }
                                button {
                                    class: "btn btn-ghost btn-xs",
                                    onclick: move |_| state.write().edit(exercise_id, |draft| {
                                        if let Some(demo) = &mut draft.demonstration && demo.video.id == video_id {
                                            demo.clips.retain(|c| c != &clip);
                                        }
                                    }),
                                    "Remove clip"
                                }
                            }
                        }
                    }
                }
                button { id: "checkpoint-select-clip", class: "btn btn-outline btn-sm justify-self-start",
                    onclick: move |_| focus_demonstration(),
                    "Select a clip from the demonstration"
                }
            } else {
                p { class: "text-sm opacity-75", "Choose the full demonstration, then mark a clip for this checkpoint." }
                div {
                    AssetPicker {
                        id: "checkpoint-video-upload",
                        label: "Choose video to attach a clip",
                        accept: VIDEO_FORMATS,
                        disabled: busy,
                        on_select: move |path| {
                            tasks::import_video(context.clone(), exercise_id, path);
                            focus_demonstration();
                        },
                    }
                }
            }
        }
    }
}

// A native WebView opens fragment links externally. Move keyboard focus to the player in place.
fn focus_demonstration() {
    spawn(async {
        let _ = document::eval("document.getElementById('exercise-demonstration-panel')?.focus();")
            .await;
    });
}

fn format_mark(ms: Option<u64>) -> String {
    ms.map_or_else(|| "…".to_owned(), timestamp)
}
/// Read the native playhead only when an instructor marks a boundary; scrubbing can stay local.
async fn mark_playhead(
    id: String,
    mut mark: Signal<Option<u64>>,
    mut error: Signal<Option<String>>,
    duration_ms: u64,
) {
    let script = format!(
        "const v=document.getElementById({}); dioxus.send(v && v.readyState >= 1 ? Math.round(v.currentTime * 1000) : null);",
        serde_json::to_string(&id).expect("video ID serializes")
    );
    match document::eval(&script).recv::<Option<u64>>().await {
        Ok(Some(t)) => {
            mark.set(Some(t.min(duration_ms)));
            error.set(None);
        }
        _ => error.set(Some(
            "Wait for the video to load before marking a time.".into(),
        )),
    }
}
