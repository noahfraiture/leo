//! One-step Axis VAPIX zoom, independent of the RTSP recorder lifecycle.

mod error;
mod ptz;
mod tls;
pub use error::Error;

use ptz::Ptz;
use reqwest::StatusCode;

/// Direction of a single bounded zoom movement.
#[derive(Clone, Copy, Debug)]
pub enum ZoomDirection {
    In,
    Out,
}

/// Apply one relative zoom step to the channel selected by the stream URL.
/// An explicit HTTP(S) origin owns its credentials. By default use the RTSP host and
/// credentials over HTTPS on the standard port.
pub async fn step(
    rtsp_url: &str,
    control_url: Option<&str>,
    direction: ZoomDirection,
) -> Result<(), Error> {
    let mut camera = Ptz::new(rtsp_url, control_url)?;
    let mut response = camera.get("info", "1", StatusCode::OK).await?;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > 64 * 1024 {
            return Err(Error::Rejected);
        }
        body.extend_from_slice(&chunk);
    }

    let commands = String::from_utf8_lossy(&body);
    if commands
        .lines()
        .map(str::trim)
        .eq(["Error:", "PTZ disabled"])
    {
        return Err(Error::Unsupported);
    }
    if !commands.trim_start().starts_with("Available commands") {
        return Err(Error::Rejected);
    }
    if !commands
        .split_ascii_whitespace()
        .any(|s| s.starts_with("rzoom="))
    {
        return Err(Error::Unsupported);
    }

    let offset = match direction {
        ZoomDirection::In => "1000",
        ZoomDirection::Out => "-1000",
    };
    // Only a lost response to the movement itself can leave the zoom uncertain.
    camera
        .get("rzoom", offset, StatusCode::NO_CONTENT)
        .await
        .map_err(|error| match error {
            Error::Unreachable => Error::Unavailable,
            other => other,
        })?;
    Ok(())
}
