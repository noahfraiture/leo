use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use backend::analysis::{CheckpointDecision, RunHistory, RunSnapshot};
use dioxus::prelude::*;
use uuid::Uuid;

/// Navigation state is kept above the router, together with active work and unsaved corrections.
#[derive(Clone, Copy)]
pub struct AnalysisContext {
    pub state: Signal<AnalysisPageState>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum AnalysisTab {
    #[default]
    Configure,
    Recordings,
    Evaluate,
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
    /// Progress generation captured before reading history on a worker.
    pub snapshot_generation: u64,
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
            snapshot_generation: 0,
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
    pub loading: bool,
    /// Identifies the worker allowed to publish this directory's history.
    pub history_load_id: Option<Uuid>,
    pub error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ActiveRun {
    /// Distinguishes preparations for the same recording before a saved run ID exists.
    pub token: Uuid,
    pub session_id: Uuid,
    pub run_id: Option<Uuid>,
}

/// Analysis owns only evaluation work; recording/session discovery remain in OperatorState.
#[derive(Default)]
pub struct AnalysisPageState {
    pub tab: AnalysisTab,
    pub sessions: BTreeMap<Uuid, SessionAnalyses>,
    pub active: Option<ActiveRun>,
    pub exercise_id: Option<Uuid>,
    pub model_profile_id: Option<String>,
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
    ) -> Option<(Uuid, BTreeMap<Uuid, u64>)> {
        let busy = self.session_work_in_progress(session_id);
        let session = self.sessions.entry(session_id).or_default();
        let changed_directory = session.directory != directory;
        if (changed_directory && busy)
            || (!changed_directory && (session.loading || (session.loaded && !refresh)))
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
        session.loading = true;
        session.error = None;
        let generations = session
            .runs
            .iter()
            .map(|(id, entry)| (*id, entry.snapshot_generation))
            .collect();
        Some((id, generations))
    }

    /// Ignore an older directory's response after a replacement read has taken ownership.
    pub fn finish_history_load(
        &mut self,
        session_id: Uuid,
        id: Uuid,
        history: Result<RunHistory, String>,
        generations: &BTreeMap<Uuid, u64>,
    ) {
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return;
        };
        if session.history_load_id != Some(id) {
            return;
        }
        session.history_load_id = None;
        self.apply_history(session_id, history, generations);
    }

    /// Apply a history read without hiding newer live progress or discarding review drafts.
    pub fn apply_history(
        &mut self,
        session_id: Uuid,
        history: Result<RunHistory, String>,
        expected_generations: &BTreeMap<Uuid, u64>,
    ) {
        let (mut history, error) = match history {
            Ok(history) => (history, None),
            Err(error) => (RunHistory::default(), Some(error)),
        };
        // A foreign history response must never update another recording's cached review.
        history
            .runs
            .retain(|run| run.inputs.initial_evidence.session_id == session_id);
        // A refresh must keep an explicitly opened New analysis form above existing history.
        let new_analysis_open = self.sessions.get(&session_id).is_some_and(|session| {
            session.loaded
                && session.selected_run_id.is_none()
                && session.runs.values().any(|entry| entry.available)
        });
        let discovered = history
            .runs
            .iter()
            .map(|run| run.inputs.id)
            .collect::<std::collections::HashSet<_>>();
        for run in history.runs {
            let generation = expected_generations.get(&run.inputs.id).copied();
            self.apply_history_snapshot(run, generation);
        }
        let active_run = self
            .active
            .filter(|active| active.session_id == session_id)
            .and_then(|active| active.run_id);
        let session = self.sessions.entry(session_id).or_default();
        for (id, entry) in &mut session.runs {
            if !discovered.contains(id)
                && active_run != Some(*id)
                && expected_generations.get(id) == Some(&entry.snapshot_generation)
            {
                entry.available = false;
            }
        }
        if !new_analysis_open
            && session
                .selected_run_id
                .is_none_or(|id| session.runs.get(&id).is_none_or(|entry| !entry.available))
        {
            session.selected_run_id = session
                .runs
                .values()
                .filter(|entry| entry.available)
                .max_by_key(|entry| {
                    (
                        entry.snapshot.inputs.created_utc_ms,
                        entry.snapshot.inputs.id,
                    )
                })
                .map(|entry| entry.snapshot.inputs.id);
        }
        if error.is_none() {
            session.archived = history.archived;
            session.loaded = true;
        }
        session.error = error;
        session.loading = false;
    }

    /// Use a history read only when this run has not changed since the read was requested.
    pub fn apply_history_snapshot(
        &mut self,
        snapshot: RunSnapshot,
        expected_generation: Option<u64>,
    ) {
        let session_id = snapshot.inputs.initial_evidence.session_id;
        let run_id = snapshot.inputs.id;
        let current_generation = self
            .sessions
            .get(&session_id)
            .and_then(|session| session.runs.get(&run_id))
            .map(|entry| entry.snapshot_generation);
        if current_generation == expected_generation {
            let session = self.sessions.entry(session_id).or_default();
            if let Some(entry) = session.runs.get_mut(&run_id) {
                // Disk history is authoritative when no newer callback arrived during the read.
                // Keep editor drafts, but never import another folder's saved review history.
                entry.snapshot = snapshot;
                entry.available = true;
                entry.snapshot_generation = entry.snapshot_generation.wrapping_add(1);
            } else {
                session.runs.insert(run_id, RunEntry::new(snapshot));
            }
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
    pub fn apply_snapshot(&mut self, snapshot: RunSnapshot) {
        let session_id = snapshot.inputs.initial_evidence.session_id;
        let session = self.sessions.entry(session_id).or_default();
        let id = snapshot.inputs.id;
        if let Some(entry) = session.runs.get_mut(&id) {
            let mut updated = snapshot;
            // A concurrent saved correction can be newer than an in-flight execution snapshot.
            for correction in &entry.snapshot.corrections {
                if !updated
                    .corrections
                    .iter()
                    .any(|item| item.id == correction.id)
                {
                    updated.corrections.push(correction.clone());
                }
            }
            for mark in &entry.snapshot.operator_review.marks {
                if !updated.operator_review.marks.contains(mark) {
                    updated.operator_review.marks.push(mark.clone());
                }
            }
            for assessment in &entry.snapshot.operator_review.assessments {
                if !updated.operator_review.assessments.contains(assessment) {
                    updated.operator_review.assessments.push(assessment.clone());
                }
            }
            entry.snapshot = updated;
            entry.available = true;
            entry.snapshot_generation = entry.snapshot_generation.wrapping_add(1);
        } else {
            session.runs.insert(id, RunEntry::new(snapshot));
        }
    }
}

/// Install analysis state once in the application root so routing cannot cancel a run.
pub fn use_analysis_context() {
    let state = use_hook(|| Signal::new_in_scope(AnalysisPageState::default(), ScopeId::ROOT));
    use_context_provider(|| AnalysisContext { state });
}
