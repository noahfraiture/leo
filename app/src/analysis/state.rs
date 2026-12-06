use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use backend::analysis::{CheckpointDecision, RunHistory, RunSnapshot};
use dioxus::prelude::*;
use uuid::Uuid;

/// Active work and unsaved instructor corrections survive navigation between recordings.
#[derive(Clone, Copy)]
pub struct AnalysisContext {
    pub state: Signal<AnalysisPageState>,
}

/// Unsaved input is tied to the version the instructor actually inspected.
#[derive(Clone, PartialEq)]
pub struct CheckpointDraft {
    pub basis: String,
    pub decision: CheckpointDecision,
}

/// The saved run plus navigation and correction state that survive progress callbacks.
#[derive(Clone)]
pub struct RunEntry {
    pub snapshot: RunSnapshot,
    /// False when a history refresh found this cached run missing or unreadable on disk.
    /// Its unsaved review drafts remain in memory in case the run is restored.
    pub available: bool,
    /// An in-flight disk read must preserve a newer progress callback or saved review.
    updated_during_load: Option<Uuid>,
    pub selected_criterion: Option<Uuid>,
    /// Identifies explicit seeks, including a second click on the same timestamp.
    pub playback_seek: Option<(Uuid, u64)>,
    pub references: super::references::ReferenceMedia,
    pub drafts: BTreeMap<Uuid, CheckpointDraft>,
    pub attention_only: bool,
    pub saving_review: bool,
    pub review_error: Option<String>,
    pub assessment_edit: Option<AssessmentDraft>,
}
impl RunEntry {
    /// Keep the original draft basis across navigation, including a refresh that changed the finding.
    pub fn checkpoint_draft(&self, id: Uuid) -> Option<CheckpointDraft> {
        if let Some(draft) = self.drafts.get(&id) {
            return Some(draft.clone());
        }
        Some(CheckpointDraft {
            basis: self.snapshot.criterion_basis(id).ok()?,
            decision: self.snapshot.checkpoint_decision(id)?,
        })
    }

    pub fn needs_attention(&self, id: Uuid) -> bool {
        self.snapshot
            .checkpoint_decision(id)
            .is_some_and(|decision| decision.judgment != backend::analysis::Judgment::Met)
    }

    /// Advance only if the instructor is still looking at the checkpoint that finished saving.
    pub fn finish_checkpoint(&mut self, id: Uuid) {
        self.drafts.remove(&id);
        if self.selected_criterion != Some(id) {
            return;
        }
        let criteria = &self.snapshot.inputs.exercise.checklist.criteria;
        let next = |only_attention: bool| {
            let offset = criteria
                .iter()
                .position(|c| c.id == id)
                .map_or(0, |i| i + 1);
            criteria
                .iter()
                .cycle()
                .skip(offset)
                .take(criteria.len())
                .find(|c| {
                    !self.snapshot.is_reviewed(c.id)
                        && (!only_attention || self.needs_attention(c.id))
                })
                .map(|c| c.id)
        };
        let filtered = next(self.attention_only);
        let remaining = filtered.or_else(|| next(false));
        if filtered.is_none() {
            self.attention_only = false;
        }
        self.selected_criterion = remaining.or(Some(id));
    }

    /// Restore a current saved decision when first opening a run; later updates retain its draft.
    pub fn new(snapshot: RunSnapshot) -> Self {
        Self {
            selected_criterion: snapshot
                .inputs
                .exercise
                .checklist
                .criteria
                .first()
                .map(|item| item.id),
            snapshot,
            available: true,
            updated_during_load: None,
            playback_seek: None,
            references: Default::default(),
            drafts: BTreeMap::new(),
            attention_only: false,
            saving_review: false,
            review_error: None,
            assessment_edit: None,
        }
    }

    /// A clean editor follows the current saved assessment. A pending edit keeps its original basis.
    pub fn assessment_draft(&self) -> Option<AssessmentDraft> {
        if let Some(draft) = &self.assessment_edit {
            return Some(draft.clone());
        }
        let saved = self.snapshot.current_student_assessment();
        Some(AssessmentDraft {
            basis: self.snapshot.assessment_edit_basis().ok()?,
            outcome: saved.map_or(backend::analysis::StudentOutcome::NeedsEvidence, |s| {
                s.outcome
            }),
            note: saved.map(|s| s.note.clone()).unwrap_or_default(),
        })
    }

    pub fn edit_assessment(&mut self, basis: &str, update: impl FnOnce(&mut AssessmentDraft)) {
        if self.saving_review
            || self.snapshot.assessment_edit_basis().ok().as_deref() != Some(basis)
        {
            return;
        }
        if let Some(mut draft) = self.assessment_draft()
            && draft.basis == basis
        {
            update(&mut draft);
            let saved = self.snapshot.current_student_assessment();
            let unchanged = saved.map_or(
                draft.outcome == backend::analysis::StudentOutcome::NeedsEvidence
                    && draft.note.is_empty(),
                |s| s.outcome == draft.outcome && s.note == draft.note,
            );
            self.assessment_edit = (!unchanged).then_some(draft);
        }
    }

    pub fn assessment_draft_is_saved(&self) -> bool {
        self.assessment_edit.is_none() && self.snapshot.current_student_assessment().is_some()
    }
}

/// Unsaved overall assessment belongs to the run and decision version originally displayed.
#[derive(Clone)]
pub struct AssessmentDraft {
    pub basis: String,
    pub outcome: backend::analysis::StudentOutcome,
    pub note: String,
}

/// One recording's independent run history. Loading another recording does not change this selection.
#[derive(Default)]
pub struct SessionAnalyses {
    pub directory: PathBuf,
    pub recordings: Arc<backend::analysis::PlaybackRecordings>,
    pub runs: BTreeMap<Uuid, RunEntry>,
    pub archived: Vec<backend::analysis::ArchivedRun>,
    pub selected_run_id: Option<Uuid>,
    pub loaded: bool,
    /// Identifies the worker allowed to publish this directory's history.
    history_load_id: Option<Uuid>,
    pub error: Option<String>,
}

impl SessionAnalyses {
    pub fn is_loading(&self) -> bool {
        self.history_load_id.is_some()
    }

    /// The recording inbox and default selection share the same creation-time and ID ordering.
    pub fn latest_available_run(&self) -> Option<&RunEntry> {
        self.runs
            .values()
            .filter(|entry| entry.available)
            .max_by_key(|entry| {
                (
                    entry.snapshot.inputs.created_utc_ms,
                    entry.snapshot.inputs.id,
                )
            })
    }

    fn store_snapshot(&mut self, snapshot: RunSnapshot) {
        use std::collections::btree_map::Entry;
        let entry = match self.runs.entry(snapshot.inputs.id) {
            Entry::Occupied(slot) => {
                let entry = slot.into_mut();
                entry.snapshot = snapshot;
                entry
            }
            Entry::Vacant(slot) => slot.insert(RunEntry::new(snapshot)),
        };
        entry.available = true;
        entry.updated_during_load = self.history_load_id;
    }

    /// Apply disk history only to runs that have not changed since this worker started.
    fn apply_history(
        &mut self,
        session_id: Uuid,
        id: Uuid,
        history: Result<RunHistory, String>,
        active_run: Option<Uuid>,
    ) {
        // Preserve the instructor's explicit choice to open the New analysis form.
        let new_analysis_open = self.loaded
            && self.selected_run_id.is_none()
            && self.runs.values().any(|entry| entry.available);

        match history {
            Ok(history) => {
                for run in history.runs {
                    if run.inputs.initial_evidence.session_id == session_id
                        && self
                            .runs
                            .get(&run.inputs.id)
                            .is_none_or(|entry| entry.updated_during_load != Some(id))
                    {
                        self.store_snapshot(run);
                    }
                }
                self.archived = history.archived;
                self.loaded = true;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        // A missing run keeps its drafts. Live work stays available even if it is absent on disk.
        for (run_id, entry) in &mut self.runs {
            if Some(*run_id) != active_run && entry.updated_during_load != Some(id) {
                entry.available = false;
            }
        }
        let selected_available = self
            .selected_run_id
            .and_then(|id| self.runs.get(&id))
            .is_some_and(|entry| entry.available);
        if !new_analysis_open && !selected_available {
            self.selected_run_id = self
                .latest_available_run()
                .map(|entry| entry.snapshot.inputs.id);
        }
        self.history_load_id = None;
    }

    /// Apply the saved review without replacing live execution progress or a newer selection.
    pub fn finish_review(
        &mut self,
        run_id: Uuid,
        criterion: Option<Uuid>,
        result: Result<RunSnapshot, String>,
    ) {
        let Some(entry) = self.runs.get_mut(&run_id) else {
            return;
        };
        entry.saving_review = false;
        match result {
            Ok(updated) => {
                entry.snapshot.operator_review = updated.operator_review;
                entry.updated_during_load = self.history_load_id;
                if let Some(id) = criterion {
                    entry.finish_checkpoint(id);
                } else {
                    entry.assessment_edit = None;
                }
            }
            Err(error) => entry.review_error = Some(error),
        }
    }
}

#[derive(Clone)]
pub struct ActiveRun {
    /// Distinguishes preparations for the same recording before a saved run ID exists.
    pub token: Uuid,
    pub session_id: Uuid,
    pub run_id: Option<Uuid>,
    /// Shared with this execution only. A resumed run always gets a new handle.
    pub pause: tokio_util::sync::CancellationToken,
}

/// Analysis owns only evaluation work; recording/session discovery remain in OperatorState.
#[derive(Default)]
pub struct AnalysisPageState {
    pub sessions: BTreeMap<Uuid, SessionAnalyses>,
    pub active: Option<ActiveRun>,
    pub exercise_id: Option<Uuid>,
}
impl AnalysisPageState {
    /// Route UI input only to the available run for which the control was rendered.
    pub fn selected_run_mut(&mut self, session_id: Uuid, expected: Uuid) -> Option<&mut RunEntry> {
        let session = self.sessions.get_mut(&session_id)?;
        if session.selected_run_id != Some(expected) {
            return None;
        }
        session
            .runs
            .get_mut(&expected)
            .filter(|entry| entry.available)
    }

    /// Keep a recording bound to its current folder while model or review writes still own it.
    pub fn session_work_in_progress(&self, session_id: Uuid) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.session_id == session_id)
            || self
                .sessions
                .get(&session_id)
                .is_some_and(|session| session.runs.values().any(|entry| entry.saving_review))
    }

    /// Claim a history read, invalidating old folder results while preserving unsaved drafts.
    pub fn begin_history_load(
        &mut self,
        session_id: Uuid,
        directory: PathBuf,
        refresh: bool,
    ) -> Option<Uuid> {
        let busy = self.session_work_in_progress(session_id);
        let session = self.sessions.entry(session_id).or_default();
        let changed_directory = session.directory != directory;
        if (changed_directory && busy)
            || (!changed_directory && (session.is_loading() || (session.loaded && !refresh)))
        {
            return None;
        }
        if changed_directory {
            session.recordings = Arc::default();
            session.loaded = false;
            session.archived.clear();
            for entry in session.runs.values_mut() {
                entry.available = false;
                entry.playback_seek = None;
                entry.references = Default::default();
            }
        }
        let id = Uuid::new_v4();
        session.directory = directory;
        session.history_load_id = Some(id);
        session.error = None;
        Some(id)
    }

    /// Ignore an older directory's response after a replacement read has taken ownership.
    pub fn finish_history_load(
        &mut self,
        session_id: Uuid,
        id: Uuid,
        history: Result<RunHistory, String>,
    ) {
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return;
        };
        if session.history_load_id == Some(id) {
            let active_run = self
                .active
                .as_ref()
                .filter(|run| run.session_id == session_id)
                .and_then(|run| run.run_id);
            session.apply_history(session_id, id, history, active_run);
        }
    }

    /// Queued input events only apply to their original checkpoint and review version.
    pub fn edit_checkpoint(
        &mut self,
        session_id: Uuid,
        run_id: Uuid,
        criterion_id: Uuid,
        basis: &str,
        update: impl FnOnce(&mut CheckpointDecision),
    ) {
        let Some(entry) = self
            .selected_run_mut(session_id, run_id)
            .filter(|entry| !entry.saving_review && entry.selected_criterion == Some(criterion_id))
        else {
            return;
        };
        if let Some(mut draft) = entry.checkpoint_draft(criterion_id)
            && draft.basis == basis
        {
            update(&mut draft.decision);
            if entry.snapshot.checkpoint_decision(criterion_id).as_ref() == Some(&draft.decision)
                && entry.snapshot.criterion_basis(criterion_id).as_deref().ok() == Some(basis)
            {
                entry.drafts.remove(&criterion_id);
            } else {
                entry.drafts.insert(criterion_id, draft);
            }
            entry.review_error = None;
        }
    }

    /// Merge a durable callback by its own identity, preserving review selections and manual edits.
    pub fn apply_snapshot(&mut self, mut snapshot: RunSnapshot) {
        let session_id = snapshot.inputs.initial_evidence.session_id;
        let session = self.sessions.entry(session_id).or_default();
        let id = snapshot.inputs.id;
        if let Some(entry) = session.runs.get(&id) {
            // A concurrent saved correction can be newer than an in-flight execution snapshot.
            for correction in &entry.snapshot.corrections {
                if !snapshot
                    .corrections
                    .iter()
                    .any(|item| item.id == correction.id)
                {
                    snapshot.corrections.push(correction.clone());
                }
            }
            for mark in &entry.snapshot.operator_review.marks {
                if !snapshot.operator_review.marks.contains(mark) {
                    snapshot.operator_review.marks.push(mark.clone());
                }
            }
            for assessment in &entry.snapshot.operator_review.assessments {
                if !snapshot.operator_review.assessments.contains(assessment) {
                    snapshot
                        .operator_review
                        .assessments
                        .push(assessment.clone());
                }
            }
        }
        session.store_snapshot(snapshot);
    }
}

/// Install analysis state once in the application root so routing cannot cancel a run.
pub fn use_analysis_context() {
    let state = use_hook(|| Signal::new_in_scope(AnalysisPageState::default(), ScopeId::ROOT));
    use_context_provider(|| AnalysisContext { state });
}
