/// A control failure that can be shown without disclosing camera credentials.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid camera control address or RTSP channel")]
    InvalidEndpoint,
    #[error("the camera does not advertise relative zoom on this channel")]
    Unsupported,
    #[error("the camera denied permission to zoom")]
    PermissionDenied,
    #[error("the camera rejected the zoom request")]
    Rejected,
    #[error("Leo could not reach the camera's zoom controls.")]
    Unreachable,
    #[error("could not communicate with the camera control endpoint")]
    Unavailable,
}

// reqwest errors can contain the full request URL. Keep transport diagnostics private.
impl From<reqwest::Error> for Error {
    fn from(_: reqwest::Error) -> Self {
        Self::Unreachable
    }
}
