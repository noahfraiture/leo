use std::{collections::BTreeMap, sync::Arc};

use backend::exercise::{
    Clarification, Criterion, Demonstration, ExerciseDraft, ExerciseRevision, ExerciseStore,
    StagedDemonstration,
};
use dioxus::prelude::*;
use uuid::Uuid;

/// Root-owned drafts and durable storage, shared with the recording launch screen.
#[derive(Clone)]
pub struct ExerciseContext {
    pub state: Signal<ExercisePageState>,
    pub store: ExerciseStore,
}

/// The editable draft and the last versions saved and published for one exercise.
#[derive(Clone)]
pub struct ExerciseEditorState {
    pub draft: ExerciseDraft,
    pub saved: ExerciseDraft,
    pub staged_video: Option<StagedDemonstration>,
    pub published: Option<ExerciseRevision>,
    pub selected_checkpoint: Option<Uuid>,
    /// Thumbnail data is shared across renders while the instructor types.
    pub previews: BTreeMap<Uuid, Arc<str>>,
    pub saving: bool,
    pub importing: bool,
    pub checking: bool,
    pub checked: Option<String>,
    pub storage_error: Option<String>,
    pub error: Option<String>,
}

impl ExerciseEditorState {
    pub fn new(draft: ExerciseDraft, published: Option<ExerciseRevision>) -> Self {
        Self {
            selected_checkpoint: draft.checklist.criteria.first().map(|c| c.id),
            saved: draft.clone(),
            staged_video: None,
            draft,
            published,
            previews: BTreeMap::new(),
            saving: false,
            importing: false,
            checking: false,
            checked: None,
            storage_error: None,
            error: None,
        }
    }

    /// Incorporate the durable version without erasing typing that arrived during a save.
    pub fn finish_save(&mut self, saved: ExerciseDraft, published: Option<ExerciseRevision>) {
        if let Some(import) = &self.staged_video
            && saved
                .demonstration
                .as_ref()
                .is_some_and(|d| d.video.id == import.video.id)
        {
            self.staged_video = None;
        }
        self.draft.edit_version = saved.edit_version;
        self.saved = saved;
        if let Some(revision) = published {
            self.published = Some(revision);
        }
        self.saving = false;
    }

    /// Replacing a draft video drops its unsaved import and the ranges that belonged to it.
    pub fn replace_demonstration(&mut self, staged: Option<StagedDemonstration>) {
        self.draft.demonstration = staged.as_ref().map(|import| Demonstration {
            video: import.video.clone(),
            clips: Vec::new(),
        });
        self.staged_video = staged;
        self.error = None;
    }

    /// Open a blank checkpoint for the instructor to name, describe and illustrate.
    pub fn add_checkpoint(&mut self) {
        let id = Uuid::new_v4();
        self.draft.checklist.criteria.push(Criterion {
            id,
            text: String::new(),
            title: String::new(),
        });
        self.selected_checkpoint = Some(id);
        self.checked = None;
    }

    /// Move the identified checkpoint relative to its current position, preserving clip and question links.
    pub fn move_checkpoint(&mut self, id: Uuid, offset: isize) {
        let items = &mut self.draft.checklist.criteria;
        if let Some(index) = items.iter().position(|c| c.id == id)
            && let Some(next) = index
                .checked_add_signed(offset)
                .filter(|&next| next < items.len())
        {
            items.swap(index, next);
            self.checked = None;
        }
    }

    /// Discard only the deleted checkpoint's questions and clip ranges; images belong to the exercise.
    pub fn delete_checkpoint(&mut self, id: Uuid) {
        let criteria = &mut self.draft.checklist.criteria;
        let Some(index) = criteria.iter().position(|item| item.id == id) else {
            return;
        };
        criteria.remove(index);
        if self.selected_checkpoint == Some(id) {
            self.selected_checkpoint = criteria
                .get(index)
                .or_else(|| criteria.last())
                .map(|c| c.id);
        }
        self.draft
            .preparation
            .questions
            .retain(|q| q.criterion_id != id);
        if let Some(demo) = &mut self.draft.demonstration {
            demo.clips.retain(|c| c.criterion_id != id);
        }
        self.checked = None;
    }

    /// Reject stale model output and keep existing instructor answers when the check is repeated.
    pub fn receive_questions(&mut self, submitted: &ExerciseDraft, questions: Vec<Clarification>) {
        if self.draft.checklist != submitted.checklist
            || self.draft.preparation != submitted.preparation
        {
            self.error = Some(
                "The checklist changed during the check. Run it again for the current wording."
                    .into(),
            );
            return;
        }
        let mut added = 0;
        for question in questions {
            let existing = &mut self.draft.preparation.questions;
            match existing.iter_mut().find(|q| {
                q.criterion_id == question.criterion_id && q.question == question.question
            }) {
                Some(old)
                    if old.answer.trim().is_empty() && old.source_text != question.source_text =>
                {
                    *old = question;
                    added += 1;
                }
                Some(_) => {}
                None => {
                    existing.push(question);
                    added += 1;
                }
            }
        }
        self.checked = Some(match added {
            0 => "No new questions.".into(),
            1 => "One new question. Open its checkpoint to review it.".into(),
            n => format!("{n} new questions. Open the marked checkpoints to review them."),
        });
    }
}

#[derive(Default)]
pub struct ExercisePageState {
    pub configurations: BTreeMap<Uuid, ExerciseEditorState>,
    pub unavailable: Vec<backend::exercise::UnavailableExercise>,
    pub selected_id: Option<Uuid>,
    pub loading: bool,
    pub creating: bool,
    pub error: Option<String>,
    pub clarification_model_id: Option<String>,
}

impl ExercisePageState {
    /// Launch with an immutable publication. Only the initial choice follows the preparation screen.
    pub fn publication_for_analysis(&self, choice: Option<Uuid>) -> Option<&ExerciseRevision> {
        let publication = |id: Uuid| self.configurations.get(&id)?.published.as_ref();
        match choice {
            Some(id) => publication(id),
            None => self.selected_id.and_then(publication).or_else(|| {
                self.configurations
                    .values()
                    .find_map(|editor| editor.published.as_ref())
            }),
        }
    }

    pub fn edit_checkpoint(
        &mut self,
        exercise: Uuid,
        checkpoint: Uuid,
        update: impl FnOnce(&mut Criterion),
    ) {
        self.edit(exercise, |draft| {
            if let Some(c) = draft
                .checklist
                .criteria
                .iter_mut()
                .find(|c| c.id == checkpoint)
            {
                update(c);
            }
        });
    }

    pub fn edit(&mut self, id: Uuid, update: impl FnOnce(&mut ExerciseDraft)) {
        if let Some(editor) = self.configurations.get_mut(&id) {
            update(&mut editor.draft);
            editor.checked = None;
            editor.error = None;
        }
    }
}

/// Install exercise state above routing so background work can finish after navigation.
pub fn use_exercise_context(store: ExerciseStore) -> ExerciseContext {
    let state = use_hook(|| Signal::new_in_scope(ExercisePageState::default(), ScopeId::ROOT));
    let context = ExerciseContext { state, store };
    use_context_provider(|| context.clone());
    let loader = context.clone();
    use_hook(move || super::tasks::load(loader));
    context
}
