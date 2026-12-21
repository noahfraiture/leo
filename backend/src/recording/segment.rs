//! Discovers finalized camera segments and validates their timing with bounded FFprobe calls.

use std::{
    collections::HashSet,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Duration,
};

use super::{
    error::{Error, Result},
    probe::probe_media,
};

const DISCOVERY_PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// One finalized local recording segment with exclusive UTC bounds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingSegment {
    pub camera_id: u32,
    pub start_utc_ms: i64,
    pub end_utc_ms: i64,
    /// Direct finalized-file path discovered without following links.
    pub path: PathBuf,
}

/// Duration of an imported, normalized local video, in milliseconds.
pub fn video_duration_ms(path: &Path) -> Result<u64> {
    let probe = probe_media(
        &ffmpeg_sidecar::ffprobe::ffprobe_path(),
        path,
        DISCOVERY_PROBE_TIMEOUT,
        &AtomicBool::new(false),
    )?;
    u64::try_from(probe.media_span_ms).map_err(|_| Error::InvalidMedia)
}

/// Lists finalized MKV segments directly beneath the requested camera directories.
pub fn list_segments(recordings_root: &Path, camera_ids: &[u32]) -> Result<Vec<RecordingSegment>> {
    list_segments_with_ffprobe(
        recordings_root,
        camera_ids,
        &ffmpeg_sidecar::ffprobe::ffprobe_path(),
    )
}

fn list_segments_with_ffprobe(
    recordings_root: &Path,
    camera_ids: &[u32],
    ffprobe: &Path,
) -> Result<Vec<RecordingSegment>> {
    validate_camera_ids(camera_ids)?;
    if !fs::symlink_metadata(recordings_root).is_ok_and(|metadata| metadata.file_type().is_dir()) {
        return Err(Error::InvalidRecordingsRoot);
    }

    let shutdown = AtomicBool::new(false);
    let mut segments = Vec::new();
    for &camera_id in camera_ids {
        let camera_directory = recordings_root.join(format!("camera-{camera_id}"));
        if !fs::symlink_metadata(&camera_directory)
            .is_ok_and(|metadata| metadata.file_type().is_dir())
        {
            return Err(Error::InvalidCameraDirectory { camera_id });
        }

        for entry in fs::read_dir(&camera_directory)? {
            let path = entry?.path();
            let metadata = fs::symlink_metadata(&path)?;
            if metadata.file_type().is_symlink() {
                tracing::warn!(
                    camera_id,
                    path = %path.display(),
                    "invalid direct recording entry"
                );
                return Err(Error::InvalidSegmentEntry { camera_id });
            }
            if !metadata.file_type().is_file() || path.extension() != Some(OsStr::new("mkv")) {
                continue;
            }
            let Some(start_utc_ms) = path
                .file_stem()
                .and_then(OsStr::to_str)
                .and_then(|stem| stem.parse::<i64>().ok())
            else {
                continue;
            };

            let segment =
                probe_media(ffprobe, &path, DISCOVERY_PROBE_TIMEOUT, &shutdown).and_then(|probe| {
                    let end_utc_ms = start_utc_ms
                        .checked_add(probe.media_span_ms)
                        .ok_or(Error::TimestampOverflow)?;
                    Ok(RecordingSegment {
                        camera_id,
                        start_utc_ms,
                        end_utc_ms,
                        path: path.clone(),
                    })
                });
            match segment {
                Ok(segment) => segments.push(segment),
                Err(error) => {
                    tracing::warn!(
                        camera_id,
                        path = %path.display(),
                        "invalid finalized recording segment"
                    );
                    return Err(error);
                }
            }
        }
    }

    segments.sort_by_key(|segment| (segment.camera_id, segment.start_utc_ms));
    for pair in segments.windows(2) {
        if pair[0].camera_id == pair[1].camera_id && pair[1].start_utc_ms < pair[0].end_utc_ms {
            tracing::warn!(
                camera_id = pair[1].camera_id,
                path = %pair[1].path.display(),
                "invalid finalized recording segment"
            );
            return Err(Error::OverlappingSegments {
                camera_id: pair[1].camera_id,
            });
        }
    }

    tracing::info!(
        camera_count = camera_ids.len(),
        segment_count = segments.len(),
        "discovered finalized recording segments"
    );
    Ok(segments)
}

fn validate_camera_ids(camera_ids: &[u32]) -> Result<()> {
    if camera_ids.is_empty() {
        return Err(Error::EmptyCameraList);
    }
    let mut seen = HashSet::with_capacity(camera_ids.len());
    for &camera_id in camera_ids {
        if camera_id == 0 {
            return Err(Error::ZeroCameraId);
        }
        if !seen.insert(camera_id) {
            return Err(Error::DuplicateCamera { camera_id });
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
#[path = "tests/segment.rs"]
mod tests;
