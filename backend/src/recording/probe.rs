//! Short-lived recorder executable checks and FFprobe media inspection.
use std::{
    io::{self, Read},
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use serde::Deserialize;

use super::error::{Error, Result};

const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Fail startup if a required executable is absent, unresponsive or exits unsuccessfully.
pub fn preflight(executable: &Path, timeout: Duration) -> Result<()> {
    let started = Instant::now();
    let child = Command::new(executable)
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let status = wait(
        child,
        started,
        timeout,
        None,
        Error::RecorderPreflightTimeout,
    )?;
    if !status.success() {
        return Err(Error::RecorderPreflightFailed);
    }
    Ok(())
}

/// FFprobe timing needed to align and bound one local recording segment.
#[derive(Debug)]
pub struct ProbedMedia {
    /// Container start time rounded down to milliseconds.
    pub start_time_ms: i64,
    /// Positive media span after subtracting the rounded container start.
    pub media_span_ms: i64,
}

#[derive(Deserialize)]
struct ProbeOutput {
    streams: Vec<ProbeStream>,
    format: ProbeFormat,
}

#[derive(Deserialize)]
struct ProbeStream {
    index: u32,
}

#[derive(Deserialize)]
struct ProbeFormat {
    start_time: String,
    duration: String,
}

/// Probes one media file with bounded process and stdout-reader lifetimes.
pub fn probe_media(
    ffprobe: &Path,
    path: &Path,
    timeout: Duration,
    shutdown: &AtomicBool,
) -> Result<ProbedMedia> {
    if shutdown.load(Ordering::Relaxed) {
        return Err(Error::Shutdown);
    }

    let started = Instant::now();
    let mut child = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v",
            "-show_entries",
            "stream=index:format=start_time,duration",
            "-of",
            "json",
        ])
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // Drain concurrently so a full pipe cannot block the child while we wait for its exit.
    let reader = match read_stdout(&mut child) {
        Ok(reader) => reader,
        Err(error) => {
            terminate(child);
            return Err(error.into());
        }
    };
    let status = wait(child, started, timeout, Some(shutdown), Error::ProbeTimeout);
    // Always join, including on timeout. A process failure takes precedence over a read error.
    let output = reader.join();
    if !status?.success() {
        return Err(Error::InvalidMedia);
    }
    let bytes = output.map_err(|_| io::Error::other("FFprobe stdout reader panicked"))??;
    parse_probe_output(&bytes)
}

fn read_stdout(child: &mut Child) -> io::Result<thread::JoinHandle<io::Result<Vec<u8>>>> {
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("FFprobe stdout was not piped"))?;
    thread::Builder::new()
        .name("ffprobe-stdout".into())
        .spawn(move || {
            let mut output = Vec::new();
            stdout.read_to_end(&mut output)?;
            Ok(output)
        })
}

/// The deadline includes spawning. A successful try_wait has already reaped the process.
fn wait(
    mut child: Child,
    started: Instant,
    timeout: Duration,
    shutdown: Option<&AtomicBool>,
    timeout_error: Error,
) -> Result<ExitStatus> {
    let error = loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(error) => break Error::Io(error),
        }
        if shutdown.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            break Error::Shutdown;
        }
        let remaining = timeout.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            break timeout_error;
        }
        thread::sleep(POLL_INTERVAL.min(remaining));
    };
    terminate(child);
    Err(error)
}

fn terminate(mut child: Child) {
    // Exit can race with kill. Always reap and preserve the original failure.
    let _ = child.kill();
    if let Err(error) = child.wait() {
        tracing::error!(%error, "could not reap recorder probe");
    }
}

fn parse_probe_output(output: &[u8]) -> Result<ProbedMedia> {
    let output: ProbeOutput = serde_json::from_slice(output).map_err(Error::ProbeJson)?;
    let [stream] = output.streams.as_slice() else {
        return Err(Error::InvalidMedia);
    };
    let _ = stream.index;
    // Round FFprobe's fractional seconds to nanoseconds before flooring or ceiling to ms.
    // Multiplying floats directly can turn an exact 2.007 s into an apparent 2008 ms.
    let start = probe_time(&output.format.start_time)?;
    let duration = probe_time(&output.format.duration)?;
    let start_time_ms =
        i64::try_from(start.as_millis()).map_err(|_| Error::InvalidMediaDuration)?;
    let duration_ms = i64::try_from(duration.as_nanos().div_ceil(1_000_000))
        .map_err(|_| Error::InvalidMediaDuration)?;
    let media_span_ms = duration_ms
        .checked_sub(start_time_ms)
        .filter(|span| *span > 0)
        .ok_or(Error::InvalidMediaDuration)?;
    Ok(ProbedMedia {
        start_time_ms,
        media_span_ms,
    })
}

fn probe_time(value: &str) -> Result<Duration> {
    let seconds = value.parse().map_err(|_| Error::InvalidMediaDuration)?;
    Duration::try_from_secs_f64(seconds).map_err(|_| Error::InvalidMediaDuration)
}
