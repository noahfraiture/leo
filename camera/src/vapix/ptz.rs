use axum::{
    Router,
    extract::{Query, State, rejection::QueryRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;

use crate::camera::Camera;

use super::Error;

const AVAILABLE_COMMANDS: &str =
    "Available commands:\n{camera=[n]}\nrpan=[offset]\nrtilt=[offset]\nrzoom=[offset]";

pub(crate) fn router() -> Router<Camera> {
    Router::new().route("/com/ptz.cgi", get(handle))
}

pub(super) fn text_response(status: StatusCode, body: impl Into<String>) -> Response {
    (status, [(header::CONTENT_TYPE, "text/plain")], body.into()).into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PtzParams {
    #[serde(rename = "camera")]
    /// This fixture exposes channel 1.
    camera_channel: Option<u8>,

    info: Option<u8>,
    rpan: Option<f64>,
    rtilt: Option<f64>,
    rzoom: Option<i32>,
}

async fn handle(
    State(camera): State<Camera>,
    query: Result<Query<PtzParams>, QueryRejection>,
) -> Result<Response, Error> {
    let Query(params) = query.map_err(|_| Error::MalformedQuery)?;
    if params.camera_channel.unwrap_or(1) != 1 {
        return Err(Error::UnsupportedChannel);
    }

    let movement = params.rpan.is_some() || params.rtilt.is_some() || params.rzoom.is_some();
    match (params.info, movement) {
        (Some(1), false) => Ok(text_response(StatusCode::OK, AVAILABLE_COMMANDS)),
        (Some(1), true) => Err(Error::MixedInfoAndMovement),
        (Some(_), _) => Err(Error::InvalidInfo),
        (None, false) => Err(Error::UnsupportedCommand),
        (None, true) => {
            camera.move_relative(params.rpan, params.rtilt, params.rzoom)?;
            Ok(text_response(StatusCode::NO_CONTENT, ""))
        }
    }
}
