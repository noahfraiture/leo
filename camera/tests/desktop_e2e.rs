#![cfg(all(unix, target_os = "macos"))]

use std::{
    env, ffi::OsStr, fs, net::TcpListener, os::unix::fs::PermissionsExt, path::Path,
    process::Command, time::Duration,
};

use backend::{
    analysis::{JobKind, JobState, Judgment, RunSnapshot, RunStage, RunStore, StudentOutcome},
    recording::list_segments,
    session::list_sessions,
};
use serde_json::{Value, json};

#[path = "support/zoom_fixture.rs"]
mod zoom_fixture;

#[path = "desktop_e2e/support.rs"]
mod support;

#[path = "desktop_e2e/workflow_mock.rs"]
mod workflow_mock;

#[path = "desktop_e2e/rehearsal.rs"]
mod rehearsal;

#[path = "desktop_e2e/library.rs"]
mod library;

#[path = "desktop_e2e/editing.rs"]
mod editing;

#[path = "desktop_e2e/settings.rs"]
mod settings;

use support::{
    MockOpenAi, ProcessGuard, SHUTDOWN_TIMEOUT, assert_preview_ports_available, fixture,
    process_group_exists, read_application_log, real_openai_root, redacted_requests,
    request_contains_camera_frame, required_environment, start_camera, start_desktop_app,
    wait_for_desktop_result, write_desktop_settings,
};

const COMPLETE_ANALYSIS_SCENARIO: &str = "complete-analysis";
const ANALYSIS_RECOVERY_SCENARIO: &str = "analysis-recovery";
const RECORD_WITHOUT_PREVIEW_SCENARIO: &str = "record-without-preview";
const DEFAULT_FRAME_SETS_PER_PROMPT: usize = 5;

fn direct_openai_endpoint(base_url: Option<&OsStr>) -> Result<(), &'static str> {
    if base_url.is_some() {
        Err("OPENAI_BASE_URL must be unset; desktop paid validation targets OpenAI directly")
    } else {
        Ok(())
    }
}

#[test]
fn real_openai_endpoint_rejects_present_base_url_even_when_empty() {
    assert!(direct_openai_endpoint(None).is_ok());
    assert!(direct_openai_endpoint(Some(OsStr::new(""))).is_err());
    assert!(direct_openai_endpoint(Some(OsStr::new("custom-endpoint"))).is_err());
}

#[test]
#[ignore = "requires a macOS GUI session, MediaMTX, FFmpeg, and FFprobe"]
fn desktop_operator_flow_records_two_cameras_and_analyzes() {
    let real_openai = env::var("LEO_E2E_REAL_OPENAI").as_deref() == Ok("1");
    let mock = (!real_openai).then(MockOpenAi::start);
    let (report, runs) = record_and_analyze(
        COMPLETE_ANALYSIS_SCENARIO,
        DEFAULT_FRAME_SETS_PER_PROMPT,
        mock.as_ref(),
    );
    assert_eq!(runs.len(), 2);
    let reviewed = runs
        .iter()
        .find(|run| report["reviewedRun"] == run.inputs.id.to_string())
        .expect("reviewed run selected from history");
    let fresh = runs
        .iter()
        .find(|run| report["freshRun"] == run.inputs.id.to_string())
        .expect("new run selected for the same recording");
    assert_ne!(reviewed.inputs.id, fresh.inputs.id);
    assert_eq!(reviewed.inputs.exercise, fresh.inputs.exercise);

    let criteria = &reviewed.inputs.exercise.checklist.criteria;
    assert_eq!(criteria.len(), 2);
    let model_finding = reviewed
        .checkpoint
        .assessments
        .iter()
        .find(|finding| finding.criterion_id == criteria[0].id)
        .unwrap();
    assert_eq!(report["modelReason"], model_finding.reason);
    let marks = &reviewed.operator_review.marks;
    assert_eq!(marks.len(), 2, "one saved review per checkpoint");
    let pinned_ms = report["pinnedMs"]
        .as_u64()
        .expect("pinned recording time in milliseconds");
    assert!((1..reviewed.checkpoint.evidence.duration_ms).contains(&pinned_ms));
    for (mark, criterion) in marks.iter().zip(criteria) {
        assert_eq!(mark.criterion_id, criterion.id);
        assert!(reviewed.is_reviewed(criterion.id));
    }
    let first = marks[0]
        .decision
        .as_ref()
        .expect("first checkpoint decision");
    assert_eq!(first.judgment, Judgment::NotMet);
    assert_eq!(first.comment, "Gap");
    assert_eq!(first.timestamp_ms, Some(pinned_ms));
    let second = marks[1]
        .decision
        .as_ref()
        .expect("second checkpoint decision");
    assert_eq!(second.judgment, Judgment::CannotVerify);
    assert_eq!(second.comment, "");
    assert_eq!(second.timestamp_ms, None);
    assert!(
        reviewed.corrections.is_empty(),
        "direct decisions belong in operator review"
    );
    assert_eq!(reviewed.operator_review.assessments.len(), 1);
    let overall = reviewed
        .current_student_assessment()
        .expect("saved overall decision");
    assert_eq!(overall.outcome, StudentOutcome::NeedsPractice);
    assert_eq!(overall.note, "Repeat the second step.");
    assert!(fresh.operator_review.marks.is_empty());
    assert!(fresh.operator_review.assessments.is_empty());

    if let Some(mock) = mock {
        for run in &runs {
            assert_eq!(run.checkpoint.assessments.len(), criteria.len());
            let rechecks: Vec<_> = run
                .checkpoint
                .jobs
                .iter()
                .filter(|job| job.kind == JobKind::Recheck)
                .collect();
            assert_eq!(rechecks.len(), 1, "only the first checkpoint is eligible");
            assert_eq!(rechecks[0].criterion_id, Some(criteria[0].id));
            let assessed = &run.checkpoint.assessments[0];
            assert_eq!(assessed.criterion_id, criteria[0].id);
            assert_eq!(assessed.initial.judgment, Judgment::CannotVerify);
            assert_eq!(assessed.recheck.as_ref().unwrap().judgment, Judgment::Met);
            assert_eq!(assessed.judgment, Judgment::Met);
            assert!(run.checkpoint.assessments[1].recheck.is_none());
        }
        let requests = mock.requests.lock().unwrap();
        for camera in [1, 2] {
            assert!(
                requests
                    .iter()
                    .any(|request| request_contains_camera_frame(request, camera)),
                "no recorded JPEG for camera {camera}: {}",
                redacted_requests(&requests)
            );
        }
        let checklist = serde_json::to_value(&reviewed.inputs.exercise.checklist).unwrap();
        let clarifications =
            serde_json::to_value(&reviewed.inputs.exercise.preparation.questions).unwrap();
        let documents: Vec<_> = requests
            .iter()
            .map(workflow_mock::input_document)
            .filter(|document| document.get("jobKind").is_some())
            .collect();
        assert_eq!(
            documents
                .iter()
                .filter(|doc| doc["jobKind"] == "recheck")
                .count(),
            2
        );
        for document in documents {
            assert_eq!(document["detail"]["checklist"], checklist);
            assert_eq!(document["operatorClarifications"], clarifications);
        }
    }
}

#[test]
#[ignore = "requires a macOS GUI session, MediaMTX, FFmpeg, and FFprobe"]
fn desktop_analysis_resumes_after_transient_provider_failure() {
    let mock = MockOpenAi::pause_at_consolidation();
    let (report, runs) = record_and_analyze(ANALYSIS_RECOVERY_SCENARIO, 1, Some(&mock));
    assert_eq!(runs.len(), 1, "resume must reuse the paused run");
    let run = &runs[0];
    assert_eq!(report["runId"], run.inputs.id.to_string());
    assert_eq!(
        report["completed"],
        run.inputs.windows.len(),
        "the UI preserved every finished scan"
    );

    let requests = mock.requests.lock().unwrap();
    let documents: Vec<_> = requests
        .iter()
        .map(workflow_mock::input_document)
        .filter(|doc| doc.get("jobKind").is_some())
        .collect();
    let consolidations: Vec<_> = documents
        .iter()
        .filter(|doc| doc["jobKind"] == "consolidate")
        .collect();
    assert_eq!(
        consolidations.len(),
        2,
        "one failed consolidation and its retry"
    );
    assert_eq!(
        consolidations[0], consolidations[1],
        "retry must use the original input"
    );
    assert_eq!(
        documents.len(),
        run.checkpoint.jobs.len() + 1,
        "resume repeated a completed request"
    );
    assert_eq!(
        run.checkpoint
            .jobs
            .iter()
            .find(|job| job.kind == JobKind::Consolidate)
            .unwrap()
            .failures
            .len(),
        1
    );
    assert!(run.operator_review.marks.is_empty() && run.operator_review.assessments.is_empty());
}

/// Record two RTSP fixtures, drive the native app, and reload its completed runs after shutdown.
fn record_and_analyze(
    scenario: &str,
    frame_sets_per_prompt: usize,
    mock: Option<&MockOpenAi>,
) -> (Value, Vec<RunSnapshot>) {
    let (api_key, model, base_url) = if let Some(mock) = mock {
        (
            "local-e2e-key".to_owned(),
            "local-e2e-model".to_owned(),
            Some(format!("http://{}/v1", mock.address)),
        )
    } else {
        direct_openai_endpoint(env::var_os("OPENAI_BASE_URL").as_deref())
            .unwrap_or_else(|message| panic!("{message}"));
        assert_eq!(env::var("LEO_E2E_REAL_OPENAI").as_deref(), Ok("1"));
        assert_eq!(env::var("LEO_RUN_PAID_OPENAI_TEST").as_deref(), Ok("1"));
        (
            required_environment("OPENAI_API_KEY"),
            required_environment("ANALYSIS_MODEL"),
            None,
        )
    };

    assert_preview_ports_available();
    let settings_directory = tempfile::tempdir().expect("create desktop E2E settings directory");
    let temporary = mock.map(|_| tempfile::tempdir().expect("create desktop E2E root"));
    let root = temporary
        .as_ref()
        .map(|dir| dir.path().to_owned())
        .unwrap_or_else(real_openai_root);
    if mock.is_none() {
        eprintln!("real OpenAI E2E artifacts: {}", root.display());
    }
    let logs = root.join("process-logs");
    fs::create_dir(&logs).expect("create process log directory");
    let data = root.join("data");
    fs::create_dir(&data).expect("create E2E data root");

    let [angle_1, angle_2] = if mock.is_some() {
        support::analysis_fixtures(&root)
    } else {
        [fixture("salon-1.mp4"), fixture("salon-2.mp4")]
    };
    let (address_1, mut camera_1) = start_camera("camera 1", &angle_1, &logs);
    let (address_2, mut camera_2) = start_camera("camera 2", &angle_2, &logs);
    let settings = write_desktop_settings(
        settings_directory.path(),
        &data,
        [address_1, address_2],
        frame_sets_per_prompt,
        &api_key,
        &model,
        base_url.as_deref(),
    );
    let ready = root.join("driver-ready");
    let result = root.join("driver-result");
    let mut app = start_desktop_app(&settings, &ready, &result, scenario, mock.is_some(), &logs);
    let result = wait_for_desktop_result(&mut app, &ready, &result);
    let report = result
        .strip_prefix("ok\n")
        .unwrap_or_else(|| panic!("{result}\n{}", app.diagnostics()));
    let report = serde_json::from_str(report).expect("read desktop review report");

    for camera in [&mut camera_1, &mut camera_2] {
        assert!(
            camera.stop(SHUTDOWN_TIMEOUT).success(),
            "{}",
            camera.diagnostics()
        );
        camera.assert_process_group_exited(SHUTDOWN_TIMEOUT);
    }
    let sessions = list_sessions(&data.join("sessions"))
        .expect("list E2E sessions")
        .sessions;
    assert_eq!(sessions.len(), 1, "expected one completed recording");
    let stored = &sessions[0];
    assert_eq!(stored.session.sample_every_ms, 1_000);
    let marker = fs::symlink_metadata(stored.directory.join("recording-complete")).unwrap();
    assert!(marker.file_type().is_file() && marker.len() == 0);
    let segments = list_segments(&stored.directory.join("recordings"), &[1, 2]).unwrap();
    for camera in [1, 2] {
        assert!(segments.iter().any(|segment| segment.camera_id == camera));
    }

    let runs = RunStore::new(stored.directory.clone())
        .history(stored.session.id)
        .unwrap()
        .runs;
    for run in &runs {
        assert_eq!(run.checkpoint.stage, RunStage::Ready);
        assert!(
            run.checkpoint
                .jobs
                .iter()
                .all(|job| job.state == JobState::Complete)
        );
    }
    let log = read_application_log(&data.join("logs"));
    assert!(
        !log.contains("A Copy Value created"),
        "Dioxus signal ownership violation:\n{log}"
    );
    assert!(log.contains("recorder runtime stopped") && log.contains("preview stopped"));
    assert!(
        !log.contains("recorder runtime shutdown failed") && !log.contains("preview stop failed")
    );
    (report, runs)
}

#[test]
#[ignore = "requires a macOS GUI session, MediaMTX, FFmpeg, and FFprobe"]
fn desktop_recording_remains_usable_without_preview() {
    let _occupied_preview_port =
        TcpListener::bind(("127.0.0.1", 8889)).expect("occupy preview TCP port 8889");
    let settings_directory = tempfile::tempdir().expect("create desktop E2E settings directory");
    let root = tempfile::tempdir().expect("create desktop E2E root");
    let logs = root.path().join("process-logs");
    fs::create_dir(&logs).expect("create process log directory");
    let data_root = root.path().join("data");
    fs::create_dir(&data_root).expect("create E2E data root");

    let fixture = zoom_fixture::create(root.path());
    let (camera_1_rtsp, http_1, mut camera_1) =
        support::start_camera_with_control("camera 1", &fixture, &logs);
    let (camera_2_rtsp, http_2, mut camera_2) =
        support::start_camera_with_control("camera 2", &fixture, &logs);
    let mock_openai = MockOpenAi::start();
    let mock_base_url = format!("http://{}/v1", mock_openai.address);
    let settings_path = write_desktop_settings(
        settings_directory.path(),
        &data_root,
        [camera_1_rtsp, camera_2_rtsp],
        DEFAULT_FRAME_SETS_PER_PROMPT,
        "local-e2e-key",
        "local-e2e-model",
        Some(&mock_base_url),
    );

    let mut settings: Value = serde_json::from_slice(&fs::read(&settings_path).unwrap()).unwrap();
    for (camera, address) in settings["cameras"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip([http_1, http_2])
    {
        camera["controlUrl"] = json!(format!("http://{address}"));
    }
    fs::write(&settings_path, serde_json::to_vec(&settings).unwrap()).unwrap();

    let driver_ready = root.path().join("driver-ready");
    let driver_result = root.path().join("driver-result");
    let mut app = start_desktop_app(
        &settings_path,
        &driver_ready,
        &driver_result,
        RECORD_WITHOUT_PREVIEW_SCENARIO,
        true,
        &logs,
    );
    let result = wait_for_desktop_result(&mut app, &driver_ready, &driver_result);
    assert_eq!(
        result,
        "ok\nrecording continued across metadata failure and a second session",
        "{}",
        app.diagnostics()
    );

    let camera_1_status = camera_1.stop(SHUTDOWN_TIMEOUT);
    let camera_2_status = camera_2.stop(SHUTDOWN_TIMEOUT);
    assert!(camera_1_status.success(), "camera 1: {camera_1_status}");
    assert!(camera_2_status.success(), "camera 2: {camera_2_status}");
    camera_1.assert_process_group_exited(SHUTDOWN_TIMEOUT);
    camera_2.assert_process_group_exited(SHUTDOWN_TIMEOUT);

    let catalog = list_sessions(&data_root.join("sessions")).expect("list E2E sessions");
    assert_eq!(
        catalog.incomplete.len(),
        1,
        "metadata failure retains its recording folder"
    );
    let interrupted = &catalog.incomplete[0];
    let events =
        fs::read_to_string(interrupted.join("events.jsonl")).expect("read last saved events");
    assert!(events.contains("camera_participation_changed"));
    assert!(!events.contains("session_ended"));
    let retained =
        list_segments(&interrupted.join("recordings"), &[1, 2]).expect("probe retained video");
    assert_eq!(retained.len(), 2);
    for camera_id in [1, 2] {
        let segment = retained
            .iter()
            .find(|s| s.camera_id == camera_id)
            .expect("retained segment for each camera");
        assert!(
            segment.end_utc_ms - segment.start_utc_ms >= 4500,
            "video must span the failure"
        );
        zoom_fixture::assert_framing(&segment.path, segment.camera_id == 2);
    }
    let sessions = catalog.sessions;
    assert_eq!(sessions.len(), 1, "expected one completed E2E session");
    let stored = &sessions[0];
    let marker = fs::symlink_metadata(stored.directory.join("recording-complete"))
        .expect("read E2E completion marker");
    assert!(marker.file_type().is_file());
    assert_eq!(marker.len(), 0);
    let segments = list_segments(&stored.directory.join("recordings"), &[1, 2])
        .expect("discover E2E recording segments");
    assert!(segments.iter().any(|segment| segment.camera_id == 1));
    assert!(segments.iter().any(|segment| segment.camera_id == 2));
    assert!(
        mock_openai
            .requests
            .lock()
            .expect("mock requests mutex")
            .is_empty(),
        "record-only scenario should not call the analysis provider"
    );

    let application_log = read_application_log(&data_root.join("logs"));
    assert!(application_log.contains("preview unavailable"));
    assert!(application_log.contains("preview port 127.0.0.1:8889 is unavailable"));
    assert!(application_log.contains("recorder runtime stopped"));
    assert!(!application_log.contains("recorder runtime shutdown failed"));
    assert!(!application_log.contains("preview stop failed"));
}

#[test]
fn desktop_settings_file_is_strict_private_and_complete() {
    let settings_directory = tempfile::tempdir().expect("create settings directory");
    let data_directory = tempfile::tempdir().expect("create data directory");
    let data_root = data_directory.path().join("data");
    fs::create_dir(&data_root).expect("create data root");
    let camera_addresses = [
        "127.0.0.1:8554".parse().expect("parse camera 1 address"),
        "127.0.0.1:8555".parse().expect("parse camera 2 address"),
    ];
    let mock_base_url = "http://127.0.0.1:3000/v1";

    let path = write_desktop_settings(
        settings_directory.path(),
        &data_root,
        camera_addresses,
        DEFAULT_FRAME_SETS_PER_PROMPT,
        "local-e2e-key",
        "local-e2e-model",
        Some(mock_base_url),
    );

    let bytes = fs::read(&path).expect("read desktop settings");
    assert!(bytes.ends_with(b"\n"), "settings should end with a newline");
    let settings: Value = serde_json::from_slice(&bytes).expect("parse desktop settings");
    let workflow = &settings["workflow"];
    let providers: Vec<backend::model::ProviderConnection> =
        serde_json::from_value(workflow["providers"].clone()).unwrap();
    let models: Vec<backend::model::ModelProfile> =
        serde_json::from_value(workflow["models"].clone()).unwrap();
    let sets: Vec<backend::model::ModelSet> =
        serde_json::from_value(workflow["modelSets"].clone()).unwrap();
    assert_eq!(settings["schemaVersion"], 5);
    assert_eq!(settings["cameras"].as_array().unwrap().len(), 2);
    assert_eq!(settings.as_object().unwrap().len(), 7);
    assert_eq!(providers[0].base_url, mock_base_url);
    assert_eq!(models[0].image_limit, 10);
    assert!(sets[0].resolve(&models, &providers).is_ok());
    assert!(
        settings
            .get("dataRoot")
            .and_then(Value::as_str)
            .is_some_and(|path| Path::new(path).is_absolute() && Path::new(path) == data_root),
        "settings should contain the absolute E2E data root"
    );

    let mode = fs::metadata(path)
        .expect("read settings metadata")
        .permissions()
        .mode()
        & 0o777;
    assert!(mode == 0o600, "settings should have mode 0o600");
}

#[test]
fn process_group_probe_detects_a_live_descendant_after_the_leader_exits() {
    let temporary = tempfile::tempdir().expect("create process group test root");
    let mut command = Command::new("sh");
    command.args(["-c", "sleep 30 & exit 0"]);
    let mut process = ProcessGuard::spawn("process group probe", &mut command, temporary.path());
    let status = process
        .wait_until(Duration::from_secs(2))
        .expect("wait for process group leader")
        .expect("process group leader should exit");

    assert!(status.success());
    assert!(
        process_group_exists(process.process_group).expect("probe process group"),
        "background descendant should keep the process group alive"
    );
}

#[test]
fn camera_frame_request_requires_a_source_followed_by_a_jpeg() {
    let request = json!({
        "input": [
            {"content": [{"type": "input_text", "text": "CANDIDATE RECORDING: cite this image ID for visible evidence\nImage ID: C-example\nCamera 1, session offset 0 ms"}]},
            {"content": [{"type": "input_image", "image_url": "data:image/jpeg;base64,abc"}]},
            {"content": [{"type": "input_text", "text": "Camera 2, session offset 0 ms"}]}
        ]
    });

    assert!(request_contains_camera_frame(&request, 1));
    assert!(!request_contains_camera_frame(&request, 2));
}

#[test]
fn request_diagnostics_redact_every_image_url() {
    let diagnostics = redacted_requests(&[json!({
        "input": [{
            "content": [{
                "type": "input_image",
                "image_url": "sensitive image without the expected prefix"
            }]
        }]
    })]);

    assert!(!diagnostics.contains("sensitive image"));
    assert!(diagnostics.contains("<redacted image>"));
}
