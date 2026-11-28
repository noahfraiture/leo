//! Native Settings edits stay attached to their camera and survive delayed host rendering.

use super::*;

#[test]
#[ignore = "requires a macOS GUI session and disposable local fixture settings"]
fn desktop_settings_typing_survives_delayed_render_and_camera_selection() {
    let (original, saved) = run_scenarios(&["settings-text"]);
    assert_eq!(saved["cameras"][0]["name"], "abc");
    assert_eq!(saved["cameras"][1]["name"], "Second camera retained");
    for index in 0..2 {
        assert_eq!(
            saved["cameras"][index]["rtspUrl"],
            original["cameras"][index]["rtspUrl"]
        );
    }

    assert_eq!(saved["recorderTimeoutSecs"], 123);
}

#[test]
#[ignore = "requires a macOS GUI session and disposable local fixture settings"]
fn desktop_camera_events_keep_the_other_camera_intact() {
    let (original, saved) = run_scenarios(&["camera-events"]);
    assert_eq!(saved["cameras"].as_array().unwrap().len(), 1);
    assert_eq!(saved["cameras"][0]["id"], 2);
    assert_eq!(saved["cameras"][0]["name"], "Surviving camera");
    assert_eq!(
        saved["cameras"][0]["rtspUrl"],
        original["cameras"][1]["rtspUrl"]
    );
    assert_eq!(saved["workflow"], original["workflow"]);
    assert_eq!(saved["nextCameraId"], original["nextCameraId"]);
}

#[test]
#[ignore = "requires a macOS GUI session and disposable local fixture settings"]
fn desktop_analysis_preset_applies_on_save_and_survives_restart() {
    let (original, saved) = run_scenarios(&["save-preset", "reload-preset"]);
    assert_eq!(original["workflow"]["preset"], "standard");
    assert_eq!(
        saved["workflow"],
        serde_json::json!({"preset":"fastPreview"})
    );
}

fn run_scenarios(scenarios: &[&str]) -> (Value, Value) {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    fs::create_dir(&data).unwrap();
    let mock = MockOpenAi::start();
    let settings = write_desktop_settings(
        root.path(),
        &data,
        [
            "127.0.0.1:1".parse().unwrap(),
            "127.0.0.1:2".parse().unwrap(),
        ],
        5,
        "local-settings",
        "local-settings",
        Some(&format!("http://{}/v1", mock.address)),
    );
    let mut original: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    if scenarios.contains(&"save-preset") {
        // Both launches exercise only the preference; no preview ports are needed.
        original["cameras"] = serde_json::json!([]);
        fs::write(&settings, serde_json::to_vec_pretty(&original).unwrap()).unwrap();
    }
    for scenario in scenarios {
        let logs = root.path().join(scenario);
        fs::create_dir(&logs).unwrap();
        let ready = logs.join("driver-ready");
        let result = logs.join("driver-result");
        let mut app = start_desktop_app(&settings, &ready, &result, scenario, true, &logs);
        let message = wait_for_desktop_result(&mut app, &ready, &result);
        assert!(message.starts_with("ok\n"), "{message}");
    }
    let saved: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    assert!(mock.requests.lock().unwrap().is_empty());
    (original, saved)
}
