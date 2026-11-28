#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("cannot open fixture {path:?}")]
    Fixture {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("fixture is not a regular file: {0:?}")]
    FixtureNotFile(std::path::PathBuf),
    #[error("HTTP server {address} failed")]
    Http {
        address: std::net::SocketAddr,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to listen for Ctrl-C")]
    ShutdownSignal(#[source] std::io::Error),
    #[error(transparent)]
    Rtsp(#[from] crate::rtsp::Error),
}
