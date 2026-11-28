use std::{net::SocketAddr, process::ExitStatus, time::Duration};

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("fixture publisher failed")]
    Publisher(#[from] std::io::Error),
    #[error("fixture publisher exited unexpectedly: {0}")]
    PublisherExit(ExitStatus),
    #[error("failed to create temporary MediaMTX configuration")]
    CreateConfig(#[source] std::io::Error),
    #[error("failed to write temporary MediaMTX configuration")]
    WriteConfig(#[source] std::io::Error),
    #[error("mediamtx executable was not found on PATH")]
    MediaMtxNotFound(#[source] std::io::Error),
    #[error("failed to start mediamtx")]
    Spawn(#[source] std::io::Error),
    #[error("mediamtx exited before RTSP became ready: {0}")]
    ExitedBeforeReady(ExitStatus),
    #[error("RTSP listener {address} did not become ready within {timeout:?}")]
    ReadinessTimeout {
        address: SocketAddr,
        timeout: Duration,
    },
    #[error("failed while waiting for mediamtx")]
    Wait(#[source] std::io::Error),
    #[error("mediamtx exited unexpectedly: {0}")]
    UnexpectedExit(ExitStatus),
    #[error("failed to stop mediamtx")]
    Stop(#[source] std::io::Error),
}
