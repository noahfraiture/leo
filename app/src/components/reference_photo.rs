//! Inspect original object photographs from the exercise or the frozen copy in a run.
use backend::{
    analysis::RunStore,
    exercise::{ExerciseStore, ReferenceAsset},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use dioxus::prelude::*;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Clone, PartialEq)]
pub enum PhotoSource {
    Exercise { root: PathBuf, exercise_id: Uuid },
    Run { directory: PathBuf, run_id: Uuid },
}

/// Load the verified original only while its viewer is open. Keep list thumbnails small.
#[component]
pub fn ReferencePhoto(preview: String, reference: ReferenceAsset, source: PhotoSource) -> Element {
    let mut open = use_signal(|| false);
    let caption = reference.caption.clone();
    rsx! {
        button {
            r#type: "button", class: "inline-flex flex-col items-start gap-1 text-sm underline",
            aria_haspopup: "dialog", onclick: move |_| open.set(true),
            img { class: "h-20 w-28 rounded object-contain", src: preview, alt: caption }
            "View image"
        }
        if open() {
            PhotoDialog { reference, source, on_close: move |_| open.set(false) }
        }
    }
}

#[component]
fn PhotoDialog(reference: ReferenceAsset, source: PhotoSource, on_close: EventHandler) -> Element {
    let photo = use_resource(move || {
        let asset = reference.image.clone();
        let source = source.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                let bytes = match source {
                    PhotoSource::Exercise { root, exercise_id } => ExerciseStore::new(root)
                        .read_reference(exercise_id, &asset)
                        .map_err(|e| e.to_string())?,
                    PhotoSource::Run { directory, run_id } => RunStore::new(directory)
                        .read_reference(run_id, &asset)
                        .map_err(|e| e.to_string())?,
                };
                Ok::<_, String>(format!(
                    "data:{};base64,{}",
                    asset.media_type.mime_type(),
                    STANDARD.encode(bytes)
                ))
            })
            .await
            .map_err(|e| e.to_string())?
        }
    });
    let id = use_hook(|| format!("object-photo-{}", Uuid::new_v4()));
    let image = photo.read();
    rsx! {
        dialog {
            id: id.clone(), class: "m-auto max-h-[94vh] max-w-[94vw] rounded-box bg-base-100 p-4 text-base-content shadow-xl backdrop:bg-black/60",
            aria_label: "Exercise object image",
            onmounted: move |_| {
                let viewer = document::eval(&format!(
                    "const dialog = document.getElementById('{id}'); dialog.showModal();
                     await new Promise(done => dialog.addEventListener('close', done, {{ once: true }}));"
                ));
                async move { let _ = viewer.await; on_close.call(()); }
            },
            div { class: "mb-3 flex items-center justify-between gap-3",
                p { class: "font-medium", "{reference.caption}" }
                form { method: "dialog", button { class: "btn btn-sm", "Close image" } }
            }
            match image.as_ref() {
                Some(Ok(url)) => rsx! { img { class: "mx-auto max-h-[76vh] max-w-full object-contain", src: url.clone(), alt: reference.caption } },
                Some(Err(error)) => rsx! { p { class: "text-error", role: "alert", "{error}" } },
                None => rsx! { p { role: "status", "Opening image…" } },
            }
        }
    }
}
