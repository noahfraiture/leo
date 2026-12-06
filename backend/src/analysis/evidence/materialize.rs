use super::{CandidateFrame, EvidenceError, EvidenceManifest, SentImage};
use crate::MediaFile;
use crate::profiles::ImageSizePolicy;
use sha2::{Digest, Sha256};
use std::{io, path::Path, time::Duration};

/// Checks a resumed run still refers to the same recording bytes before more model work.
pub fn verify_sources(directory: &Path, manifest: &EvidenceManifest) -> Result<(), EvidenceError> {
    verify_sources_while(directory, manifest, || Ok(()))
}

/// Allow the run owner to interrupt hashing without accepting a partial source digest.
pub fn verify_sources_while(
    directory: &Path,
    manifest: &EvidenceManifest,
    mut check: impl FnMut() -> io::Result<()>,
) -> Result<(), EvidenceError> {
    for source in &manifest.sources {
        let file = MediaFile::inspect(&source_path(directory, &source.relative_path)?)?;
        if file.byte_length() != source.size_bytes
            || file.sha256_while(&mut check)? != source.sha256
        {
            return Err(EvidenceError::Invalid(
                "A recording changed since this run was created".into(),
            ));
        }
    }
    Ok(())
}

/// Extracts candidate bytes off the UI thread and records their actual sent-byte identity.
pub fn materialize_frame(
    directory: &Path,
    manifest: &EvidenceManifest,
    frame: &CandidateFrame,
    size: ImageSizePolicy,
) -> Result<(Vec<u8>, SentImage), EvidenceError> {
    let source = manifest.source_for(frame)?;
    let path = source_path(directory, &source.relative_path)?;
    let bytes = super::super::video::extract_jpeg(
        &path,
        Duration::from_millis(frame.recording_offset_ms),
        size,
    )?;
    let sent = SentImage {
        candidate_id: frame.id.clone(),
        sha256: format!("{:x}", Sha256::digest(&bytes)),
        size_bytes: bytes.len() as u64,
    };
    Ok((bytes, sent))
}

pub fn source_path(directory: &Path, relative: &Path) -> Result<std::path::PathBuf, EvidenceError> {
    if relative.is_absolute()
        || relative
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(EvidenceError::Invalid(
            "Invalid relative recording path".into(),
        ));
    }
    let path = directory.join(relative).canonicalize()?;
    if !path.starts_with(directory.canonicalize()?) {
        return Err(EvidenceError::Invalid(
            "Recording is outside the session".into(),
        ));
    }
    Ok(path)
}
