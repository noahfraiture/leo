use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
use thiserror::Error;

use super::ptz::text_response;
use crate::camera;

#[derive(Debug, Error)]
pub(super) enum Error {
    #[error("Only camera 1 is supported")]
    UnsupportedChannel,
    #[error("Invalid PTZ query")]
    MalformedQuery,
    #[error("info must be 1")]
    InvalidInfo,
    #[error("info cannot be combined with PTZ commands")]
    MixedInfoAndMovement,
    #[error("Unsupported PTZ command")]
    UnsupportedCommand,
    #[error(transparent)]
    Camera(#[from] camera::OutOfRange),
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        text_response(StatusCode::OK, format!("Error:{self}"))
    }
}
