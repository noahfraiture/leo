//! Edits and writes target the recording, run and version the instructor actually reviewed.
use super::{
    AnalysisContext, AnalysisPageState,
    state::{AssessmentDraft, CheckpointDraft, RunEntry},
};
use backend::analysis::{CheckpointDecision, RunStage, RunStore, StudentOutcome};
use dioxus::prelude::*;
use uuid::Uuid;

impl RunEntry {
    // A refresh retains unsaved drafts. Both the draft and the current finding must still
    // match the event, including a timestamp arriving asynchronously from the video player.
    fn editable_checkpoint(&self, id: Uuid, basis: &str) -> Option<CheckpointDraft> {
        if self.selected_criterion != Some(id)
            || self.snapshot.criterion_basis(id).ok().as_deref() != Some(basis)
        {
            return None;
        }
        self.checkpoint_draft(id)
            .filter(|draft| draft.basis == basis)
    }

    fn editable_assessment(&self, basis: &str) -> Option<AssessmentDraft> {
        if !self.drafts.is_empty()
            || !self.snapshot.all_checkpoints_reviewed()
            || self.snapshot.assessment_edit_basis().ok().as_deref() != Some(basis)
        {
            return None;
        }
        self.assessment_draft().filter(|draft| draft.basis == basis)
    }

    pub fn edit_assessment(&mut self, basis: &str, update: impl FnOnce(&mut AssessmentDraft)) {
        let Some(mut draft) = self.editable_assessment(basis) else {
            return;
        };
        update(&mut draft);
        let unchanged = match self.snapshot.current_student_assessment() {
            Some(saved) => saved.outcome == draft.outcome && saved.note == draft.note,
            None => draft.outcome == StudentOutcome::NeedsEvidence && draft.note.is_empty(),
        };
        self.assessment_edit = (!unchanged).then_some(draft);
        self.review_error = None;
    }
}

impl AnalysisPageState {
    /// Review events cannot change drafts during a refresh, a save or a different selection.
    pub fn review_entry_mut(&mut self, session_id: Uuid, run_id: Uuid) -> Option<&mut RunEntry> {
        if self.sessions.get(&session_id)?.is_loading() {
            return None;
        }
        self.selected_run_mut(session_id, run_id).filter(|entry| {
            !entry.saving_review && entry.snapshot.checkpoint.stage == RunStage::Ready
        })
    }

    /// Apply a queued input event only to its original checkpoint and review version.
    pub fn edit_checkpoint(
        &mut self,
        session_id: Uuid,
        run_id: Uuid,
        criterion_id: Uuid,
        basis: &str,
        update: impl FnOnce(&mut CheckpointDecision),
    ) {
        let Some(entry) = self.review_entry_mut(session_id, run_id) else {
            return;
        };
        let Some(mut draft) = entry.editable_checkpoint(criterion_id, basis) else {
            return;
        };
        update(&mut draft.decision);
        if entry.snapshot.checkpoint_decision(criterion_id).as_ref() == Some(&draft.decision) {
            entry.drafts.remove(&criterion_id);
        } else {
            entry.drafts.insert(criterion_id, draft);
        }
        entry.review_error = None;
    }

    /// Capture the validated draft and claim the save in the same synchronous state update.
    pub fn begin_review(
        &mut self,
        session_id: Uuid,
        run_id: Uuid,
        criterion: Option<Uuid>,
        basis: &str,
    ) -> Option<ReviewSubmission> {
        let entry = self.review_entry_mut(session_id, run_id)?;
        let submission = match criterion {
            Some(id) => ReviewSubmission::Checkpoint(id, entry.editable_checkpoint(id, basis)?),
            None if !entry.assessment_draft_is_saved() => {
                ReviewSubmission::Overall(entry.editable_assessment(basis)?)
            }
            None => return None,
        };
        entry.saving_review = true;
        entry.review_error = None;
        Some(submission)
    }
}

/// A single write with the original version for the backend's final on-disk conflict check.
pub enum ReviewSubmission {
    Checkpoint(Uuid, CheckpointDraft),
    Overall(AssessmentDraft),
}

/// Save one checkpoint or the optional overall assessment, even if the user later navigates away.
pub fn save_review(
    mut context: AnalysisContext,
    session_id: Uuid,
    run_id: Uuid,
    criterion: Option<Uuid>,
    basis: &str,
) {
    let (directory, submission) = {
        let mut page = context.state.write();
        let Some(submission) = page.begin_review(session_id, run_id, criterion, basis) else {
            return;
        };
        (page.sessions[&session_id].directory.clone(), submission)
    };
    dioxus::dioxus_core::spawn_forever(async move {
        let result = tokio::task::spawn_blocking(move || {
            let store = RunStore::new(directory);
            match submission {
                ReviewSubmission::Checkpoint(id, draft) => {
                    store.save_checkpoint_review(run_id, id, draft.decision, &draft.basis)
                }
                ReviewSubmission::Overall(draft) => {
                    store.save_student_assessment(run_id, draft.outcome, draft.note, &draft.basis)
                }
            }
        })
        .await
        .map_err(|_| "The review could not be saved.".to_string())
        .and_then(|result| result.map_err(|error| error.to_string()));
        if let Some(session) = context.state.write().sessions.get_mut(&session_id) {
            session.finish_review(run_id, criterion, result);
        }
    });
}
