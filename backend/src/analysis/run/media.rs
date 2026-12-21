use std::{io::Read, path::Path};
use tokio_util::sync::CancellationToken;

use super::super::{CandidateFrame, RecordingSource, SentImage, materialize_frame};
use super::{JobRecord, RunError, RunResult, RunSnapshot, RunStore, store};
use crate::model::{ImageFormat, ImageRole, StructuredImage};
use crate::profiles::ImageSizePolicy;

/// Images and their identities for a single bounded request; never the complete recording.
#[derive(Default)]
pub struct PreparedImages {
    pub images: Vec<StructuredImage>,
    pub sent_images: Vec<SentImage>,
    pub reference_hashes: Vec<(String, String)>,
}

/// Prepares frozen references and cached candidate images on a blocking worker.
pub fn prepare_images(
    store: &RunStore,
    snapshot: &RunSnapshot,
    job: &JobRecord,
    pause: &CancellationToken,
) -> RunResult<PreparedImages> {
    let mut images = Vec::new();
    let mut reference_hashes = Vec::new();
    for example in super::examples::for_checkpoint(&snapshot.inputs.exercise, job.criterion_id) {
        let image = example.prepare(store, snapshot)?;
        reference_hashes.push((image.id.clone(), store::hash(&image.bytes)));
        images.push(image);
    }
    let (candidates, sent_images) = candidates(store, snapshot, job, pause)?;
    images.extend(candidates);
    Ok(PreparedImages {
        images,
        sent_images,
        reference_hashes,
    })
}

/// Frame IDs and offsets repeat across recordings. A cache entry belongs to one source file.
pub fn candidate_cache_key(
    source: &RecordingSource,
    frame: &CandidateFrame,
    size: ImageSizePolicy,
) -> RunResult<String> {
    Ok(store::hash(&serde_json::to_vec(&(
        &source.sha256,
        frame,
        size,
    ))?))
}

fn cached_frame(path: &Path, sent: &SentImage, id: &str) -> RunResult<Vec<u8>> {
    let file = crate::MediaFile::inspect(path)?;
    if sent.candidate_id != id || sent.size_bytes != file.byte_length() || sent.size_bytes == 0 {
        return Err(RunError::Invalid("Candidate image cache changed".into()));
    }
    let mut bytes = Vec::new();
    let mut reader = file.open()?;
    (&mut reader)
        .take(sent.size_bytes)
        .read_to_end(&mut bytes)?;
    file.check_reader(&reader)?;
    if sent.sha256 != store::hash(&bytes) {
        return Err(RunError::Invalid("Candidate image cache changed".into()));
    }
    Ok(bytes)
}

fn candidates(
    store: &RunStore,
    snapshot: &RunSnapshot,
    job: &JobRecord,
    pause: &CancellationToken,
) -> RunResult<(Vec<StructuredImage>, Vec<SentImage>)> {
    let cache = store.directory(snapshot.inputs.id)?.join("cache");
    store::ensure_directory(&cache)?;
    let mut images = Vec::new();
    let mut sent_images = Vec::new();
    for id in &job.frame_ids {
        if pause.is_cancelled() {
            return Err(RunError::PauseRequested);
        }
        let frame = snapshot
            .checkpoint
            .evidence
            .frame(id)
            .ok_or_else(|| RunError::Invalid("Unknown candidate image".into()))?;
        let source = snapshot.checkpoint.evidence.source_for(frame)?;
        let cache_key =
            candidate_cache_key(source, frame, snapshot.inputs.evidence_policy.image_size)?;
        let image_path = cache.join(format!("{cache_key}.jpg"));
        let identity_path = cache.join(format!("{cache_key}.json"));
        let (bytes, sent) = if identity_path.try_exists()? && image_path.try_exists()? {
            let sent: SentImage = store::read_json(&identity_path)?;
            let bytes = cached_frame(&image_path, &sent, id)?;
            (bytes, sent)
        } else {
            let (bytes, sent) = materialize_frame(
                &store.session_directory,
                &snapshot.checkpoint.evidence,
                frame,
                snapshot.inputs.evidence_policy.image_size,
            )?;
            if identity_path.try_exists()? && store::read_json::<SentImage>(&identity_path)? != sent
            {
                return Err(RunError::Invalid(
                    "Recreated candidate image differs from its saved identity".into(),
                ));
            }
            store::write_bytes(&image_path, &bytes, true)?;
            store::write_json(&identity_path, &sent, true)?;
            (bytes, sent)
        };
        images.push(StructuredImage {
            id: id.clone(),
            role: ImageRole::Candidate,
            description: format!(
                "Camera {}, session offset {} ms",
                frame.camera_id, frame.session_offset_ms
            ),
            bytes,
            format: ImageFormat::Jpeg,
            detail: snapshot.inputs.evidence_policy.image_detail,
        });
        sent_images.push(sent);
    }
    Ok((images, sent_images))
}
