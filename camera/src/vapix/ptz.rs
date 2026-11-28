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
    let channel = params.camera_channel.unwrap_or(1);
    Camera::validate_channel(channel)?;

    if params.info.is_some() {
        return information(&params);
    }

    if params.rpan.is_none() && params.rtilt.is_none() && params.rzoom.is_none() {
        return Err(Error::UnsupportedCommand);
    }

    if let Some(offset) = params.rpan {
        camera.pan(channel, offset)?;
    }
    if let Some(offset) = params.rtilt {
        camera.tilt(channel, offset)?;
    }
    if let Some(offset) = params.rzoom {
        camera.relative_zoom(offset)?;
    }

    Ok(text_response(StatusCode::NO_CONTENT, ""))
}

fn information(params: &PtzParams) -> Result<Response, Error> {
    if params.info != Some(1) {
        return Err(Error::InvalidInfo);
    }
    if params.rpan.is_some() || params.rtilt.is_some() || params.rzoom.is_some() {
        return Err(Error::MixedInfoAndMovement);
    }

    Ok(text_response(StatusCode::OK, AVAILABLE_COMMANDS))
}
