//! Full demonstration playback and checkpoint-specific ranges on its original timeline.
use super::{
    asset_picker::{AssetPicker, VIDEO_FORMATS},
    clips::ClipSelector,
    state::ExerciseContext,
    tasks,
};
use crate::media::MediaRegistry;
use backend::exercise::DemonstrationVideo;
use dioxus::prelude::*;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Clone)]
enum VideoChange {
    Replace(PathBuf),
    Remove,
}

/// Choose the exercise's full example recording, or detach it from the draft.
#[component]
pub fn DemonstrationPanel(exercise_id: Uuid, selected: Option<Uuid>) -> Element {
    let context = use_context::<ExerciseContext>();
    let mut state = context.state;
    let page = state.read();
    let editor = &page.configurations[&exercise_id];
    let draft = &editor.draft;
    let mut pending = use_signal(|| None::<VideoChange>);
    let has_clips = draft
        .demonstration
        .as_ref()
        .is_some_and(|d| !d.clips.is_empty());
    let picker_label = if draft.demonstration.is_some() {
        "Replace video"
    } else {
        "Choose video"
    };
    let apply = use_callback(move |change| match change {
        VideoChange::Replace(path) => tasks::import_video(context.clone(), exercise_id, path),
        VideoChange::Remove => {
            if let Some(editor) = state.write().configurations.get_mut(&exercise_id) {
                editor.replace_demonstration(None);
            }
        }
    });
    let mut request = move |change| {
        if has_clips {
            pending.set(Some(change));
        } else {
            apply.call(change);
        }
    };
    rsx! {
        section {
            id: "exercise-demonstration-panel",
            aria_label: "Full demonstration",
            tabindex: "-1",
            class: "min-w-0 rounded-xl border border-base-300 bg-base-100 p-4 outline-primary focus-visible:outline-2 sm:p-5",
            div { class: "flex flex-wrap items-center gap-2",
                h2 { class: "mr-auto font-serif text-2xl leading-tight tracking-tight", "Full demonstration" }
                AssetPicker {
                    id: "exercise-video-upload",
                    label: picker_label,
                    accept: VIDEO_FORMATS,
                    disabled: editor.importing || editor.saving,
                    on_select: move |path| request(VideoChange::Replace(path)),
                }
                if draft.demonstration.is_some() {
                    button {
                        class: "btn btn-ghost btn-sm",
                        disabled: editor.importing || editor.saving,
                        onclick: move |_| request(VideoChange::Remove),
                        "Remove video"
                    }
                }
            }
            if let Some(change) = pending() {
                div { class: "alert alert-warning mt-3", role: "alert",
                    span { "This also removes the marked clips from this draft." }
                    button {
                        class: "btn btn-sm",
                        onclick: move |_| {
                            if let Some(change) = pending.take() {
                                apply.call(change);
                            }
                        },
                        match change {
                            VideoChange::Replace(_) => "Replace video and clips",
                            VideoChange::Remove => "Remove video and clips",
                        }
                    }
                    button {
                        class: "btn btn-ghost btn-sm",
                        onclick: move |_| pending.set(None),
                        "Cancel"
                    }
                }
            }
            for demo in draft.demonstration.iter() {
                DemonstrationPlayer {
                    key: "{demo.video.id}",
                    exercise_id,
                    video: demo.video.clone(),
                    selected,
                }
            }
            if draft.demonstration.is_none() {
                div { class: "mt-3 grid min-h-32 place-content-center rounded-lg border border-dashed border-base-300 bg-base-200/60 p-5 text-center",
                    p { class: "max-w-sm text-sm opacity-75",
                        "Choose a video of the correct sequence. The same demonstration can supply clips for several checkpoints."
                    }
                }
            }
        }
    }
}
#[component]
fn DemonstrationPlayer(
    exercise_id: Uuid,
    video: DemonstrationVideo,
    selected: Option<Uuid>,
) -> Element {
    let context = use_context::<ExerciseContext>();
    let staging = context.state.read().configurations[&exercise_id]
        .staged_video
        .clone();
    let store = context.store;
    let registry = use_context::<MediaRegistry>();
    let source = video.clone();
    let available = use_resource(move || {
        let (store, source, registry) = (store.clone(), source.clone(), registry.clone());
        let staging = staging.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                let file = match &staging {
                    Some(import) => import.media.clone(),
                    None => store
                        .demonstration_path(exercise_id, &source)
                        .map_err(|error| error.to_string())?,
                };
                // A save can release the editor's temporary handle while this player is still open.
                registry.register(file).map(|url| (url, staging))
            })
            .await
            .map_err(|_| "The demonstration could not load.".to_string())?
        }
    });
    let video_id = format!("demonstration-{}", video.id);
    let mut decoding_error = use_signal(|| false);
    rsx! {
        match &*available.read() {
            Some(Ok((url, _))) => rsx! {
                video {
                    class: "mt-3 aspect-video w-full rounded bg-neutral",
                    id: video_id.clone(),
                    src: url.clone(),
                    controls: true,
                    playsinline: true,
                    preload: "metadata",
                    aria_label: "Instructor demonstration",
                    onerror: move |_| decoding_error.set(true),
                }
                if decoding_error() {
                    p { role: "alert", class: "text-error", "This demonstration could not be played." }
                }
                p { class: "mt-1 break-all text-sm opacity-70", "{video.name}" }
                for criterion in selected {
                    ClipSelector {
                        key: "{criterion}",
                        exercise_id,
                        criterion,
                        video: video.clone(),
                    }
                }
                if selected.is_none() {
                    p { class: "mt-3 text-sm", "Add a checkpoint to select a clip for it." }
                }
            },
            Some(Err(error)) => rsx! {
                p { role: "alert", class: "text-error", "{error}" }
            },
            None => rsx! {
                p { role: "status", "Loading demonstration…" }
            },
        }
    }
}
