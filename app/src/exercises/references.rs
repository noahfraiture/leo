//! A single library of captioned object images shared by every checkpoint.
use super::{asset_picker::AssetPicker, state::ExerciseContext, tasks};
use crate::components::{PhotoSource, ReferencePhoto};
use backend::exercise::ReferenceAsset;
use dioxus::prelude::*;
use std::sync::Arc;
use uuid::Uuid;
#[component]
pub fn ReferenceLibrary(exercise_id: Uuid) -> Element {
    let context = use_context::<ExerciseContext>();
    let page = context.state.read();
    let editor = &page.configurations[&exercise_id];
    rsx! {
        section {
            class: "rounded-box border border-base-300 bg-base-100 p-4",
            aria_label: "Exercise images",
            div { class: "flex flex-wrap items-baseline justify-between gap-2",
                h3 { class: "text-lg font-semibold", "Exercise images" }
                AssetPicker { id: "exercise-reference-upload", label: "Add image",
                    accept: "image/jpeg,image/png", disabled: editor.importing || editor.saving,
                    on_select: {
                        let context = context.clone();
                        move |path| tasks::import_image(context.clone(), exercise_id, path)
                    }
                }
            }
            p { class: "mt-1 text-sm opacity-70",
                "Caption the objects the instructor and model should recognize across this exercise."
            }
            div { class: "mt-3 grid gap-3 lg:grid-cols-2",
                for reference in &editor.draft.references {
                    ImageCard {
                        key: "{reference.image.id}",
                        exercise_id,
                        reference: reference.clone(),
                        preview: editor.previews.get(&reference.image.id).cloned(),
                    }
                }
            }
        }
    }
}
#[component]
fn ImageCard(exercise_id: Uuid, reference: ReferenceAsset, preview: Option<Arc<str>>) -> Element {
    let context = use_context::<ExerciseContext>();
    let mut state = context.state;
    let id = reference.image.id;
    rsx! {
        article {
            class: "flex flex-wrap items-center gap-3 rounded border border-base-300 p-2",
            "data-reference-id": "{id}",
            if let Some(url) = preview {
                ReferencePhoto {
                    preview: url.to_string(), reference: reference.clone(),
                    source: PhotoSource::Exercise { root: context.store.root.clone(), exercise_id },
                }
            }
            label { class: "form-control min-w-40 flex-1",
                span { class: "label-text", "What does this image show?" }
                input {
                    class: "input input-bordered w-full",
                    initial_value: reference.caption,
                    placeholder: "e.g. The yellow sample box",
                    oninput: move |event| state.write().edit(exercise_id, |draft| {
                        if let Some(image) = draft.references.iter_mut().find(|r| r.image.id == id) {
                            image.caption = event.value();
                        }
                    }),
                }
            }
            button {
                class: "btn btn-ghost btn-xs",
                onclick: move |_| {
                    if let Some(editor) = state.write().configurations.get_mut(&exercise_id) {
                        editor.draft.references.retain(|r| r.image.id != id);
                        editor.previews.remove(&id);
                    }
                },
                "Remove image"
            }
        }
    }
}
