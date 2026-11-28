use backend::recording::RecorderStatus;

use crate::{
    preview::PreviewState,
    test_support::{RenderHarness, assert_button_disabled, ready_preview},
};

fn assert_two_stable_previews(html: &str) {
    assert_eq!(html.matches("<video").count(), 2, "{html}");
    assert_eq!(html.matches("camera-0-video").count(), 1, "{html}");
    assert_eq!(html.matches("camera-1-video").count(), 1, "{html}");
    assert_eq!(html.matches("reader.js").count(), 1, "{html}");
    assert_eq!(html.matches("aria-pressed=true").count(), 1, "{html}");
}

#[test]
fn idle_monitor_offers_recording_and_stable_previews() {
    let harness = RenderHarness::new();
    let session_root = harness.operator().session_root.display().to_string();

    let html = harness.render(ready_preview());

    assert!(html.contains("Session idle"), "{html}");
    assert!(!html.contains("Camera zoom"), "{html}");
    assert_button_disabled(&html, "Start session", false);
    assert!(!html.contains("Monitoring profile"), "{html}");
    assert!(html.contains(&session_root), "{html}");
    assert_two_stable_previews(&html);
}

#[test]
fn unavailable_recorder_disables_start_without_hiding_live_previews() {
    let mut harness = RenderHarness::new();
    assert!(
        crate::operator::handle_recorder_event_channel_closed(harness.operator_mut()).is_none()
    );
    harness.operator_mut().set_transient_message(None);

    let html = harness.render(ready_preview());

    assert_button_disabled(&html, "Start session", true);
    assert!(
        html.contains("Recorder runtime stopped unexpectedly."),
        "{html}"
    );
    assert!(html.contains("Restart Leo"), "{html}");
    assert_two_stable_previews(&html);
}

#[test]
fn active_monitor_keeps_recording_health_and_analysis_controls_separate() {
    let mut harness = RenderHarness::new();
    let directory = harness.activate();
    harness
        .operator_mut()
        .select_camera(42)
        .expect("configured camera should be selected");
    harness.operator_mut().cameras[1].recorder_status = RecorderStatus::Reconnecting;

    let html = harness.render(ready_preview());

    assert!(html.contains("Session active"), "{html}");
    assert!(html.contains(&directory.display().to_string()), "{html}");
    assert_button_disabled(&html, "Stop session", false);
    assert!(
        html.contains(r#"aria-label="Analysis participation: Excluded""#),
        "{html}"
    );
    assert!(
        html.contains(r#"aria-label="Salon 2 recorder status: Reconnecting""#),
        "{html}"
    );
    assert!(html.contains("Include in analysis"), "{html}");
    assert_two_stable_previews(&html);
}

#[test]
fn transitional_sessions_disable_capture_changes_and_keep_camera_health_visible() {
    use crate::operator::SessionRunState;

    for (state, headline, action) in [
        (
            SessionRunState::Starting {
                directory: "staging".into(),
            },
            "Starting session",
            "Start session",
        ),
        (
            SessionRunState::Stopping {
                directory: "session".into(),
            },
            "Finalizing session",
            "Stop session",
        ),
    ] {
        let mut harness = RenderHarness::new();
        harness.operator_mut().session = state;
        harness.operator_mut().cameras[0].recorder_status = RecorderStatus::Recording;
        let html = harness.render(ready_preview());
        assert!(html.contains(headline), "{html}");
        assert_button_disabled(&html, action, true);
        assert!(
            html.contains("Salon 1 recorder status: Recording"),
            "{html}"
        );
        assert!(!html.contains("Exclude from analysis"), "{html}");
    }
}

#[test]
fn zoom_failures_keep_stop_available_and_only_unsupported_zoom_disables_retry() {
    use crate::operator::{SessionRunState, ZoomState};
    use backend::zoom::Error;

    for (error, disabled, feedback) in [
        (
            Error::Unsupported,
            true,
            "Zoom is unavailable on this camera.",
        ),
        (Error::Unavailable, false, "Zoom was not confirmed."),
    ] {
        let mut harness = RenderHarness::new();
        harness.activate();
        let state = harness.operator_mut();
        let camera_id = state.selected_camera_id.unwrap();
        let SessionRunState::Active { zoom, .. } = &mut state.session else {
            unreachable!()
        };
        zoom.insert(camera_id, ZoomState::Failed(error));

        let html = harness.render(ready_preview());
        assert!(html.contains(feedback), "{html}");
        assert_button_disabled(&html, "+ Zoom in", disabled);
        assert_button_disabled(&html, "− Zoom out", disabled);
        assert_button_disabled(&html, "Stop session", false);
    }
}

#[test]
fn faulted_session_shows_one_recovery_alert() {
    let mut harness = RenderHarness::new();
    let directory = harness.activate();
    harness
        .operator_mut()
        .begin_stop()
        .expect("active session should begin stopping");
    harness.operator_mut().finish_fault(
        directory.clone(),
        "Recorder Stop failed during cleanup".into(),
    );

    let html = harness.render(ready_preview());

    assert_eq!(html.matches(r#"role="alert""#).count(), 1, "{html}");
    assert_eq!(
        html.matches("Recorder Stop failed during cleanup").count(),
        1,
        "{html}"
    );
    assert!(html.contains("Recorder cleanup was attempted"), "{html}");
    assert!(html.contains("restart Leo"), "{html}");
    assert!(html.contains(&directory.display().to_string()), "{html}");
    assert_two_stable_previews(&html);
}

#[test]
fn preview_failure_keeps_recording_health_and_camera_selection_available() {
    let html = RenderHarness::new().render(PreviewState::Unavailable {
        message: "preview bridge did not start".into(),
    });

    assert_button_disabled(&html, "Start session", false);
    assert!(html.contains("Live preview is unavailable"), "{html}");
    assert!(html.contains("preview bridge did not start"), "{html}");
    assert!(html.contains(r#"aria-label="Select Salon 2""#), "{html}");
    assert!(html.contains("Salon 2 recorder status: Idle"), "{html}");
    assert_eq!(html.matches("<video").count(), 0, "{html}");
    assert_eq!(html.matches("reader.js").count(), 0, "{html}");
}
