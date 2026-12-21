use crate::{
    analysis::test_snapshot,
    test_support::{RenderHarness, START_UTC_MS, assert_button_disabled, ready_preview},
};
use backend::{
    analysis::{
        AnalysisWarning, ArchivedRun, HumanCorrection, JobState, Judgment, RunHistory, RunSnapshot,
        RunStage,
    },
    session::mark_recording_complete,
};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

#[test]
fn run_settings_summary_shows_frozen_limits_instead_of_current_model_settings() {
    let session_id = Uuid::new_v4();
    let mut run = test_snapshot(session_id, Uuid::new_v4(), RunStage::Paused);
    run.inputs.model.profile.model = "saved-reader-model".into();
    run.inputs.model.provider.base_url = "https://private.saved.example/v1".into();
    let mut harness = prepared(session_id, Some(run));
    harness.workflow.preset = backend::runtime::ModelPreset::FastPreview;
    let html = render_recording(harness);
    let summary = html
        .split("Settings saved with this run")
        .nth(1)
        .unwrap()
        .split("</details>")
        .next()
        .unwrap();
    assert!(summary.contains("saved-reader-model"));
    assert!(summary.contains("6000"));
    assert!(summary.contains("Window span: 7000 ms"));
    assert!(summary.contains("Memory budget: 32768 MiB"));
    assert!(!summary.contains("Fast preview"));
    assert!(!summary.contains("private.saved.example"));
}

fn write_completed_session(
    root: &Path,
    name: &str,
    session_id: Uuid,
    start_utc_ms: i64,
) -> PathBuf {
    let directory = root.join(name);
    fs::create_dir_all(directory.join("recordings"))
        .expect("render session directories should be created");
    let events = [
        json!({
            "schema_version": 3,
            "sequence": 0,
            "session_id": session_id,
            "utc_ms": start_utc_ms,
            "session_offset_ms": 0,
            "action": {
                "type": "session_started", "sample_every_ms": 1000,
                "cameras": [{
                    "camera_id": 17,
                    "name": "Salon 1",
                    "enabled": true
                }]
            }
        }),
        json!({
            "schema_version": 3,
            "sequence": 1,
            "session_id": session_id,
            "utc_ms": start_utc_ms + 4_000,
            "session_offset_ms": 4_000,
            "action": { "type": "session_ended" }
        }),
    ]
    .into_iter()
    .map(|event| serde_json::to_string(&event).expect("event should serialize"))
    .collect::<Vec<_>>()
    .join("\n")
        + "\n";
    fs::write(directory.join("events.jsonl"), events)
        .expect("render session events should be written");
    mark_recording_complete(&directory).expect("render session should be marked complete");
    directory
}

fn prepared(session_id: Uuid, snapshot: Option<RunSnapshot>) -> RenderHarness {
    let mut harness = RenderHarness::new();
    let directory = write_completed_session(
        &harness.operator().session_root,
        "selected",
        session_id,
        START_UTC_MS,
    );
    harness.operator_mut().refresh_sessions().unwrap();
    let session = harness.analysis.sessions.entry(session_id).or_default();
    session.directory = directory;
    session.loaded = true;
    if let Some(snapshot) = snapshot {
        session.selected_run_id = Some(snapshot.inputs.id);
        harness.analysis.apply_snapshot(snapshot);
    }
    harness
}

#[test]
fn a_damaged_frozen_picture_leaves_the_other_picture_visible() {
    use backend::{
        analysis::RunStore,
        exercise::{ExerciseStore, ReferenceAsset},
    };

    let temporary = tempfile::tempdir().unwrap();
    let exercises = ExerciseStore::new(temporary.path().join("exercises"));
    let draft = exercises.create_draft("Object photos").unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../camera/fixtures/reference.png");
    let good = exercises.import_reference(draft.id, &source).unwrap();
    let mut damaged = good.clone();
    damaged.id = Uuid::new_v4();
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let mut run = test_snapshot(session_id, run_id, RunStage::Ready);
    run.inputs.exercise.references = vec![
        ReferenceAsset {
            image: damaged.clone(),
            caption: "Broken label".into(),
        },
        ReferenceAsset {
            image: good.clone(),
            caption: "Yellow sample box".into(),
        },
    ];
    let mut harness = prepared(session_id, Some(run));
    let session = harness.analysis.sessions.get_mut(&session_id).unwrap();
    let references = session
        .directory
        .join("analyses")
        .join(run_id.to_string())
        .join("references");
    fs::create_dir_all(&references).unwrap();
    fs::write(references.join(format!("{}.png", damaged.id)), b"damaged").unwrap();
    fs::copy(source, references.join(format!("{}.png", good.id))).unwrap();
    session.runs.get_mut(&run_id).unwrap().references.images =
        crate::analysis::load_reference_previews(
            &RunStore::new(&session.directory),
            run_id,
            vec![damaged, good],
        );

    let html = render_recording(harness);
    assert!(html.contains("Could not open Broken label."));
    assert!(html.contains("alt=\"Yellow sample box\""));
    assert!(html.contains("src=\"data:image/png;base64,"));
}

#[test]
fn recording_inbox_does_not_require_a_published_exercise() {
    let harness = RenderHarness::new();
    let html = harness.render_at(ready_preview(), "/recordings");
    assert!(html.contains("No completed sessions found."));
    assert_button_disabled(&html, "Refresh sessions", false);
    assert!(!html.contains("analysis-start"));
}

#[test]
fn catalogue_refresh_keeps_the_page_available_without_duplicate_requests() {
    let mut harness = RenderHarness::new();
    harness.operator_mut().begin_session_refresh().unwrap();

    let html = harness.render_at(ready_preview(), "/recordings");

    assert_button_disabled(&html, "Refresh sessions", true);
    assert!(html.contains("Refreshing sessions..."));
}

#[test]
fn inbox_orders_clickable_recordings_newest_first() {
    let mut harness = RenderHarness::new();
    let root = harness.operator().session_root.clone();
    let older_id = Uuid::from_u128(101);
    let newer_id = Uuid::from_u128(102);
    write_completed_session(&root, "older", older_id, START_UTC_MS);
    write_completed_session(&root, "newer", newer_id, START_UTC_MS + 10_000);
    harness.operator_mut().refresh_sessions().unwrap();
    let html = harness.render_at(ready_preview(), "/recordings");
    assert!(
        html.find(&format!("Session {newer_id}")).unwrap()
            < html.find(&format!("Session {older_id}")).unwrap()
    );
    for id in [newer_id, older_id] {
        assert!(html.contains(&format!(r#"href="/recordings/{id}""#)));
    }
}

fn render_recording(harness: RenderHarness) -> String {
    let id = harness.operator().catalogue.sessions[0].session.id;
    harness.render_at(ready_preview(), &format!("/recordings/{id}"))
}

fn prepared_with_exercise() -> RenderHarness {
    let session_id = Uuid::new_v4();
    let revision = test_snapshot(session_id, Uuid::new_v4(), RunStage::Ready)
        .inputs
        .exercise;
    let draft = backend::exercise::ExerciseDraft {
        schema_version: revision.schema_version,
        id: revision.exercise_id,
        name: revision.name.clone(),
        edit_version: revision.edit_version,
        checklist: revision.checklist.clone(),
        demonstration: None,
        references: revision.references.clone(),
        preparation: revision.preparation.clone(),
    };
    let mut harness = prepared(session_id, None);
    harness.exercises.selected_id = Some(draft.id);
    harness.exercises.configurations.insert(
        draft.id,
        crate::exercises::ExerciseEditorState::new(draft, Some(revision)),
    );
    harness
}

#[test]
fn fast_preview_can_launch_from_a_published_exercise_without_a_model_picker() {
    let mut harness = prepared_with_exercise();
    harness.workflow.preset = backend::runtime::ModelPreset::FastPreview;
    let html = render_recording(harness);
    assert_button_disabled(&html, "Start analysis", false);
    assert!(html.contains("Fast preview"));
    assert!(!html.contains("analysis-model"));
}

#[test]
fn history_failure_is_reported_without_becoming_a_candidate_judgment() {
    let session_id = Uuid::new_v4();
    let mut harness = prepared(session_id, None);
    harness
        .analysis
        .sessions
        .get_mut(&session_id)
        .unwrap()
        .error = Some("Analysis data could not be read.".into());
    let html = render_recording(harness);
    assert!(html.contains("Analysis data could not be read."));

    assert!(!html.contains("Model: Not met"));
}

#[test]
fn a_failed_review_save_offers_history_refresh() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let run = test_snapshot(session_id, run_id, RunStage::Ready);
    let mut harness = prepared(session_id, Some(run));
    let session = harness.analysis.sessions.get_mut(&session_id).unwrap();
    session.finish_review(run_id, None, Err("Another reviewer saved first.".into()));

    let html = render_recording(harness);
    assert!(html.contains("Another reviewer saved first."));
    assert_button_disabled(&html, "Refresh history", false);
}

#[test]
fn unreadable_history_never_offers_cached_results_as_available() {
    for whole_read_failed in [false, true] {
        let session_id = Uuid::new_v4();
        let run_id = Uuid::new_v4();
        let mut run = test_snapshot(session_id, run_id, RunStage::Ready);
        run.inputs.exercise.name = "Cached result must stay hidden".into();
        let mut harness = prepared(session_id, Some(run));
        let directory = harness.analysis.sessions[&session_id].directory.clone();
        let read = harness
            .analysis
            .begin_history_load(session_id, directory, true)
            .unwrap();
        let error = "The saved run cannot be read.";
        let history = if whole_read_failed {
            Err(error.into())
        } else {
            Ok(RunHistory {
                runs: Vec::new(),
                archived: vec![ArchivedRun {
                    id: run_id,
                    name: "Unavailable run".into(),
                    message: error.into(),
                    ..Default::default()
                }],
            })
        };
        harness
            .analysis
            .finish_history_load(session_id, read, history);

        let html = render_recording(harness);

        assert!(html.contains(error));

        assert!(!html.contains("Cached result must stay hidden"));
        assert!(!html.contains("Ready for review"));
    }
}

#[test]
fn a_surviving_copy_cannot_display_the_old_folder_history_while_reloading() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let mut snapshot = test_snapshot(session_id, run_id, RunStage::Ready);
    snapshot.inputs.exercise.name = "Old folder result must remain hidden".into();
    let mut harness = prepared(session_id, Some(snapshot));
    harness
        .analysis
        .sessions
        .get_mut(&session_id)
        .unwrap()
        .directory = "/removed-original".into();

    let html = render_recording(harness);

    assert!(html.contains("Loading saved runs..."));
    assert!(!html.contains("Old folder result must remain hidden"));
    assert!(!html.contains("analysis-start"));
}

#[test]
fn history_refresh_keeps_results_visible_but_waits_before_model_actions() {
    for stage in [RunStage::Ready, RunStage::Paused] {
        let mut harness = prepared_with_exercise();
        let session_id = harness.operator().catalogue.sessions[0].session.id;
        let run_id = Uuid::new_v4();
        harness
            .analysis
            .apply_snapshot(test_snapshot(session_id, run_id, stage));
        let session = harness.analysis.sessions.get_mut(&session_id).unwrap();
        session.selected_run_id = Some(run_id);
        let directory = session.directory.clone();
        harness
            .analysis
            .begin_history_load(session_id, directory, true)
            .unwrap();

        let html = render_recording(harness);

        assert!(html.contains("Loading saved runs..."));
        assert!(html.contains("Saved run review"));
        let action = if stage == RunStage::Ready {
            "Save review"
        } else {
            "Resume analysis"
        };
        assert_button_disabled(&html, action, true);
    }
}

#[test]
fn paused_processing_retains_findings_and_offers_resume() {
    let session_id = Uuid::new_v4();
    let mut run = test_snapshot(session_id, Uuid::new_v4(), RunStage::Paused);
    run.checkpoint.error = Some("Model request failed".into());
    let mut failed = run.checkpoint.jobs[0].clone();
    failed.id = "failed-job".into();
    failed.state = JobState::Failed {
        message: "Temporary provider failure".into(),
    };
    run.checkpoint.jobs.push(failed);
    let html = render_recording(prepared(session_id, Some(run)));
    assert!(html.contains("Model request failed"));
    assert!(html.contains("Temporary provider failure"));
    assert!(html.contains("1 of 2 requests complete"));
    assert!(!html.contains("analysis-save-review"));
    assert_button_disabled(&html, "Resume analysis", false);
}

#[test]
fn a_run_using_a_retired_prompt_shows_its_progress_and_requires_a_new_analysis() {
    let session = Uuid::new_v4();
    let mut run = test_snapshot(session, Uuid::new_v4(), RunStage::Paused);
    run.inputs.prompt_version = "leo-whole-checklist-v1".into();
    let html = render_recording(prepared(session, Some(run)));
    assert!(html.contains("Processing paused"));
    assert!(html.contains("earlier analysis prompt"));
    assert!(!html.contains("analysis-resume"));
}

#[test]
fn ready_run_keeps_uncertainty_and_recording_gaps_visible() {
    let session_id = Uuid::new_v4();
    let mut run = test_snapshot(session_id, Uuid::new_v4(), RunStage::Ready);
    run.checkpoint.assessments[0].recheck_note = Some(
        "invalid analysis run: The first pass did not locate a recording interval to check.".into(),
    );
    run.checkpoint
        .evidence
        .warnings
        .push(AnalysisWarning::RecordingGap {
            camera_id: 17,
            start_offset_ms: 10230,
            end_offset_ms: 10575,
        });
    let html = render_recording(prepared(session_id, Some(run)));
    assert!(html.contains("Ready for review"));
    assert!(html.contains("Cannot verify"));
    assert!(html.contains("The closing action is obscured."));
    assert!(html.contains("Automatic closer look skipped. The first pass did not locate a recording interval to check."));
    assert!(html.contains("Camera 17 has a recording gap from 0:10.230 to 0:10.575."));
    assert!(!html.contains("analysis-recheck"));
    assert!(html.contains("Your judgment"));
    assert!(!html.contains("analysis-resume"));
}

#[test]
fn existing_review_shows_genuine_policy_issues_and_keeps_the_instructors_saved_decision() {
    for (raw, shows_issue) in [
        (" nOnE. ", false),
        ("FALSE!", false),
        ("No?", false),
        ("No retry policy is defined.", true),
    ] {
        let session_id = Uuid::new_v4();
        let mut run = test_snapshot(session_id, Uuid::new_v4(), RunStage::Ready);
        let assessment = &mut run.checkpoint.assessments[0];
        assessment.configuration_issue = Some(raw.into());
        assessment.initial.configuration_issue = Some(raw.into());
        let id = assessment.criterion_id;
        // Historical instructor marks are bound to the hash of these exact stored strings.
        run.operator_review
            .marks
            .push(backend::analysis::ReviewMark {
                criterion_id: id,
                basis: run.criterion_basis(id).unwrap(),
                created_utc_ms: 1,
                decision: Some(backend::analysis::CheckpointDecision {
                    judgment: Judgment::Met,
                    comment: "Instructor verified the footage".into(),
                    timestamp_ms: None,
                }),
            });
        let loaded: RunSnapshot =
            serde_json::from_slice(&serde_json::to_vec(&run).unwrap()).unwrap();
        assert!(loaded.is_reviewed(id));
        let html = render_recording(prepared(session_id, Some(loaded)));
        assert!(html.contains("Instructor verified the footage"));
        assert_eq!(html.contains("Exercise needs clarification"), shows_issue);
        if shows_issue {
            assert!(html.contains(raw));
        }
    }
}

#[test]
fn recording_blocks_resuming_a_paused_analysis() {
    let session = Uuid::new_v4();
    let mut harness = prepared(
        session,
        Some(test_snapshot(session, Uuid::new_v4(), RunStage::Paused)),
    );
    harness.activate();
    assert_button_disabled(&render_recording(harness), "Resume analysis", true);
}

#[test]
fn older_human_correction_reopens_with_its_original_source_and_evidence() {
    let session_id = Uuid::new_v4();
    let mut run = test_snapshot(session_id, Uuid::new_v4(), RunStage::Ready);
    run.corrections.push(HumanCorrection {
        id: Uuid::new_v4(),
        criterion_id: run.inputs.exercise.checklist.criteria[0].id,
        judgment: Judgment::Met,
        reason: "The operator confirmed the step in this footage.".into(),
        evidence_ids: vec!["candidate-1".into()],
        uses_outside_information: true,
        created_utc_ms: START_UTC_MS as u64,
        supersedes: None,
    });
    let html = render_recording(prepared(session_id, Some(run)));
    assert!(html.contains("The operator confirmed the step in this footage."));
    assert!(html.contains("Pinned at 0:01.000"));
    assert!(html.contains("Instructor decision history"));
    assert!(html.contains("information outside the recording"));
    assert!(html.contains("The closing action is obscured."));
}
