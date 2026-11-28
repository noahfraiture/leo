//! Converts a bounded source interval to a webview-playable derivative without changing recordings.
use super::{EvidenceError, EvidenceManifest, RecordingSource};
use crate::MediaFile;
use ffmpeg_sidecar::command::FfmpegCommand;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs, io,
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

const MAX_CLIP_BYTES: u64 = 64 * 1024 * 1024;
const PLAYBACK_TIMEOUT: Duration = Duration::from_secs(120);

/// A short MP4 derivative and the mapping from its playback time to the session timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlaybackClip {
    #[serde(rename = "path")]
    pub file: MediaFile,
    pub camera_id: u32,
    pub session_start_ms: u64,
    pub duration_ms: u64,
    /// Offset of the requested citation, or zero when opening a shared timeline window.
    pub citation_offset_ms: u64,
}

/// Builds up to one minute of playable context around a verified candidate citation.
/// Decode/transcode and file I/O are blocking; call from a worker, never a component render.
pub fn prepare_playback(
    directory: &Path,
    manifest: &EvidenceManifest,
    frame_id: &str,
    before_ms: u64,
    after_ms: u64,
    cache: &Path,
) -> Result<PlaybackClip, EvidenceError> {
    let frame = manifest
        .frame(frame_id)
        .ok_or_else(|| EvidenceError::Invalid("Unknown candidate citation".into()))?;
    let source = manifest.source_for(frame)?;
    if before_ms.saturating_add(after_ms) == 0 || before_ms.saturating_add(after_ms) > 60_000 {
        return Err(EvidenceError::Invalid(
            "Playback context must be between 1 millisecond and 60 seconds".into(),
        ));
    }
    let start_ms = frame.session_offset_ms.saturating_sub(before_ms);
    let end_ms = frame
        .session_offset_ms
        .saturating_add(after_ms)
        .min(manifest.duration_ms);
    if let Some(parent) = cache.parent() {
        fs::create_dir_all(parent)?;
    }
    let cache = crate::media::canonical_entry(cache)?;
    let mut clip = PlaybackRecordings::default()
        .segment_clip(
            directory,
            manifest.session_start_utc_ms,
            source,
            start_ms..end_ms,
            &cache,
        )?
        .ok_or_else(|| EvidenceError::Invalid("Playback interval is empty".into()))?;
    clip.citation_offset_ms = frame.session_offset_ms - clip.session_start_ms;
    Ok(clip)
}

/// Shares successful source verification across recording windows and checkpoint navigation.
/// Entries hold filesystem identities only, so the number of open descriptors stays bounded.
#[derive(Default)]
pub struct PlaybackRecordings {
    verified: Mutex<HashMap<PathBuf, (String, Arc<MediaFile>)>>,
}

impl PlaybackRecordings {
    /// Prepare the portions of one camera's segments that cover a bounded recording-time window.
    /// Missing footage stays a gap in the returned timeline. Other angles can load independently.
    pub fn prepare_camera(
        &self,
        directory: &Path,
        session_start_utc_ms: i64,
        camera_segments: &[RecordingSource],
        window: Range<u64>,
        cache: &Path,
    ) -> Result<Vec<PlaybackClip>, EvidenceError> {
        if window.is_empty() || window.end - window.start > 60_000 {
            return Err(EvidenceError::Invalid(
                "Invalid recording playback window".into(),
            ));
        }
        camera_segments
            .iter()
            .filter_map(|source| {
                self.segment_clip(
                    directory,
                    session_start_utc_ms,
                    source,
                    window.clone(),
                    cache,
                )
                .transpose()
            })
            .collect()
    }

    fn segment_clip(
        &self,
        directory: &Path,
        session_start_utc_ms: i64,
        source: &RecordingSource,
        window: Range<u64>,
        cache: &Path,
    ) -> Result<Option<PlaybackClip>, EvidenceError> {
        let Some((session_start_ms, start, duration)) =
            segment_interval(session_start_utc_ms, source, window.start, window.end)
        else {
            return Ok(None);
        };
        let path = super::materialize::source_path(directory, &source.relative_path)?;
        let original = self.verify(&path, source)?;
        let file = cached_clip(cache, &original, &source.sha256, start, duration)?;
        Ok(Some(PlaybackClip {
            file,
            camera_id: source.camera_id,
            session_start_ms,
            duration_ms: duration,
            citation_offset_ms: 0,
        }))
    }

    fn verify(
        &self,
        path: &Path,
        source: &RecordingSource,
    ) -> Result<Arc<MediaFile>, EvidenceError> {
        let current = MediaFile::inspect(path)?;
        if current.byte_length() != source.size_bytes {
            return Err(EvidenceError::Invalid("Recording has changed".into()));
        }
        let mut verified = self
            .verified
            .lock()
            .map_err(|_| io::Error::other("Playback source verification unavailable"))?;
        if let Some((digest, previous)) = verified.get(&current.path)
            && *digest == source.sha256
            && **previous == current
        {
            return Ok(previous.clone());
        }
        if current.sha256()? != source.sha256 {
            return Err(EvidenceError::Invalid("Recording has changed".into()));
        }
        let current = Arc::new(current);
        verified.insert(
            current.path.clone(),
            (source.sha256.clone(), current.clone()),
        );
        Ok(current)
    }
}

/// Intersect the recording-time window with the segment's UTC bounds, including pre-roll.
fn segment_interval(
    session_start: i64,
    source: &RecordingSource,
    start_ms: u64,
    end_ms: u64,
) -> Option<(u64, u64, u64)> {
    let segment = i128::from(source.start_utc_ms) - i128::from(session_start);
    let segment_end = i128::from(source.end_utc_ms) - i128::from(session_start);
    let start = i128::from(start_ms).max(segment);
    let end = i128::from(end_ms).min(segment_end);
    (end > start).then(|| (start as u64, (start - segment) as u64, (end - start) as u64))
}

// The run store supplies a canonical cache path. Check containment on both cache-hit and
// concurrent-publish paths, so a linked entry never becomes a registered playback asset.
fn cached_clip(
    cache: &Path,
    source: &MediaFile,
    digest: &str,
    start: u64,
    duration: u64,
) -> Result<MediaFile, EvidenceError> {
    let identity = format!("playback-v1:{digest}:{start}:{}", start + duration);
    let output = cache.join(format!("{:x}.mp4", Sha256::digest(identity)));
    fs::create_dir_all(cache)?;
    if cache.canonicalize()? != cache {
        return Err(EvidenceError::Invalid(
            "Playback cache must be a direct directory".into(),
        ));
    }
    match read_cached_clip(&output) {
        Ok(file) => return Ok(file),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    let temporary = tempfile::Builder::new().suffix(".mp4").tempfile_in(cache)?;
    transcode(source, start, duration, &temporary)?;
    match temporary.persist_noclobber(&output) {
        Ok(_) => {}
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.error.into()),
    }

    Ok(read_cached_clip(&output)?)
}

/// Decode the verified recording through its open descriptor and finalize a bounded webview MP4.
fn transcode(
    source: &MediaFile,
    start: u64,
    duration: u64,
    output: &tempfile::NamedTempFile,
) -> Result<(), EvidenceError> {
    const SCALE: &str = "scale=w='min(iw,1280)':h='min(ih,720)':force_original_aspect_ratio=decrease:force_divisible_by=2,setsar=1";
    let mut command = FfmpegCommand::new();
    command
        .hide_banner()
        .args(["-loglevel", "error", "-nostdin", "-y", "-ss"])
        .arg(format!("{start}ms"))
        .args(["-i", "/dev/fd/0", "-t"])
        .arg(format!("{duration}ms"))
        .args(["-map", "0:v:0", "-an", "-vf", SCALE])
        .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "23"])
        .args(["-maxrate", "4M", "-bufsize", "8M", "-pix_fmt", "yuv420p"])
        .args(["-movflags", "+faststart", "-f", "mp4"])
        .arg(output.path());
    // macOS and Linux expose the already-verified, seekable input descriptor to FFmpeg.
    let status = crate::media::run_with_input(
        command.as_inner_mut(),
        source.open()?.into(),
        PLAYBACK_TIMEOUT,
    )?;
    source.check_path()?;
    if !status.success() {
        return Err(EvidenceError::Invalid(
            "Could not prepare recording playback".into(),
        ));
    }
    let size = output.as_file().metadata()?.len();
    if !(1..=MAX_CLIP_BYTES).contains(&size) {
        return Err(EvidenceError::Invalid(
            "Playback output is empty or too large".into(),
        ));
    }
    output.as_file().sync_all()?;
    Ok(())
}

fn read_cached_clip(output: &Path) -> io::Result<MediaFile> {
    let media = MediaFile::inspect(output)?;
    if media.path != output || !(1..=MAX_CLIP_BYTES).contains(&media.byte_length()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid cached playback file",
        ));
    }
    Ok(media)
}

#[cfg(test)]
mod tests;
