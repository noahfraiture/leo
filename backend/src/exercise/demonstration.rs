//! Import instructor videos as immutable H.264 MP4s with a clock shared by all checkpoint clips.
use super::{Checklist, Error, Result, persistence};
use crate::{media, recording::video_duration_ms};
use ffmpeg_sidecar::command::FfmpegCommand;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::{fs, path::Path, sync::Arc, time::Duration};
use uuid::Uuid;

/// Immutable, webview-playable import of the instructor's full demonstration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DemonstrationVideo {
    pub id: Uuid,
    pub name: String,
    pub duration_ms: u64,
    pub byte_length: u64,
    pub sha256: String,
}

/// Half-open interval on the demonstration clock, attached to a stable checkpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DemonstrationClip {
    pub criterion_id: Uuid,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// Every clip in an exercise points into the same immutable video.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Demonstration {
    pub video: DemonstrationVideo,
    pub clips: Vec<DemonstrationClip>,
}

/// An unsaved import. Its temporary MP4 lives until its last editor or preview releases it.
#[derive(Clone, Debug)]
pub struct StagedDemonstration {
    pub video: DemonstrationVideo,
    pub exercise_id: Uuid,
    pub media: media::MediaFile,
    _temporary: Arc<tempfile::TempPath>,
}

/// Install a complete original while the exercise writer lock is held. A retry can reuse it.
pub fn install(staged: &StagedDemonstration, assets: &Path) -> Result<bool> {
    persistence::ensure_directory(assets)?;
    let id = staged.video.id;
    let metadata = assets.join(format!("{id}.json"));
    if metadata.try_exists()? {
        return Ok(false);
    }
    let path = assets.join(format!("{id}.mp4"));
    // Snapshot the original without altering an active preview's file identity or timestamp.
    let mut copy = tempfile::NamedTempFile::new_in(assets)?;
    let mut source = staged.media.open()?;
    std::io::copy(&mut source, &mut copy)?;
    staged.media.check_reader(&source)?;
    copy.as_file().sync_all()?;
    copy.persist_noclobber(&path).map_err(|error| error.error)?;
    if let Err(error) = persistence::write_json(&metadata, &staged.video, false) {
        let _ = fs::remove_file(&metadata);
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(true)
}

/// Normalize the chosen local video once, preserving its full visual sequence and optional audio.
pub fn import(exercise_id: Uuid, source: &Path) -> Result<StagedDemonstration> {
    let input = media::MediaFile::inspect(&source.canonicalize()?)?.open()?;
    let temporary = tempfile::Builder::new().suffix(".mp4").tempfile()?;
    let mut command = FfmpegCommand::new();
    command
        .hide_banner()
        .args([
            "-loglevel",
            "error",
            "-nostdin",
            "-y",
            // Probe the selected file's bytes. The demuxer can read only its seekable descriptor.
            "-protocol_whitelist",
            "fd",
            "-format_whitelist",
            "mov,matroska,avi",
            "-i",
            "fd:",
        ])
        .args([
            "-map",
            "0:V:0",
            "-map",
            "0:a:0?",
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-vf",
            "scale=ceil(iw/2)*2:ceil(ih/2)*2",
            "-c:v",
            "libx264",
            "-crf",
            "19",
            "-preset",
            "veryfast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-af",
            "apad",
            "-shortest",
            "-movflags",
            "+faststart",
            "-f",
            "mp4",
        ])
        .arg(temporary.path());
    if !media::run_with_input(
        command.as_inner_mut(),
        input.into(),
        Duration::from_secs(3600),
    )?
    .success()
    {
        return Err(Error::Invalid(
            "Choose a self-contained MP4, MOV, MKV, WebM, or AVI video that FFmpeg can decode"
                .into(),
        ));
    }
    let duration_ms = video_duration_ms(temporary.path())
        .map_err(|_| Error::Invalid("Could not read the demonstration duration".into()))?;
    let file = media::MediaFile::inspect(temporary.path())?;
    let video = DemonstrationVideo {
        id: Uuid::new_v4(),
        name: source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        sha256: file.sha256()?,
        byte_length: file.byte_length(),
        duration_ms,
    };
    temporary.as_file().sync_all()?;
    Ok(StagedDemonstration {
        video,
        exercise_id,
        media: file,
        _temporary: Arc::new(temporary.into_temp_path()),
    })
}

impl DemonstrationVideo {
    /// Verify the immutable MP4 against the frozen identity before registering or decoding it.
    pub fn verified_path(&self, directory: &Path) -> Result<media::MediaFile> {
        persistence::require_directory(directory)?;
        let file = media::MediaFile::inspect(&directory.join(format!("{}.mp4", self.id)))?;
        if file.byte_length() != self.byte_length || file.sha256()? != self.sha256 {
            return Err(Error::ChangedAsset(self.id));
        }
        Ok(file)
    }
}

impl Demonstration {
    /// Check saved ranges against the video timeline and the exercise's stable checkpoint identities.
    pub fn validate(&self, checklist: &Checklist) -> Result<()> {
        if self.video.id.is_nil() || self.video.duration_ms == 0 {
            return Err(Error::Invalid(
                "Choose a playable demonstration video".into(),
            ));
        }
        let criteria: HashSet<_> = checklist.criteria.iter().map(|item| item.id).collect();
        let mut ranges = HashSet::new();
        for clip in &self.clips {
            if !criteria.contains(&clip.criterion_id)
                || clip.start_ms >= clip.end_ms
                || clip.end_ms > self.video.duration_ms
            {
                return Err(Error::Invalid("A demonstration clip must belong to an existing checkpoint and fit within the video".into()));
            }
            if !ranges.insert((clip.criterion_id, clip.start_ms, clip.end_ms)) {
                return Err(Error::Invalid(
                    "This clip is already attached to the checkpoint".into(),
                ));
            }
        }
        Ok(())
    }
}
