use super::state::{ActiveRun, RunEntry};
use super::{AnalysisPageState, test_snapshot};
use backend::analysis::{
    ArchivedRun, HumanCorrection, Judgment, RunHistory, RunStage, StudentAssessment, StudentOutcome,
};
use uuid::Uuid;

fn begin_refresh(page: &mut AnalysisPageState, session_id: Uuid) -> Uuid {
    let directory = page
        .sessions
        .get(&session_id)
        .map(|s| s.directory.clone())
        .unwrap_or_default();
    page.begin_history_load(session_id, directory, true)
        .unwrap()
}

fn refresh(page: &mut AnalysisPageState, session_id: Uuid, history: RunHistory) {
    let id = begin_refresh(page, session_id);
    page.finish_history_load(session_id, id, Ok(history));
}

fn history_with(run: backend::analysis::RunSnapshot) -> RunHistory {
    RunHistory {
        runs: vec![run],
        ..Default::default()
    }
}

fn reviewed_snapshot(session_id: Uuid, run_id: Uuid) -> backend::analysis::RunSnapshot {
    let mut snapshot = test_snapshot(session_id, run_id, RunStage::Ready);
    let id = snapshot.inputs.exercise.checklist.criteria[0].id;
    snapshot
        .operator_review
        .marks
        .push(backend::analysis::ReviewMark {
            criterion_id: id,
            basis: snapshot.criterion_basis(id).unwrap(),
            decision: snapshot.checkpoint_decision(id),
            created_utc_ms: 1,
        });
    snapshot
}

#[test]
fn a_stale_timestamp_cannot_change_or_submit_a_preserved_draft() {
    let session = Uuid::new_v4();
    let run = Uuid::new_v4();
    let mut snapshot = test_snapshot(session, run, RunStage::Ready);
    let id = snapshot.inputs.exercise.checklist.criteria[0].id;
    let basis = snapshot.criterion_basis(id).unwrap();
    let mut page = AnalysisPageState::default();
    refresh(&mut page, session, history_with(snapshot.clone()));
    page.edit_checkpoint(session, run, id, &basis, |d| d.comment = "My note".into());
    snapshot.checkpoint.assessments[0].reason = "Revised result".into();
    refresh(&mut page, session, history_with(snapshot));

    page.edit_checkpoint(session, run, id, &basis, |d| d.timestamp_ms = Some(800));
    assert!(page.begin_review(session, run, Some(id), &basis).is_none());
    let decision = &page.sessions[&session].runs[&run].drafts[&id].decision;
    assert_eq!(decision.timestamp_ms, None);
    assert_eq!(decision.comment, "My note");
}

#[test]
fn only_one_save_can_claim_the_selected_review() {
    let session = Uuid::new_v4();
    let run = Uuid::new_v4();
    let snapshot = test_snapshot(session, run, RunStage::Ready);
    let id = snapshot.inputs.exercise.checklist.criteria[0].id;
    let basis = snapshot.criterion_basis(id).unwrap();
    let mut page = AnalysisPageState::default();
    refresh(&mut page, session, history_with(snapshot.clone()));

    // Accepting the unedited finding is valid. An overall assessment must wait.
    let overall = snapshot.assessment_edit_basis().unwrap();
    assert!(page.begin_review(session, run, None, &overall).is_none());
    assert!(page.begin_review(session, run, Some(id), &basis).is_some());
    assert!(page.begin_review(session, run, Some(id), &basis).is_none());
    let history = page.sessions.get_mut(&session).unwrap();
    history.selected_run_id = None;
    history.finish_review(run, Some(id), Ok(reviewed_snapshot(session, run)));
    assert!(history.selected_run_id.is_none());
    assert!(history.runs[&run].snapshot.is_reviewed(id));
    history.selected_run_id = Some(run);
    assert!(page.begin_review(session, run, Some(id), &basis).is_none());
}

#[test]
fn loaded_assessment_editor_uses_only_the_current_saved_decision() {
    for (stage, changed_result) in [
        (RunStage::Ready, false),
        (RunStage::Ready, true),
        (RunStage::Paused, false),
    ] {
        let mut snapshot = test_snapshot(Uuid::new_v4(), Uuid::new_v4(), RunStage::Ready);
        snapshot
            .operator_review
            .assessments
            .push(StudentAssessment {
                outcome: StudentOutcome::Pass,
                note: "Completed the exercise independently.".into(),
                basis: snapshot.assessment_basis().unwrap(),
                created_utc_ms: 1000,
            });
        snapshot.checkpoint.stage = stage;
        if changed_result {
            snapshot.checkpoint.assessments[0].reason = "A revised finding".into();
        }

        let entry = RunEntry::new(snapshot);
        let current = stage == RunStage::Ready && !changed_result;
        assert_eq!(
            entry.assessment_draft().unwrap().outcome,
            if current {
                StudentOutcome::Pass
            } else {
                StudentOutcome::NeedsEvidence
            }
        );
        assert_eq!(
            entry.assessment_draft().unwrap().note,
            if current {
                "Completed the exercise independently."
            } else {
                ""
            }
        );
        assert_eq!(entry.assessment_draft_is_saved(), current);
        assert_eq!(entry.snapshot.operator_review.assessments.len(), 1);
    }
}

#[test]
fn history_refresh_updates_a_pristine_overall_assessment() {
    let session = Uuid::new_v4();
    let run = Uuid::new_v4();
    let mut snapshot = test_snapshot(session, run, RunStage::Ready);
    let mut page = AnalysisPageState::default();
    page.apply_snapshot(snapshot.clone());
    let basis = snapshot.assessment_basis().unwrap();
    snapshot
        .operator_review
        .assessments
        .push(StudentAssessment {
            outcome: StudentOutcome::Pass,
            note: "Reviewed independently.".into(),
            basis,
            created_utc_ms: 5,
        });
    refresh(&mut page, session, history_with(snapshot));
    let entry = &page.sessions[&session].runs[&run];
    let displayed = entry.assessment_draft().unwrap();
    assert_eq!(displayed.outcome, StudentOutcome::Pass);
    assert_eq!(displayed.note, "Reviewed independently.");
    assert!(entry.assessment_draft_is_saved());
}

#[test]
fn refresh_preserves_an_unsaved_overall_edit_with_its_original_version() {
    let session = Uuid::new_v4();
    let run = Uuid::new_v4();
    let mut snapshot = reviewed_snapshot(session, run);
    let original = snapshot.assessment_edit_basis().unwrap();
    let mut page = AnalysisPageState::default();
    page.apply_snapshot(snapshot.clone());
    page.sessions
        .get_mut(&session)
        .unwrap()
        .runs
        .get_mut(&run)
        .unwrap()
        .edit_assessment(&original, |draft| draft.note = "Unsaved comment".into());
    page.sessions.get_mut(&session).unwrap().finish_review(
        run,
        None,
        Err("Saved assessment changed".into()),
    );

    snapshot
        .operator_review
        .assessments
        .push(StudentAssessment {
            outcome: StudentOutcome::Pass,
            note: "Saved from another window.".into(),
            basis: snapshot.assessment_basis().unwrap(),
            created_utc_ms: 5,
        });
    refresh(&mut page, session, history_with(snapshot));
    let entry = page
        .sessions
        .get_mut(&session)
        .unwrap()
        .runs
        .get_mut(&run)
        .unwrap();
    assert!(entry.review_error.is_none());
    entry.edit_assessment(&original, |draft| draft.note.clear());
    let displayed = entry.assessment_draft().unwrap();
    assert_ne!(
        displayed.basis,
        entry.snapshot.assessment_edit_basis().unwrap()
    );
    assert_eq!(displayed.basis, original);
    assert_eq!(displayed.note, "Unsaved comment");
    entry.assessment_edit = None;
    assert_eq!(
        entry.assessment_draft().unwrap().note,
        "Saved from another window."
    );
}

#[test]
fn reverting_the_edited_note_restores_a_clean_editor() {
    let mut snapshot = reviewed_snapshot(Uuid::new_v4(), Uuid::new_v4());
    snapshot
        .operator_review
        .assessments
        .push(StudentAssessment {
            outcome: StudentOutcome::Pass,
            note: "Original note".into(),
            basis: snapshot.assessment_basis().unwrap(),
            created_utc_ms: 5,
        });
    let basis = snapshot.assessment_edit_basis().unwrap();
    let mut entry = RunEntry::new(snapshot);
    entry.edit_assessment(&basis, |draft| draft.note.push(' '));
    assert!(!entry.assessment_draft_is_saved());
    entry.edit_assessment(&basis, |draft| {
        draft.note.pop();
    });
    assert!(entry.assessment_draft_is_saved());
}

#[test]
fn another_recordings_history_cannot_import_corrections_into_its_cached_review() {
    let selected_session = Uuid::from_u128(501);
    let other_session = Uuid::from_u128(502);
    let selected_run = Uuid::from_u128(503);
    let other_run = Uuid::from_u128(504);
    let original = test_snapshot(other_session, other_run, RunStage::Ready);
    let mut foreign = original.clone();
    foreign.corrections.push(HumanCorrection {
        id: Uuid::new_v4(),
        criterion_id: foreign.inputs.exercise.checklist.criteria[0].id,
        judgment: Judgment::Met,
        reason: "Saved only in the misplaced copy".into(),
        evidence_ids: Vec::new(),
        uses_outside_information: true,
        created_utc_ms: 1000,
        supersedes: None,
    });
    let mut page = AnalysisPageState::default();
    page.apply_snapshot(original.clone());

    refresh(
        &mut page,
        selected_session,
        RunHistory {
            runs: vec![
                test_snapshot(selected_session, selected_run, RunStage::Ready),
                foreign,
            ],
            archived: Vec::new(),
        },
    );

    assert_eq!(page.sessions[&selected_session].runs.len(), 1);
    assert!(
        page.sessions[&selected_session]
            .runs
            .contains_key(&selected_run)
    );
    assert_eq!(
        page.sessions[&other_session].runs[&other_run]
            .snapshot
            .corrections,
        original.corrections
    );
}

#[test]
fn delayed_history_refresh_cannot_replace_newer_live_progress() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let older = test_snapshot(session_id, run_id, RunStage::Scanning);
    let mut page = AnalysisPageState::default();
    page.apply_snapshot(older.clone());
    let read = begin_refresh(&mut page, session_id);
    page.apply_snapshot(test_snapshot(session_id, run_id, RunStage::Ready));
    page.finish_history_load(session_id, read, Ok(history_with(older)));
    assert_eq!(
        page.sessions[&session_id].runs[&run_id]
            .snapshot
            .checkpoint
            .stage,
        RunStage::Ready
    );
}

#[test]
fn a_review_saved_during_history_loading_survives_the_older_disk_result() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let earlier = test_snapshot(session_id, run_id, RunStage::Ready);
    let assessment = StudentAssessment {
        basis: earlier.assessment_basis().unwrap(),
        outcome: StudentOutcome::Pass,
        note: "Confirmed in footage".into(),
        created_utc_ms: 10,
    };
    let mut saved = earlier.clone();
    saved.operator_review.assessments.push(assessment.clone());

    let mut page = AnalysisPageState::default();
    page.apply_snapshot(earlier.clone());
    let read = begin_refresh(&mut page, session_id);
    page.sessions
        .get_mut(&session_id)
        .unwrap()
        .finish_review(run_id, None, Ok(saved));
    page.finish_history_load(session_id, read, Ok(history_with(earlier)));

    let entry = &page.sessions[&session_id].runs[&run_id];
    assert_eq!(
        entry.snapshot.current_student_assessment(),
        Some(&assessment)
    );
}

#[test]
fn surviving_recording_copy_reloads_history_and_preserves_unsaved_review() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let snapshot = test_snapshot(session_id, run_id, RunStage::Ready);
    let criterion_id = snapshot.inputs.exercise.checklist.criteria[0].id;
    let mut page = AnalysisPageState::default();
    page.apply_snapshot(snapshot.clone());
    let session = page.sessions.get_mut(&session_id).unwrap();
    session.directory = "/original".into();
    session.loaded = true;
    session.selected_run_id = Some(run_id);
    let basis = page.sessions[&session_id].runs[&run_id]
        .snapshot
        .criterion_basis(criterion_id)
        .unwrap();
    page.edit_checkpoint(session_id, run_id, criterion_id, &basis, |draft| {
        draft.comment = "Unsaved review".into()
    });

    let id = page
        .begin_history_load(session_id, "/backup".into(), false)
        .unwrap();

    assert_eq!(
        page.sessions[&session_id].directory,
        std::path::PathBuf::from("/backup")
    );
    assert!(!page.sessions[&session_id].runs[&run_id].available);
    page.finish_history_load(
        session_id,
        id,
        Ok(RunHistory {
            runs: vec![snapshot],
            archived: Vec::new(),
        }),
    );
    let session = &page.sessions[&session_id];
    assert!(session.loaded);
    assert!(session.runs[&run_id].available);
    assert_eq!(session.selected_run_id, Some(run_id));
    assert_eq!(
        session.runs[&run_id].drafts[&criterion_id].decision.comment,
        "Unsaved review"
    );
}

#[test]
fn surviving_copy_does_not_inherit_reviews_saved_only_in_the_original_folder() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let backup = test_snapshot(session_id, run_id, RunStage::Ready);
    let mut original = backup.clone();
    original.corrections.push(HumanCorrection {
        id: Uuid::new_v4(),
        criterion_id: original.inputs.exercise.checklist.criteria[0].id,
        judgment: Judgment::Met,
        reason: "Saved after the backup was copied".into(),
        evidence_ids: Vec::new(),
        uses_outside_information: true,
        created_utc_ms: 1000,
        supersedes: None,
    });
    original
        .operator_review
        .marks
        .push(backend::analysis::ReviewMark {
            decision: None,
            criterion_id: original.inputs.exercise.checklist.criteria[0].id,
            basis: original
                .criterion_basis(original.inputs.exercise.checklist.criteria[0].id)
                .unwrap(),
            created_utc_ms: 1000,
        });
    original
        .operator_review
        .assessments
        .push(backend::analysis::StudentAssessment {
            outcome: backend::analysis::StudentOutcome::Pass,
            note: "Assessment saved after the backup was copied".into(),
            basis: original.assessment_basis().unwrap(),
            created_utc_ms: 1000,
        });
    let mut page = AnalysisPageState::default();
    page.apply_snapshot(original);
    let session = page.sessions.get_mut(&session_id).unwrap();
    session.directory = "/original".into();
    session.loaded = true;
    let id = page
        .begin_history_load(session_id, "/backup".into(), false)
        .unwrap();

    page.finish_history_load(
        session_id,
        id,
        Ok(RunHistory {
            runs: vec![backup.clone()],
            archived: Vec::new(),
        }),
    );

    assert_eq!(
        page.sessions[&session_id].runs[&run_id]
            .snapshot
            .corrections,
        backup.corrections
    );
    assert_eq!(
        page.sessions[&session_id].runs[&run_id]
            .snapshot
            .operator_review,
        backup.operator_review
    );
}

#[test]
fn an_old_folder_read_cannot_publish_after_history_moves_to_another_folder() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let mut page = AnalysisPageState::default();
    let old_id = page
        .begin_history_load(session_id, "/original".into(), false)
        .unwrap();
    let new_id = page
        .begin_history_load(session_id, "/backup".into(), false)
        .unwrap();

    page.finish_history_load(
        session_id,
        old_id,
        Ok(RunHistory {
            runs: vec![test_snapshot(session_id, run_id, RunStage::Ready)],
            archived: Vec::new(),
        }),
    );

    assert!(page.sessions[&session_id].runs.is_empty());
    assert!(page.sessions[&session_id].is_loading());
    page.finish_history_load(session_id, new_id, Ok(RunHistory::default()));
    assert!(!page.sessions[&session_id].is_loading());
    assert!(page.sessions[&session_id].loaded);
}

#[test]
fn history_keeps_its_folder_while_operator_review_is_saving() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let mut page = AnalysisPageState::default();
    page.apply_snapshot(test_snapshot(session_id, run_id, RunStage::Ready));
    let session = page.sessions.get_mut(&session_id).unwrap();
    session.directory = "/original".into();
    session.loaded = true;
    session.runs.get_mut(&run_id).unwrap().saving_review = true;

    assert!(
        page.begin_history_load(session_id, "/backup".into(), false)
            .is_none()
    );
    assert_eq!(
        page.sessions[&session_id].directory,
        std::path::PathBuf::from("/original")
    );

    page.sessions
        .get_mut(&session_id)
        .unwrap()
        .runs
        .get_mut(&run_id)
        .unwrap()
        .saving_review = false;
    assert!(
        page.begin_history_load(session_id, "/backup".into(), false)
            .is_some()
    );
}

#[test]
fn refreshing_an_open_new_analysis_form_keeps_it_selected() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let snapshot = test_snapshot(session_id, run_id, RunStage::Ready);
    let mut page = AnalysisPageState::default();
    refresh(&mut page, session_id, history_with(snapshot.clone()));
    let session = page.sessions.get_mut(&session_id).unwrap();
    assert_eq!(session.selected_run_id, Some(run_id));
    session.selected_run_id = None;
    refresh(&mut page, session_id, history_with(snapshot));
    assert_eq!(page.sessions[&session_id].selected_run_id, None);
}

#[test]
fn unreadable_history_hides_the_cached_run_but_preserves_unsaved_review() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let original = test_snapshot(session_id, run_id, RunStage::Ready);
    let criterion_id = original.inputs.exercise.checklist.criteria[0].id;
    let mut page = AnalysisPageState::default();
    page.apply_snapshot(original.clone());
    page.sessions.get_mut(&session_id).unwrap().selected_run_id = Some(run_id);
    let basis = page.sessions[&session_id].runs[&run_id]
        .snapshot
        .criterion_basis(criterion_id)
        .unwrap();
    page.edit_checkpoint(session_id, run_id, criterion_id, &basis, |draft| {
        draft.comment = "An unsaved review note".into();
    });
    let archived = ArchivedRun {
        id: run_id,
        message: "The saved run cannot be read".into(),
        ..Default::default()
    };

    refresh(
        &mut page,
        session_id,
        RunHistory {
            runs: Vec::new(),
            archived: vec![archived.clone()],
        },
    );

    let session = &page.sessions[&session_id];
    assert!(!session.runs[&run_id].available);
    assert_eq!(session.selected_run_id, None);
    assert_eq!(session.archived, vec![archived]);
    assert_eq!(
        session.runs[&run_id].drafts[&criterion_id].decision.comment,
        "An unsaved review note"
    );

    refresh(&mut page, session_id, history_with(original));
    assert!(page.sessions[&session_id].runs[&run_id].available);
    assert_eq!(page.sessions[&session_id].selected_run_id, Some(run_id));
    assert_eq!(
        page.sessions[&session_id].runs[&run_id].drafts[&criterion_id]
            .decision
            .comment,
        "An unsaved review note"
    );
}

#[test]
fn a_history_read_started_before_live_progress_cannot_hide_the_updated_run() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let mut page = AnalysisPageState::default();
    page.apply_snapshot(test_snapshot(session_id, run_id, RunStage::Scanning));
    let read = begin_refresh(&mut page, session_id);
    page.apply_snapshot(test_snapshot(session_id, run_id, RunStage::Ready));

    page.finish_history_load(session_id, read, Ok(RunHistory::default()));

    assert!(page.sessions[&session_id].runs[&run_id].available);
    assert_eq!(page.sessions[&session_id].selected_run_id, Some(run_id));
}

#[test]
fn a_history_refresh_cannot_hide_the_active_run_between_progress_callbacks() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let mut page = AnalysisPageState::default();
    page.apply_snapshot(test_snapshot(session_id, run_id, RunStage::Scanning));
    let read = begin_refresh(&mut page, session_id);
    page.active = Some(ActiveRun {
        token: Uuid::new_v4(),
        session_id,
        run_id: Some(run_id),
        pause: Default::default(),
    });

    page.finish_history_load(session_id, read, Ok(RunHistory::default()));

    assert!(page.sessions[&session_id].runs[&run_id].available);
}

#[test]
fn progress_for_another_run_preserves_selection_and_correction_draft() {
    let session_id = Uuid::new_v4();
    let selected = Uuid::new_v4();
    let other = Uuid::new_v4();
    let first = test_snapshot(session_id, selected, RunStage::Ready);
    let criterion = first.inputs.exercise.checklist.criteria[0].id;
    let mut page = AnalysisPageState::default();
    page.apply_snapshot(first);
    page.sessions.get_mut(&session_id).unwrap().selected_run_id = Some(selected);
    let basis = page.sessions[&session_id].runs[&selected]
        .snapshot
        .criterion_basis(criterion)
        .unwrap();
    page.edit_checkpoint(session_id, selected, criterion, &basis, |draft| {
        draft.comment = "My unsaved note".into()
    });
    page.apply_snapshot(test_snapshot(session_id, other, RunStage::Ready));
    assert_eq!(page.sessions[&session_id].selected_run_id, Some(selected));
    assert_eq!(
        page.sessions[&session_id].runs[&selected].drafts[&criterion]
            .decision
            .comment,
        "My unsaved note"
    );
}

#[test]
fn execution_snapshot_cannot_remove_a_concurrently_saved_human_correction() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let earlier = test_snapshot(session_id, run_id, RunStage::Scanning);
    let mut corrected = earlier.clone();
    let correction = HumanCorrection {
        id: Uuid::new_v4(),
        criterion_id: earlier.inputs.exercise.checklist.criteria[0].id,
        judgment: Judgment::Met,
        reason: "Verified in footage.".into(),
        evidence_ids: vec!["candidate-1".into()],
        uses_outside_information: false,
        created_utc_ms: 1,
        supersedes: None,
    };
    corrected.corrections.push(correction.clone());
    let mut page = AnalysisPageState::default();
    page.apply_snapshot(corrected);
    page.apply_snapshot(earlier);
    assert_eq!(
        page.sessions[&session_id].runs[&run_id]
            .snapshot
            .corrections,
        vec![correction]
    );
}
