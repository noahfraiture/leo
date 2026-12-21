//! Transport regressions that the anonymous streaming fixture cannot exercise.

use axum::{
    Router,
    http::{
        HeaderMap, StatusCode, Uri,
        header::{AUTHORIZATION, WWW_AUTHENTICATE},
    },
    response::IntoResponse,
    routing::get,
};
use backend::zoom::{self, ZoomDirection};

async fn camera_origin(router: Router) -> String {
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = socket.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
    format!("http://operator:secret@{addr}")
}

#[tokio::test]
async fn digest_challenge_signs_the_requested_channel_and_command() {
    let route = get(|uri: Uri, headers: HeaderMap| async move {
        let Some(auth) = headers.get(AUTHORIZATION) else {
            assert_eq!(uri.query(), Some("camera=3&info=1"));
            return (
                StatusCode::UNAUTHORIZED,
                [(
                    WWW_AUTHENTICATE,
                    r#"Digest realm="fixture", nonce="test", qop="auth", algorithm=SHA-256"#,
                )],
            )
                .into_response();
        };
        let auth = auth.to_str().unwrap();
        assert!(auth.starts_with("Digest "));
        assert!(auth.contains("username=\"operator\""));
        assert!(auth.contains(&format!("uri=\"{uri}\"")));
        match uri.query() {
            Some("camera=3&info=1") => {
                assert!(auth.contains("nc=00000001"));
                "Available commands:\nrzoom=[offset]".into_response()
            }
            Some("camera=3&rzoom=-1000") => {
                assert!(auth.contains("nc=00000002"));
                StatusCode::NO_CONTENT.into_response()
            }
            _ => StatusCode::BAD_REQUEST.into_response(),
        }
    });
    let origin = camera_origin(Router::new().route("/axis-cgi/com/ptz.cgi", route)).await;
    zoom::step(
        "rtsp://fixture/video?camera=3",
        Some(&origin),
        ZoomDirection::Out,
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn http_basic_challenge_never_receives_camera_credentials() {
    let route = get(|headers: HeaderMap| async move {
        assert!(!headers.contains_key(AUTHORIZATION));
        (
            StatusCode::UNAUTHORIZED,
            [(WWW_AUTHENTICATE, "Basic realm=\"fixture\"")],
        )
    });
    let origin = camera_origin(Router::new().route("/axis-cgi/com/ptz.cgi", route)).await;
    let result = zoom::step("rtsp://fixture/video", Some(&origin), ZoomDirection::In).await;
    assert!(matches!(result, Err(zoom::Error::PermissionDenied)));
}

#[tokio::test]
async fn disabled_ptz_returns_unsupported_at_the_capability_check() {
    let route = get(|uri: Uri| async move {
        assert_eq!(uri.query(), Some("camera=1&info=1"));
        "Error:\r\nPTZ disabled\r\n"
    });
    let origin = camera_origin(Router::new().route("/axis-cgi/com/ptz.cgi", route)).await;
    let result = zoom::step("rtsp://fixture/video", Some(&origin), ZoomDirection::In).await;
    assert!(matches!(result, Err(zoom::Error::Unsupported)));
}

#[tokio::test]
async fn only_a_timeout_during_movement_leaves_zoom_unconfirmed() {
    // Channel 1 never answers. Channel 2 times out after acknowledging support.
    let route = get(|uri: Uri| async move {
        if uri.query() == Some("camera=2&info=1") {
            return "Available commands:\nrzoom=[offset]";
        }
        std::future::pending().await
    });
    let origin = camera_origin(Router::new().route("/axis-cgi/com/ptz.cgi", route)).await;
    let (before, during) = tokio::join!(
        zoom::step(
            "rtsp://fixture/video?camera=1",
            Some(&origin),
            ZoomDirection::In
        ),
        zoom::step(
            "rtsp://fixture/video?camera=2",
            Some(&origin),
            ZoomDirection::In
        ),
    );
    assert!(matches!(before, Err(zoom::Error::Unreachable)));
    assert!(matches!(during, Err(zoom::Error::Unavailable)));
}
