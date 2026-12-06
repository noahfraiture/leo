use std::path::Path;

use dioxus::{dioxus_core::NoOpMutations, prelude::*};

use super::{
    bootstrap::{Bootstrap, InitialSettings},
    shell::App,
};
use crate::{
    Route,
    preview::PreviewState,
    settings::{
        CameraSettings, LogLevel, ResolvedSettings, Settings as ApplicationSettings, SettingsStore,
    },
    test_support::{RenderHarness, opening_tag_before, ready_preview},
};

fn render_app(bootstrap: Bootstrap, settings: InitialSettings) -> String {
    let mut dom = VirtualDom::new(App)
        .with_root_context(bootstrap)
        .with_root_context(settings);
    dom.rebuild(&mut NoOpMutations);
    dioxus_ssr::render(&dom)
}

fn render_setup(route: Route) -> String {
    let temporary = tempfile::tempdir().expect("temporary settings root should be created");
    render_app(
        Bootstrap::SetupRequired,
        InitialSettings {
            store: SettingsStore::new(
                temporary.path().join("settings.json"),
                temporary.path().join("data"),
            ),
            draft: ApplicationSettings::default(),
            initial_route: route,
        },
    )
}

fn settings_snapshot(root: &Path) -> (SettingsStore, ResolvedSettings) {
    let store = SettingsStore::new(root.join("settings.json"), root.join("default-data"));
    let settings = ApplicationSettings {
        next_camera_id: 2,
        cameras: vec![CameraSettings {
            id: 1,
            name: "Camera 1".into(),
            rtsp_url: "rtsp://loaded-camera.example/stream".into(),
            control_url: None,
            initially_included_in_analysis: true,
        }],
        data_root: Some(root.join("loaded-data")),
        workflow: crate::settings::WorkflowSettings {
            preset: backend::runtime::ModelPreset::FastPreview,
        },
        log_level: LogLevel::Info,
        ..ApplicationSettings::default()
    };
    let resolved = store
        .resolve(settings)
        .expect("render settings should resolve");
    (store, resolved)
}

#[test]
fn setup_routes_render_without_operational_contexts() {
    let settings = render_setup(Route::Settings {});
    assert!(settings.contains("Application settings"), "{settings}");
    assert!(!settings.contains("Start session"), "{settings}");

    let monitor = render_setup(Route::Monitor {});
    assert!(monitor.contains("Monitor is unavailable"), "{monitor}");
    assert!(monitor.contains("Settings"), "{monitor}");
}

#[test]
fn zero_camera_runtime_keeps_analysis_available_without_recording() {
    let monitor = RenderHarness::with_cameras(Vec::new()).render(PreviewState::NoCameras);
    assert!(monitor.contains("No cameras are configured"), "{monitor}");
    assert!(!monitor.contains("Start session"), "{monitor}");

    let recordings =
        RenderHarness::with_cameras(Vec::new()).render_at(PreviewState::NoCameras, "/recordings");
    assert!(
        recordings.contains("No completed sessions found."),
        "{recordings}"
    );
}

#[test]
fn primary_navigation_links_every_route_and_marks_the_current_one() {
    for (route, current) in [
        ("/", "Monitor"),
        ("/recordings", "Recordings"),
        (
            "/recordings/00000000-0000-0000-0000-000000000001",
            "Recordings",
        ),
        ("/exercises", "Exercises"),
        ("/settings", "Settings"),
    ] {
        let html = RenderHarness::new().render_at(ready_preview(), route);
        let nav = html
            .split_once("<nav")
            .unwrap()
            .1
            .split_once("</nav>")
            .unwrap()
            .0;
        assert!(nav.contains(r#"aria-label="Primary navigation""#));
        assert_eq!(nav.matches("aria-current=").count(), 1, "{nav}");
        for (page, path) in [
            ("Monitor", "/"),
            ("Recordings", "/recordings"),
            ("Exercises", "/exercises"),
            ("Settings", "/settings"),
        ] {
            let link = opening_tag_before(nav, "a", page);
            assert!(link.contains(&format!(r#"href="{path}""#)), "{nav}");
            assert_eq!(link.contains("aria-current="), page == current, "{nav}");
        }
    }
}

#[test]
fn runtime_failure_keeps_guidance_and_saved_settings_available() {
    let temporary = tempfile::tempdir().expect("temporary settings root should be created");
    let (store, resolved) = settings_snapshot(temporary.path());

    for (route, message) in [
        (Route::Monitor {}, "Monitor is unavailable"),
        (Route::Recordings {}, "Recordings are unavailable"),
        (Route::Exercises {}, "Exercises are unavailable"),
    ] {
        let html = render_app(
            Bootstrap::Failed {
                message: "Recorder preflight failed.".into(),
            },
            InitialSettings {
                store: store.clone(),
                draft: resolved.settings.clone(),
                initial_route: route,
            },
        );
        assert!(html.contains(message), "{html}");
        assert!(html.contains("Recorder preflight failed."), "{html}");
        assert!(!html.contains("loaded-secret-key"), "{html}");
        assert!(!html.contains("rtsp://"), "{html}");
    }

    let settings = render_app(
        Bootstrap::Failed {
            message: "Recorder preflight failed.".into(),
        },
        InitialSettings {
            store,
            draft: resolved.settings,
            initial_route: Route::Settings {},
        },
    );
    assert!(
        settings.contains("settings-preset-fast-preview"),
        "{settings}"
    );
    assert!(
        settings.contains("Recorder preflight failed."),
        "{settings}"
    );
}

#[test]
fn operator_failure_alert_precedes_route_content() {
    for (path, content) in [
        ("/", "Camera monitor"),
        ("/recordings", "completed-sessions-title"),
    ] {
        let mut harness = RenderHarness::new();
        harness.operator_mut().message = Some("The requested action failed".into());

        let html = harness.render_at(ready_preview(), path);

        assert_eq!(html.matches(r#"role="alert""#).count(), 1, "{html}");
        assert_eq!(html.matches("The requested action failed").count(), 1);
        assert!(
            html.find("The requested action failed").unwrap() < html.find(content).unwrap(),
            "{html}"
        );
    }
}
