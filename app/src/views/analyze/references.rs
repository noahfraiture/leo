use super::labels::timestamp;
use crate::{
    analysis::{self, AnalysisContext},
    components::{PhotoSource, ReferencePhoto, play_reference_clip},
    media::MediaRegistry,
};
use dioxus::prelude::*;
use uuid::Uuid;

/// Examples from the published revision saved with this run. Student cameras have a separate clock.
#[component]
pub fn InstructorReferences(session_id: Uuid, run_id: Uuid, criterion_id: Uuid) -> Element {
    let context = use_context::<AnalysisContext>();
    let media = use_context::<MediaRegistry>();
    let reload = use_callback(move |()| {
        analysis::load_references(context, media.clone(), session_id, run_id)
    });
    let page = context.state.read();
    let Some(session) = page.sessions.get(&session_id) else {
        return rsx! {};
    };
    let Some(entry) = session.runs.get(&run_id) else {
        return rsx! {};
    };
    let exercise = &entry.snapshot.inputs.exercise;
    let clips = exercise
        .demonstration
        .as_ref()
        .into_iter()
        .flat_map(|d| &d.clips)
        .filter(|clip| clip.criterion_id == criterion_id)
        .collect::<Vec<_>>();
    if exercise.references.is_empty() && clips.is_empty() {
        return rsx! {};
    }
    let failed = entry.references.error.is_some()
        || entry.references.images.values().any(Result::is_err)
        || (!clips.is_empty() && matches!(entry.references.video_url, Some(Err(_))));
    let video_id = format!("reference-{run_id}-{criterion_id}");
    rsx! {
        details {
            class: "border-t border-base-300 pt-3",
            ontoggle: move |_| reload.call(()),
            summary { class: "cursor-pointer font-medium", "Instructor references ({clips.len() + exercise.references.len()})" }
            if entry.references.loading {
                p { class: "text-sm", role: "status", "Loading references…" }
            }
            if let Some(error) = &entry.references.error {
                p { class: "text-error", role: "alert", "{error}" }
            }
            if !clips.is_empty() {
                h4 { class: "mt-3 font-semibold", "Sequence clips" }
                if let Some(Err(error)) = &entry.references.video_url {
                    p { class: "text-error", role: "alert", "{error}" }
                }
                if let Some(Ok(url)) = &entry.references.video_url {
                    video {
                        class: "mt-2 max-h-64 max-w-full rounded-lg bg-black",
                        id: video_id.clone(),
                        src: url.clone(),
                        controls: true,
                        onerror: {
                            let failed_url = url.clone();
                            let mut state = context.state;
                            move |_| {
                                if let Some(entry) = state.write().selected_run_mut(session_id, run_id)
                                    && entry.references.video_url.as_ref().and_then(|v| v.as_ref().ok())
                                        == Some(&failed_url)
                                {
                                    entry.references.video_url = Some(
                                        Err("The saved demonstration could not be played.".into()),
                                    );
                                }
                            }
                        },
                        preload: "metadata",
                    }
                    div { class: "mt-2 flex flex-wrap gap-2",
                        for clip in clips {
                            button {
                                class: "btn btn-outline btn-sm",
                                onclick: {
                                    let id = video_id.clone();
                                    let (a, b) = (clip.start_ms, clip.end_ms);
                                    move |_| play_reference_clip(id.clone(), a, b)
                                },
                                "Play {timestamp(clip.start_ms)} – {timestamp(clip.end_ms)}"
                            }
                        }
                    }
                }
            }
            if !exercise.references.is_empty() {
                h4 { class: "mt-3 font-semibold", "Exercise objects" }
                div { class: "mt-2 flex flex-wrap gap-3",
                    for reference in &exercise.references {
                        figure { key: "{reference.image.id}", class: "max-w-xs",
                            if let Some(Ok(url)) = entry.references.images.get(&reference.image.id) {
                                ReferencePhoto {
                                    preview: url.clone(), reference: reference.clone(),
                                    source: PhotoSource::Run { directory: session.directory.clone(), run_id },
                                }
                            }
                            figcaption { class: "mt-1 text-sm", "{reference.caption}" }
                            if let Some(Err(error)) = entry.references.images.get(&reference.image.id) {
                                p {
                                    class: "text-sm text-error",
                                    role: "alert",
                                    "Could not open {reference.caption}. {error}"
                                }
                            }
                        }
                    }
                }
            }
            if failed && !entry.references.loading {
                button {
                    class: "btn btn-outline btn-sm mt-2",
                    onclick: move |_| reload.call(()),
                    "Retry unavailable references"
                }
            }
        }
    }
}
