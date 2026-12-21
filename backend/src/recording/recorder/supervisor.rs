//! One camera retries independently and hands back its finalized segments when stopped.
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering, mpsc::Sender},
    thread,
    time::Instant,
};
use uuid::Uuid;

use super::{
    AttemptConfig, AttemptResult, CHILD_POLL_INTERVAL, Error, RecorderEvent, RecorderSettings,
    RecorderSignals, RecorderStatus, RecordingCamera, RecordingSegment, Result, StartupEvent,
    StartupState, finalize_attempt, run_attempt_with_ready, startup_guard, startup_is_published,
    utc_now_ms,
};

/// Owned by one thread. Only the recording signals and startup channel cross cameras.
pub struct CameraSupervisor {
    pub camera: RecordingCamera,
    pub directory: PathBuf,
    pub settings: RecorderSettings,
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub deadline: Instant,
    pub signals: Arc<RecorderSignals>,
    pub startup_events: Sender<StartupEvent>,
}

impl CameraSupervisor {
    /// Fail startup until Start has been acknowledged. Later failures fault the active session.
    pub fn run(self) -> Result<Vec<RecordingSegment>> {
        let result = self.record();
        if let Err(error) = &result
            && self.failure_is_post_start()
        {
            self.signals.emit_fault_once(Some(self.camera.id), error);
        }
        result
    }

    fn record(&self) -> Result<Vec<RecordingSegment>> {
        let camera_id = self.camera.id;
        let signals = &self.signals;
        self.status(RecorderStatus::Starting)?;
        let mut initial = true;
        let mut segments: Vec<RecordingSegment> = Vec::new();
        while !signals.cancelled() {
            let attempt_id = Uuid::new_v4();
            let partial = self
                .directory
                .join(format!(".attempt-{attempt_id}.partial.mkv"));
            tracing::info!(camera_id, %attempt_id, "spawning recorder attempt");
            if !initial && signals.cancelled() {
                break;
            }
            let attempt = self.attempt(attempt_id, &partial, initial)?;
            if initial && !attempt.stopped && !self.failure_is_post_start() {
                return Err(Error::RecorderStartupFailed);
            }
            if !startup_is_published(&signals.startup) || signals.shutdown.load(Ordering::Relaxed) {
                return Ok(segments);
            }

            // Stop still promotes a usable last attempt. Runtime shutdown cancels probing.
            match finalize_attempt(
                camera_id,
                &partial,
                &self.ffprobe,
                self.settings.io_timeout,
                &signals.shutdown,
                attempt.media_zero_utc_ms,
                segments.last().map(|segment| segment.end_utc_ms),
            ) {
                Ok(Some(segment)) => {
                    tracing::info!(camera_id, %attempt_id, path = %segment.path.display(), "finalized recorder attempt");
                    segments.push(segment);
                }
                Ok(None) => {}
                Err(Error::Shutdown) if signals.shutdown.load(Ordering::Relaxed) => {
                    return Ok(segments);
                }
                Err(error) => return Err(error),
            }
            if attempt.stopped {
                break;
            }

            tracing::info!(camera_id, %attempt_id, "recorder attempt exited");
            self.status(RecorderStatus::Reconnecting)?;
            self.wait_to_retry()?;
            initial = false;
        }
        if startup_is_published(&signals.startup) && !signals.shutdown.load(Ordering::Relaxed) {
            tracing::info!(camera_id, "recorder stopped");
            self.status(RecorderStatus::Stopped)?;
        }
        Ok(segments)
    }

    fn attempt(
        &self,
        attempt_id: Uuid,
        partial_path: &Path,
        initial: bool,
    ) -> Result<AttemptResult> {
        let camera_id = self.camera.id;
        run_attempt_with_ready(
            AttemptConfig {
                ffmpeg: &self.ffmpeg,
                rtsp_url: &self.camera.rtsp_url,
                partial_path,
                io_timeout: self.settings.io_timeout,
                stop_timeout: self.settings.stop_timeout,
            },
            &self.signals.stop,
            &self.signals.shutdown,
            initial.then_some(self.deadline),
            |_| {
                self.status(RecorderStatus::Recording)?;
                if initial {
                    self.startup_events
                        .send(StartupEvent::Ready { camera_id })
                        .map_err(|_| Error::RecorderCommandClosed)?;
                }
                tracing::info!(camera_id, %attempt_id, "recorder attempt ready");
                Ok(())
            },
            || {
                // Invalidate a pending Start before the child finishes draining stderr.
                self.failure_is_post_start();
            },
            utc_now_ms,
        )
    }

    fn failure_is_post_start(&self) -> bool {
        let mut state = startup_guard(&self.signals.startup);
        match *state {
            StartupState::Pending => {
                *state = StartupState::Failed;
                drop(state);
                let _ = self.startup_events.send(StartupEvent::Failed);
                false
            }
            StartupState::Published => true,
            StartupState::Failed | StartupState::Cancelled => false,
        }
    }

    fn status(&self, status: RecorderStatus) -> Result<()> {
        self.signals
            .events
            .send(RecorderEvent::Status {
                camera_id: self.camera.id,
                status,
                message: (status == RecorderStatus::Reconnecting)
                    .then(|| "recording interrupted; retrying".into()),
            })
            .map_err(|_| Error::RecorderEventReceiverClosed)
    }

    fn wait_to_retry(&self) -> Result<()> {
        tracing::info!(camera_id = self.camera.id, "waiting to reconnect recorder");
        let deadline = Instant::now()
            .checked_add(self.settings.retry_delay)
            .ok_or(Error::InvalidRecorderTimeout)?;
        while !self.signals.cancelled() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            thread::sleep(CHILD_POLL_INTERVAL.min(remaining));
        }
        if self.signals.cancelled() {
            return Ok(());
        }
        probe_storage(&self.directory).inspect_err(|_| {
            tracing::warn!(camera_id = self.camera.id, "recorder storage probe failed");
        })
    }
}

/// A missing or unwritable camera directory is a storage fault, not a stream interruption.
fn probe_storage(directory: &Path) -> Result<()> {
    let path = directory.join(format!(".storage-probe-{}", Uuid::new_v4()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    let written = file.write_all(&[0]).and_then(|_| file.sync_all());
    drop(file);
    let removed = fs::remove_file(path);
    written?;
    removed?;
    Ok(())
}
