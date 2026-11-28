//! Saves scoped to the recording, run, and finding the instructor reviewed.
use super::AnalysisContext;
use backend::analysis::{RunSnapshot, RunStore};
use dioxus::prelude::*;
use uuid::Uuid;

/// Save one complete checkpoint decision before advancing to the next unreviewed item.
pub fn save_checkpoint(
    context: AnalysisContext,
    session_id: Uuid,
    run_id: Uuid,
    criterion_id: Uuid,
    basis: String,
) {
    let draft = {
        let page = context.state.read();
        page.sessions
            .get(&session_id)
            .filter(|session| session.selected_run_id == Some(run_id))
            .and_then(|session| session.runs.get(&run_id))
            .filter(|entry| entry.selected_criterion == Some(criterion_id))
            .and_then(|entry| entry.checkpoint_draft(criterion_id))
            .filter(|draft| draft.basis == basis)
    };
    if let Some(draft) = draft {
        save(
            context,
            session_id,
            run_id,
            Some(criterion_id),
            move |store| store.save_checkpoint_review(run_id, criterion_id, draft.decision, &basis),
        );
    }
}

pub fn save_assessment(context: AnalysisContext, session_id: Uuid, run_id: Uuid, basis: String) {
    let submitted = {
        let page = context.state.read();
        page.sessions
            .get(&session_id)
            .filter(|session| session.selected_run_id == Some(run_id))
            .and_then(|session| session.runs.get(&run_id))
            .filter(|entry| !entry.assessment_draft_is_saved() && entry.drafts.is_empty())
            .filter(|entry| entry.snapshot.assessment_edit_basis().ok().as_deref() == Some(&basis))
            .and_then(|entry| entry.assessment_draft())
            .filter(|draft| draft.basis == basis)
    };
    if let Some(draft) = submitted {
        save(context, session_id, run_id, None, move |store| {
            store.save_student_assessment(run_id, draft.outcome, draft.note, &basis)
        });
    }
}

fn save(
    mut context: AnalysisContext,
    session_id: Uuid,
    run_id: Uuid,
    checkpoint: Option<Uuid>,
    operation: impl FnOnce(RunStore) -> backend::analysis::RunResult<RunSnapshot> + Send + 'static,
) {
    let directory = {
        let mut page = context.state.write();
        let Some(session) = page.sessions.get_mut(&session_id) else {
            return;
        };
        let Some(entry) = session.runs.get_mut(&run_id) else {
            return;
        };
        if entry.saving_review
            || !entry.available
            || session.loading
            || entry.snapshot.checkpoint.stage != backend::analysis::RunStage::Ready
        {
            return;
        }
        entry.saving_review = true;
        entry.review_error = None;
        session.directory.clone()
    };
    dioxus::dioxus_core::spawn_forever(async move {
        let result = tokio::task::spawn_blocking(move || operation(RunStore::new(directory)))
            .await
            .map_err(|_| "The review could not be saved.".to_string())
            .and_then(|result| result.map_err(|error| error.to_string()));
        let mut page = context.state.write();
        if let Some(entry) = page
            .sessions
            .get_mut(&session_id)
            .and_then(|session| session.runs.get_mut(&run_id))
        {
            entry.saving_review = false;
            match result {
                Ok(updated) => {
                    entry.snapshot.operator_review = updated.operator_review;
                    entry.snapshot_generation = entry.snapshot_generation.wrapping_add(1);
                    if let Some(criterion_id) = checkpoint {
                        entry.finish_checkpoint(criterion_id);
                    } else {
                        entry.assessment_edit = None;
                    }
                }
                Err(error) => entry.review_error = Some(error),
            }
        }
    });
}
