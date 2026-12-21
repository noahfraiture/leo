use std::{path::PathBuf, sync::Arc};

use backend::exercise::{ExerciseDraft, ExerciseStore, ReferenceAsset};
use base64::{Engine, engine::general_purpose::STANDARD};
use dioxus::prelude::*;

use super::state::{ExerciseContext, ExerciseEditorState};

/// Restore stored configurations and their latest operator publications at application startup.
pub fn load(mut context: ExerciseContext) {
    context.state.write().loading = true;
    let store = context.store;
    dioxus::dioxus_core::spawn_forever(async move {
        let loaded = tokio::task::spawn_blocking(move || {
            let catalog = store.list()?;
            let editors = catalog
                .drafts
                .into_iter()
                .map(|draft| load_editor(&store, draft))
                .collect::<Vec<_>>();
            Ok::<_, backend::exercise::Error>((editors, catalog.unavailable))
        })
        .await;
        let mut page = context.state.write();
        page.loading = false;
        match completed(loaded) {
            Ok((editors, unavailable)) => {
                page.unavailable = unavailable;
                for editor in editors {
                    page.configurations.insert(editor.draft.id, editor);
                }
                page.selected_id = page.configurations.keys().next().copied();
            }
            Err(error) => page.error = Some(error),
        }
    });
}

fn load_editor(store: &ExerciseStore, draft: ExerciseDraft) -> ExerciseEditorState {
    let mut errors = Vec::new();
    let published = match store.revisions(draft.id) {
        Ok(mut revisions) => revisions.pop(),
        Err(error) => {
            let recovered = store.recover_publication(&draft).ok().flatten();
            let message = if recovered.is_some() {
                "The current publication is available, but part of its history could not load"
            } else {
                "Saved publications could not load"
            };
            errors.push(format!(
                "{message}: {error}. The draft remains editable. Damaged files are preserved."
            ));
            recovered
        }
    };
    let mut editor = ExerciseEditorState::new(draft, published);
    for reference in &editor.draft.references {
        match store.preview_reference(editor.draft.id, &reference.image, 320) {
            Ok(preview) => {
                editor
                    .previews
                    .insert(reference.image.id, png_data_uri(&preview.png));
            }
            Err(error) => errors.push(error.to_string()),
        }
    }
    if !errors.is_empty() {
        editor.storage_error = Some(errors.join("\n"));
    }
    editor
}

pub fn create(mut context: ExerciseContext) {
    if context.state.read().creating {
        return;
    }
    context.state.write().creating = true;
    let store = context.store;
    dioxus::dioxus_core::spawn_forever(async move {
        let result = completed(
            tokio::task::spawn_blocking(move || store.create_draft("New exercise")).await,
        );
        let mut page = context.state.write();
        page.creating = false;
        match result {
            Ok(draft) => {
                page.selected_id = Some(draft.id);
                page.configurations
                    .insert(draft.id, ExerciseEditorState::new(draft, None));
                page.error = None;
            }
            Err(error) => page.error = Some(error),
        }
    });
}

/// Save exactly the clicked snapshot. Publication is the operator's explicit final-save action.
pub fn save(mut context: ExerciseContext, exercise_id: uuid::Uuid, publish: bool) {
    let (draft, staged) = {
        let mut page = context.state.write();
        let Some(editor) = page.configurations.get_mut(&exercise_id) else {
            return;
        };
        let unchanged = editor.draft == editor.saved;
        let already_published = editor
            .published
            .as_ref()
            .is_some_and(|revision| revision.edit_version == editor.saved.edit_version);
        if editor.saving || editor.importing || (unchanged && (!publish || already_published)) {
            return;
        }
        editor.saving = true;
        editor.error = None;
        (editor.draft.clone(), editor.staged_video.clone())
    };
    let store = context.store;
    dioxus::dioxus_core::spawn_forever(async move {
        let result = completed(
            tokio::task::spawn_blocking(move || {
                if publish {
                    draft.validate_for_publication()?;
                }
                let saved = store.save_with_import(&draft, staged.as_ref())?;
                let publication = if publish {
                    store.publish_revision(&saved).map(Some)
                } else {
                    Ok(None)
                };
                Ok::<_, backend::exercise::Error>((saved, publication))
            })
            .await,
        );
        let mut page = context.state.write();
        let Some(editor) = page.configurations.get_mut(&exercise_id) else {
            return;
        };
        editor.saving = false;
        match result {
            Ok((saved, publication)) => {
                let (revision, error) = match publication {
                    Ok(revision) => (revision, None),
                    Err(error) => (None, Some(error.to_string())),
                };
                editor.finish_save(saved, revision);
                editor.error = error;
            }
            Err(error) => editor.error = Some(error),
        }
    });
}

/// Import original image bytes and build a preview away from the UI thread.
pub fn import_image(context: ExerciseContext, exercise_id: uuid::Uuid, source: PathBuf) {
    let store = context.store.clone();
    import_asset(
        context,
        exercise_id,
        move || {
            let image = store.import_reference(exercise_id, &source)?;
            let preview = store.preview_reference(exercise_id, &image, 480)?;
            Ok((
                ReferenceAsset {
                    image,
                    caption: String::new(),
                },
                png_data_uri(&preview.png),
            ))
        },
        |editor, (reference, preview)| {
            editor.previews.insert(reference.image.id, preview);
            editor.draft.references.push(reference);
        },
    );
}

/// Normalize the full video in temporary storage until the instructor saves the draft.
pub fn import_video(context: ExerciseContext, exercise_id: uuid::Uuid, source: PathBuf) {
    let store = context.store.clone();
    import_asset(
        context,
        exercise_id,
        move || store.import_demonstration(exercise_id, &source),
        |editor, staged| editor.replace_demonstration(Some(staged)),
    );
}

fn import_asset<T: Send + 'static>(
    mut context: ExerciseContext,
    exercise_id: uuid::Uuid,
    load: impl FnOnce() -> backend::exercise::Result<T> + Send + 'static,
    attach: impl FnOnce(&mut ExerciseEditorState, T) + 'static,
) {
    {
        let mut page = context.state.write();
        let Some(editor) = page.configurations.get_mut(&exercise_id) else {
            return;
        };
        if editor.importing || editor.saving {
            return;
        }
        editor.error = None;
        editor.importing = true;
    }
    dioxus::dioxus_core::spawn_forever(async move {
        let loaded = completed(tokio::task::spawn_blocking(load).await);
        if let Some(editor) = context.state.write().configurations.get_mut(&exercise_id) {
            editor.importing = false;
            match loaded {
                Ok(asset) => attach(editor, asset),
                Err(error) => editor.error = Some(error),
            }
        }
    });
}

fn completed<T>(
    result: Result<backend::exercise::Result<T>, tokio::task::JoinError>,
) -> Result<T, String> {
    result
        .map_err(|_| "The exercise storage task could not finish.".to_owned())?
        .map_err(|error| error.to_string())
}

fn png_data_uri(bytes: &[u8]) -> Arc<str> {
    format!("data:image/png;base64,{}", STANDARD.encode(bytes)).into()
}

#[cfg(test)]
#[path = "tests/loading.rs"]
mod tests;
