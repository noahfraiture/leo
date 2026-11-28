use super::state::{ExerciseEditorState, ExercisePageState};
use backend::exercise::{Clarification, ExerciseDraft, ExerciseStore};

fn saved_editor() -> (tempfile::TempDir, ExerciseStore, ExerciseEditorState) {
    let root = tempfile::tempdir().unwrap();
    let store = ExerciseStore::new(root.path());
    let mut editor = ExerciseEditorState::new(store.create_draft("Prepare sample").unwrap(), None);
    editor.add_checkpoint();
    editor.draft.checklist.criteria[0].text = "Place the sample in the marked case.".into();
    let draft = store.save_draft(&editor.draft).unwrap();
    let published = store.publish_revision(&draft).unwrap();
    (
        root,
        store,
        ExerciseEditorState::new(draft, Some(published)),
    )
}

fn question(d: &ExerciseDraft) -> Clarification {
    let c = &d.checklist.criteria[0];
    Clarification {
        criterion_id: c.id,
        source_text: c.text.clone(),
        quote: "the marked case".into(),
        question: "Which case?".into(),
        answer: String::new(),
    }
}

#[test]
fn delayed_ambiguity_check_does_not_attach_old_questions_to_an_edited_checkpoint() {
    let (_dir, _store, mut editor) = saved_editor();
    let before = editor.draft.clone();
    editor.draft.checklist.criteria[0].text = "Close the lid.".into();
    editor.receive_questions(&before, vec![question(&before)]);
    assert!(editor.draft.preparation.questions.is_empty());
    assert!(editor.error.is_some());
}

#[test]
fn repeating_an_ambiguity_check_preserves_the_instructor_answer() {
    let (_dir, _store, mut editor) = saved_editor();
    let before = editor.draft.clone();
    let q = question(&before);
    editor.receive_questions(&before, vec![q.clone()]);
    editor.draft.preparation.questions[0].answer = "The yellow case.".into();
    let answered = editor.draft.clone();
    editor.receive_questions(&answered, vec![q]);
    assert_eq!(editor.draft, answered);
    assert_eq!(editor.draft.checklist, before.checklist);
}

#[test]
fn only_current_instructor_answers_become_grading_instructions() {
    let (_dir, _store, editor) = saved_editor();
    let mut draft = editor.draft;
    draft.preparation.questions.push(question(&draft));
    let answer_count = |d: &ExerciseDraft| d.preparation.answered_questions(&d.checklist).count();
    assert_eq!(answer_count(&draft), 0);
    assert!(draft.validate_for_publication().is_ok());
    draft.preparation.questions[0].answer = "The yellow case.".into();
    assert_eq!(answer_count(&draft), 1);
    draft.checklist.criteria[0].text = "Use the blue case.".into();
    assert_eq!(answer_count(&draft), 0);
    assert!(draft.validate().is_ok());
    assert!(draft.validate_for_publication().is_err());
    draft.preparation.questions[0].answer.clear();
    assert!(draft.validate_for_publication().is_ok());
}

#[test]
fn asynchronous_draft_save_keeps_newer_typing_and_the_previous_publication() {
    let (_dir, store, mut editor) = saved_editor();
    let publication = editor.published.clone();
    editor.draft.name = "Changed".into();
    let saved = store.save_draft(&editor.draft).unwrap();
    editor.draft.name = "Still typing".into();
    editor.finish_save(saved.clone(), None);
    assert_eq!(editor.draft.name, "Still typing");
    assert_eq!(editor.draft.edit_version, saved.edit_version);
    assert_eq!(editor.published, publication);
}

#[test]
fn launch_uses_the_chosen_publication_while_another_exercise_is_being_edited() {
    let (_dir, _store, mut first) = saved_editor();
    let (_other_dir, _other_store, mut second) = saved_editor();
    let first_id = first.draft.id;
    let second_id = second.draft.id;
    first.draft.name = "Unpublished edits".into();
    second.draft.checklist.criteria.clear();
    let mut page = ExercisePageState {
        selected_id: Some(first_id),
        configurations: [(first_id, first), (second_id, second)].into(),
        ..Default::default()
    };
    let for_analysis = |page: &ExercisePageState, choice| {
        page.publication_for_analysis(choice)
            .map(|revision| revision.exercise_id)
    };
    assert_eq!(for_analysis(&page, None), Some(first_id));
    assert_eq!(for_analysis(&page, Some(second_id)), Some(second_id));
    page.configurations.get_mut(&first_id).unwrap().published = None;
    assert_eq!(for_analysis(&page, None), Some(second_id));
    assert_eq!(for_analysis(&page, Some(first_id)), None);
}
