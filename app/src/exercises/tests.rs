use backend::exercise::{
    Checklist, Criterion, ExerciseDraft, ExerciseRevision, ImageAsset, ImageMediaType,
    ReferenceAsset,
};
use uuid::Uuid;

use super::state::{ExerciseEditorState, ExercisePageState};

#[cfg(unix)]
#[test]
fn incomplete_reference_metadata_explains_why_configuration_cannot_be_saved() {
    use crate::test_support::{RenderHarness, assert_button_disabled, ready_preview};
    for missing_object in [true, false] {
        let mut draft = draft("Reference validation");
        let mut image = reference(draft.checklist.criteria[0].id);
        if missing_object {
            image.object_label.clear();
        } else {
            image.purpose.clear();
        }
        draft.references.push(image);
        let mut harness = RenderHarness::new();
        harness.exercises.selected_id = Some(draft.id);
        harness
            .exercises
            .configurations
            .insert(draft.id, ExerciseEditorState::new(draft, None));
        let html = harness.render_at(ready_preview(), "/analyze");
        assert_button_disabled(&html, "Confirm configuration", true);
        assert!(
            html.contains("each reference needs an object label, purpose, and criterion link",),
        );
        assert!(html.contains("aria-describedby=\"exercise-publication-error\""));
    }
}

#[cfg(unix)]
#[test]
fn unavailable_exercise_folders_remain_visible_alongside_healthy_editors() {
    use crate::test_support::{RenderHarness, assert_button_disabled, ready_preview};
    let draft = draft("Healthy configuration remains usable");
    let mut harness = RenderHarness::new();
    harness.exercises.selected_id = Some(draft.id);
    harness
        .exercises
        .configurations
        .insert(draft.id, ExerciseEditorState::new(draft, None));
    harness
        .exercises
        .unavailable
        .push(backend::exercise::UnavailableExercise {
            exercise_id: Uuid::new_v4(),
            directory: "/retained-exercise-folder".into(),
            source: backend::exercise::Error::Invalid("Damaged saved draft".into()),
        });

    let html = harness.render_at(ready_preview(), "/analyze");

    assert!(html.contains("Healthy configuration remains usable"));
    assert!(html.contains("Configurations needing repair"));
    assert!(html.contains("Damaged saved draft"));
    assert!(html.contains("/retained-exercise-folder"));
    assert_button_disabled(&html, "New configuration", false);
}

#[test]
fn ordinary_edits_do_not_clear_a_publication_storage_warning() {
    let draft = draft("Publication needs repair");
    let id = draft.id;
    let mut editor = ExerciseEditorState::new(draft, None);
    editor.storage_error = Some("Saved publication needs repair".into());
    let mut page = ExercisePageState {
        configurations: [(id, editor)].into(),
        ..Default::default()
    };

    page.edit(id, |draft| draft.name = "Edited draft".into());

    assert_eq!(
        page.configurations[&id].storage_error.as_deref(),
        Some("Saved publication needs repair")
    );
}

fn question_editor() -> ExerciseEditorState {
    let mut draft = draft("Question identities");
    let criterion = &draft.checklist.criteria[0];
    draft.preparation.questions = ["First answer", "Second answer"]
        .into_iter()
        .map(|answer| backend::exercise::Clarification {
            criterion_id: criterion.id,
            question: "Which case?".into(),
            source_text: criterion.text.clone(),
            answer: answer.into(),
        })
        .collect();
    ExerciseEditorState::new(draft, None)
}

#[test]
fn late_question_events_cannot_target_a_neighbor_after_removal() {
    let mut editor = question_editor();
    let removed = editor.question_ids[0];
    let remaining = editor.question_ids[1];
    assert_ne!(removed, remaining);

    editor.remove_question(removed);
    editor.remove_question(removed);
    editor.set_question_answer(removed, "Late input for removed question".into());
    assert_eq!(editor.draft.preparation.questions.len(), 1);
    assert_eq!(
        editor.draft.preparation.questions[0].answer,
        "Second answer"
    );
    editor.set_question_answer(remaining, "Updated remaining answer".into());
    assert_eq!(
        editor.draft.preparation.questions[0].answer,
        "Updated remaining answer"
    );
    assert_eq!(editor.question_ids, vec![remaining]);
}

#[test]
fn source_confirmation_targets_only_the_requested_question_row() {
    let mut editor = question_editor();
    let first = editor.question_ids[0];
    let second = editor.question_ids[1];
    let old_source = editor.draft.preparation.questions[0].source_text.clone();
    editor.draft.checklist.criteria[0].text = "New original wording".into();

    editor.confirm_question_source(second);

    assert_eq!(
        editor.draft.preparation.questions[0].source_text,
        old_source
    );
    assert_eq!(
        editor.draft.preparation.questions[1].source_text,
        "New original wording"
    );
    assert_eq!(editor.question_ids, vec![first, second]);
}

#[test]
fn saving_an_earlier_draft_does_not_restore_removed_question_identity() {
    let mut editor = question_editor();
    let submitted = editor.draft.clone();
    let removed = editor.question_ids[0];
    let remaining = editor.question_ids[1];
    editor.remove_question(removed);
    let mut saved = submitted.clone();
    saved.edit_version += 1;

    editor.finish_save(&submitted, saved, None);
    editor.set_question_answer(remaining, "Typing after save".into());

    assert_eq!(editor.question_ids, vec![remaining]);
    assert_eq!(editor.draft.preparation.questions.len(), 1);
    assert_eq!(editor.saved.preparation.questions.len(), 2);
    assert_eq!(
        editor.draft.preparation.questions[0].answer,
        "Typing after save"
    );
}

#[test]
fn assistance_additions_keep_existing_question_identity_and_allocate_each_new_row_once() {
    use backend::exercise::{
        ChecklistProposal, ProposalComment, ProposalCommentKind, ProposedCriterion, SourceRange,
    };
    let mut editor = question_editor();
    let original_ids = editor.question_ids.clone();
    for _ in 0..2 {
        let range = SourceRange {
            start: 0,
            end: editor.draft.source_checklist().source_text().len(),
        };
        let proposal = ChecklistProposal::for_draft(
            &editor.draft,
            vec![ProposedCriterion {
                text: editor.draft.checklist.criteria[0].text.clone(),
                source_ranges: vec![range.clone()],
            }],
            vec![ProposalComment {
                kind: ProposalCommentKind::Ambiguity,
                text: "Must the case be closed?".into(),
                source_ranges: vec![range],
                proposed_item: Some(0),
            }],
        )
        .unwrap();
        editor.receive_proposal(proposal).unwrap();
    }

    assert_eq!(&editor.question_ids[..2], original_ids.as_slice());
    assert_eq!(editor.question_ids.len(), 3);
    assert_eq!(editor.draft.preparation.questions.len(), 3);
    assert!(!original_ids.contains(&editor.question_ids[2]));
}

fn draft(name: &str) -> ExerciseDraft {
    ExerciseDraft {
        schema_version: 1,
        id: Uuid::new_v4(),
        name: name.into(),
        edit_version: 1,
        checklist: Checklist {
            format_version: "operator-text-v1".into(),
            criteria: vec![Criterion {
                id: Uuid::new_v4(),
                text: "Place the item in the case.".into(),
            }],
        },
        references: Vec::new(),
        preparation: Default::default(),
    }
}

fn publication(draft: &ExerciseDraft) -> ExerciseRevision {
    ExerciseRevision {
        schema_version: 1,
        id: Uuid::new_v4(),
        exercise_id: draft.id,
        edit_version: draft.edit_version,
        name: draft.name.clone(),
        checklist: draft.checklist.clone(),
        references: draft.references.clone(),
        preparation: draft.preparation.clone(),
    }
}

fn reference(criterion_id: Uuid) -> ReferenceAsset {
    ReferenceAsset {
        image: ImageAsset {
            id: Uuid::new_v4(),
            sha256: "fixture".into(),
            byte_length: 0,
            media_type: ImageMediaType::Png,
            width: 2,
            height: 3,
            orientation: 1,
        },
        object_label: "Case".into(),
        state_label: "Open".into(),
        purpose: "Identify case".into(),
        criterion_ids: vec![criterion_id],
    }
}

#[test]
fn save_completion_preserves_newer_editor_typing() {
    let submitted = draft("Original");
    let mut editor = ExerciseEditorState::new(submitted.clone(), None);
    editor.draft.name = "Typed while saving".into();
    let mut saved = submitted.clone();
    saved.edit_version += 1;
    editor.finish_save(&submitted, saved.clone(), Some(publication(&saved)));
    assert_eq!(editor.draft.name, "Typed while saving");
    assert_eq!(editor.draft.edit_version, saved.edit_version);
    assert_eq!(editor.saved.name, "Original");
}

#[test]
fn unsaved_changes_cannot_be_used_as_published_analysis_inputs() {
    let draft = draft("Example");
    let id = draft.id;
    let mut page = ExercisePageState {
        selected_id: Some(id),
        ..Default::default()
    };
    page.configurations.insert(
        id,
        ExerciseEditorState::new(draft.clone(), Some(publication(&draft))),
    );
    assert!(page.selected_revision().is_some());
    page.edit(id, |draft| {
        draft.checklist.criteria[0].text = "New instruction".into()
    });
    assert!(page.selected_revision().is_none());
}

#[test]
fn import_completion_targets_its_original_exercise_after_selection_changes() {
    let original = draft("Original");
    let selected = draft("Selected later");
    let original_id = original.id;
    let selected_id = selected.id;
    let reference = reference(original.checklist.criteria[0].id);
    let mut page = ExercisePageState {
        selected_id: Some(selected_id),
        ..Default::default()
    };
    page.configurations
        .insert(original_id, ExerciseEditorState::new(original, None));
    page.configurations
        .insert(selected_id, ExerciseEditorState::new(selected, None));
    page.finish_import(original_id, reference, "fixture-preview".into());
    assert_eq!(page.configurations[&original_id].draft.references.len(), 1);
    assert!(
        page.configurations[&selected_id]
            .draft
            .references
            .is_empty()
    );
    assert_eq!(page.selected_id, Some(selected_id));
}

#[test]
fn explicit_step_deletion_clears_only_its_reference_links() {
    let mut draft = draft("Example");
    let first = draft.checklist.criteria[0].id;
    let second = Uuid::new_v4();
    draft.checklist.criteria.push(Criterion {
        id: second,
        text: "Close case".into(),
    });
    let mut reference = reference(first);
    reference.criterion_ids.push(second);
    draft.references.push(reference);
    let id = draft.id;
    let mut page = ExercisePageState::default();
    page.configurations
        .insert(id, ExerciseEditorState::new(draft, None));
    page.delete_criterion(id, first);
    let updated = &page.configurations[&id].draft;
    assert_eq!(updated.references[0].criterion_ids, vec![second]);
    assert_eq!(updated.checklist.criteria[0].id, second);
}

#[test]
fn removing_a_reference_releases_only_its_runtime_preview() {
    let mut draft = draft("Reference removal");
    let removed = reference(draft.checklist.criteria[0].id);
    let remaining = reference(draft.checklist.criteria[0].id);
    let removed_id = removed.image.id;
    let remaining_id = remaining.image.id;
    draft.references = vec![removed, remaining.clone()];
    let exercise_id = draft.id;
    let mut editor = ExerciseEditorState::new(draft.clone(), None);
    editor.previews = [
        (removed_id, "removed thumbnail".into()),
        (remaining_id, "remaining thumbnail".into()),
    ]
    .into();
    let mut page = ExercisePageState {
        configurations: [(exercise_id, editor)].into(),
        ..Default::default()
    };

    page.remove_reference(exercise_id, removed_id);
    page.remove_reference(exercise_id, removed_id);

    let editor = &page.configurations[&exercise_id];
    assert_eq!(editor.draft.references, vec![remaining]);
    assert_eq!(
        editor.previews,
        [(remaining_id, "remaining thumbnail".into())].into()
    );
    assert_eq!(
        editor.saved, draft,
        "removal must not rewrite the saved snapshot"
    );
}
