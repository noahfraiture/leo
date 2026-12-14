//! Resolve a bounded portion of each participating camera on the frozen recording timeline.
use backend::analysis::{PlaybackRecordings, RecordingSource, RunStore};
use dioxus::prelude::*;
use serde::Serialize;
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};
use uuid::Uuid;

use super::AnalysisContext;
use crate::media::MediaRegistry;

/// Navigation on the shared recording clock, in milliseconds. Seeking to a pin leaves it paused.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaybackCommand {
    Seek(u64),
    PlayClip { start: u64, end: u64 },
}

impl PlaybackCommand {
    /// Issue a distinct request so a second click on a clip replays it from the start.
    pub fn send(self, mut context: AnalysisContext, session_id: Uuid, run_id: Uuid) {
        if let Some(entry) = context
            .state
            .write()
            .sessions
            .get_mut(&session_id)
            .and_then(|s| s.runs.get_mut(&run_id))
            .filter(|r| r.available)
        {
            entry.playback_request = Some((Uuid::new_v4(), self));
        }
    }
}

/// Recording layout for a mounted player. Seeks only need segment identities and timing.
pub struct PlaybackSource {
    directory: PathBuf,
    recordings: Arc<PlaybackRecordings>,
    run_id: Uuid,
    session_start_utc_ms: i64,
    pub duration_ms: u64,
    pub cameras: BTreeMap<u32, Vec<RecordingSource>>,
}

impl PlaybackSource {
    /// A window fits within the bounded FFmpeg derivative budget. Gaps stay on the same clock.
    pub const WINDOW_MS: u64 = 30_000;

    /// Includes every participating camera, including an angle with no surviving segments.
    pub fn from_run(context: AnalysisContext, session_id: Uuid, run_id: Uuid) -> Option<Self> {
        let state = context.state.peek();
        let session = state.sessions.get(&session_id)?;
        let entry = session.runs.get(&run_id).filter(|r| r.available)?;
        let manifest = &entry.snapshot.checkpoint.evidence;
        let mut cameras: BTreeMap<_, Vec<_>> = manifest
            .eligible_periods
            .iter()
            .map(|period| (period.camera_id, Vec::new()))
            .collect();
        for segment in &manifest.sources {
            if let Some(camera) = cameras.get_mut(&segment.camera_id) {
                camera.push(segment.clone());
            }
        }
        Some(Self {
            directory: session.directory.clone(),
            recordings: session.recordings.clone(),
            run_id,
            session_start_utc_ms: manifest.session_start_utc_ms,
            duration_ms: manifest.duration_ms,
            cameras,
        })
    }

    /// Slow media I/O runs outside the desktop event loop. A damaged angle leaves the others usable.
    pub async fn prepare(
        self: Arc<Self>,
        start_ms: u64,
        camera_ids: Vec<u32>,
        media: MediaRegistry,
    ) -> Result<BTreeMap<u32, CameraMedia>, String> {
        tokio::task::spawn_blocking(move || {
            let cache = RunStore::new(&self.directory)
                .playback_cache(self.run_id)
                .map_err(|err| err.to_string())?;
            let end_ms = start_ms
                .saturating_add(Self::WINDOW_MS)
                .min(self.duration_ms);
            let mut angles = BTreeMap::new();
            for camera in camera_ids {
                let Some(segments) = self.cameras.get(&camera) else {
                    continue;
                };
                let clips = self
                    .recordings
                    .prepare_camera(
                        &self.directory,
                        self.session_start_utc_ms,
                        segments,
                        start_ms..end_ms,
                        &cache,
                    )
                    .map_err(|err| err.to_string())
                    .and_then(|clips| {
                        clips
                            .into_iter()
                            .map(|clip| {
                                Ok(PlayableSegment {
                                    start_ms: clip.session_start_ms,
                                    end_ms: clip.session_start_ms + clip.duration_ms,
                                    url: media.register(clip.file)?,
                                })
                            })
                            .collect()
                    });
                angles.insert(
                    camera,
                    match clips {
                        Ok(clips) => CameraMedia::Clips(clips),
                        Err(message) => CameraMedia::Error(message),
                    },
                );
            }
            Ok(angles)
        })
        .await
        .map_err(|_| "Playback preparation could not finish.".to_string())?
    }
}

/// Prepared clips or a loading failure for a single camera.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CameraMedia {
    Clips(Vec<PlayableSegment>),
    Error(String),
}

/// Half-open recording interval and its webview-registered MP4.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayableSegment {
    start_ms: u64,
    end_ms: u64,
    url: String,
}
