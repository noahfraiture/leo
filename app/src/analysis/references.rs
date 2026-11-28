use backend::{
    analysis::RunStore,
    exercise::{ImageAsset, preview_reference_bytes},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use dioxus::prelude::*;
use std::collections::BTreeMap;
use uuid::Uuid;

use super::AnalysisContext;

/// Verified previews and their individual load errors for one run's frozen instructor media.
#[derive(Clone, Default)]
pub struct ReferenceMedia {
    pub images: BTreeMap<Uuid, Result<String, String>>,
    pub video_url: Option<Result<String, String>>,
    pub loading: bool,
    pub error: Option<String>,
}

/// Load missing assets independently. Reopening the panel retries only the ones that failed.
pub fn load_references(
    mut context: AnalysisContext,
    media: crate::media::MediaRegistry,
    session_id: Uuid,
    run_id: Uuid,
) {
    let (directory, images, video) = {
        let mut page = context.state.write();
        let Some(session) = page.sessions.get_mut(&session_id) else {
            return;
        };
        let Some(entry) = session.runs.get_mut(&run_id) else {
            return;
        };
        if entry.references.loading {
            return;
        }
        let exercise = &entry.snapshot.inputs.exercise;
        let images: Vec<_> = exercise
            .references
            .iter()
            .filter(|r| !matches!(entry.references.images.get(&r.image.id), Some(Ok(_))))
            .map(|r| r.image.clone())
            .collect();
        let video = exercise
            .demonstration
            .as_ref()
            .filter(|demo| {
                !demo.clips.is_empty() && !matches!(entry.references.video_url, Some(Ok(_)))
            })
            .map(|demo| demo.video.clone());
        if images.is_empty() && video.is_none() {
            return;
        }
        entry.references.loading = true;
        entry.references.error = None;
        (session.directory.clone(), images, video)
    };
    let store = RunStore::new(&directory);
    dioxus::dioxus_core::spawn_forever(async move {
        let result = tokio::task::spawn_blocking(move || {
            let previews = load_images(&store, run_id, images);
            let url = video.map(|video| {
                store
                    .demonstration_path(run_id, &video)
                    .map_err(|error| error.to_string())
                    .and_then(|file| media.register(file))
                    .map_err(|error| format!("Could not open {}. {error}", video.name))
            });
            (previews, url)
        })
        .await;
        if let Some(entry) = context
            .state
            .write()
            .sessions
            .get_mut(&session_id)
            .filter(|session| session.directory == directory)
            .and_then(|session| session.runs.get_mut(&run_id))
        {
            entry.references.loading = false;
            match result {
                Ok((previews, url)) => {
                    entry.references.images.extend(previews);
                    if url.is_some() {
                        entry.references.video_url = url;
                    }
                }
                Err(_) => {
                    entry.references.error =
                        Some("The reference loading task was interrupted.".into())
                }
            }
        }
    });
}

/// Read thumbnails from their verified run copies, keeping each result with its image identity.
pub fn load_images(
    store: &RunStore,
    run_id: Uuid,
    images: Vec<ImageAsset>,
) -> BTreeMap<Uuid, Result<String, String>> {
    images
        .into_iter()
        .map(|image| {
            let preview = store
                .read_reference(run_id, &image)
                .and_then(|bytes| Ok(preview_reference_bytes(&bytes, 640)?))
                .map(|preview| format!("data:image/png;base64,{}", STANDARD.encode(preview.png)))
                .map_err(|error| error.to_string());
            (image.id, preview)
        })
        .collect()
}
