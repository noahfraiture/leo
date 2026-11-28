use super::{RecordingSummary, recording_summary};
use crate::analysis::{AnalysisPageState, test_snapshot};
use backend::analysis::{InboxRun, ReviewMark, RunStage};
use uuid::Uuid;

#[test]
fn recording_summary_distinguishes_unloaded_history_paused_work_and_ready_results() {
    let id = Uuid::new_v4();
    let directory = std::path::Path::new("/recordings/original");
    let mut page = AnalysisPageState::default();
    assert_eq!(
        recording_summary(&page, id, directory, None).status,
        "Checking…"
    );
    let saved = RecordingSummary::from(InboxRun {
        exercise_name: "Earlier exercise".into(),
        stage: RunStage::Ready,
        reviewed: true,
    });
    assert_eq!(
        recording_summary(&page, id, directory, Some(saved.clone())),
        saved
    );
    let run_id = Uuid::new_v4();
    page.apply_snapshot(test_snapshot(id, run_id, RunStage::Paused));
    page.sessions.get_mut(&id).unwrap().directory = directory.into();
    assert_eq!(
        recording_summary(&page, id, directory, Some(saved.clone())),
        RecordingSummary {
            exercise_name: Some("Case exercise".into()),
            status: "Processing paused"
        }
    );
    let mut run = test_snapshot(id, run_id, RunStage::Ready);
    page.apply_snapshot(run.clone());
    assert_eq!(
        recording_summary(&page, id, directory, None).status,
        "Ready for review"
    );
    let criterion = run.inputs.exercise.checklist.criteria[0].id;
    run.operator_review.marks.push(ReviewMark {
        criterion_id: criterion,
        decision: run.checkpoint_decision(criterion),
        basis: run.criterion_basis(criterion).unwrap(),
        created_utc_ms: 2,
    });
    page.apply_snapshot(run);
    assert_eq!(
        recording_summary(&page, id, directory, None).status,
        "Reviewed"
    );
    assert_eq!(
        recording_summary(
            &page,
            id,
            std::path::Path::new("/moved/recording"),
            Some(saved.clone())
        ),
        saved,
    );
    page.sessions.get_mut(&id).unwrap().error = Some("Could not load".into());
    assert_eq!(
        recording_summary(&page, id, directory, None).status,
        "Needs attention"
    );
}

#[test]
fn repair_list_distinguishes_current_capture_from_retained_or_failed_recordings() {
    use crate::{
        operator::SessionRunState,
        test_support::{RenderHarness, ready_preview},
    };

    for (phase, needs_repair) in [
        ("starting", false),
        ("active", false),
        ("stopping", false),
        ("idle", true),
        ("faulted", true),
        ("metadata-error", true),
    ] {
        let mut harness = RenderHarness::new();
        let directory = harness.activate();
        let retained = directory.parent().unwrap().join("older-retained-recording");
        std::fs::create_dir_all(retained.join("recordings")).unwrap();
        harness.operator_mut().refresh_sessions().unwrap();
        // Change lifecycle after discovery too, so a later fault immediately reveals its repair row.
        match phase {
            "starting" => {
                harness.operator_mut().session = SessionRunState::Starting {
                    directory: directory.clone(),
                }
            }
            "stopping" => {
                harness.operator_mut().begin_stop().unwrap();
            }
            "idle" => harness.operator_mut().session = SessionRunState::Idle,
            "faulted" => {
                harness
                    .operator_mut()
                    .begin_fault("Recorder failed".into(), true)
                    .unwrap();
            }
            "metadata-error" => {
                harness.operator_mut().metadata_error = Some("Metadata failed".into())
            }
            _ => {}
        }

        harness.analysis.tab = crate::analysis::AnalysisTab::Recordings;
        let html = harness.render_at(ready_preview(), "/analyze");
        assert!(html.contains("older-retained-recording"), "{phase}");
        assert_eq!(
            html.contains(&directory.display().to_string()),
            needs_repair,
            "{phase}"
        );
    }
}
