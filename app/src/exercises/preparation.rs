//! Exercise-wide context and optional answers to questions on individual checkpoints.
use super::state::ExerciseContext;
use backend::exercise::{ChecklistOrder, Clarification, Criterion};
use dioxus::prelude::*;
use uuid::Uuid;
#[component]
pub fn ContextEditor(exercise_id: Uuid) -> Element {
    let ExerciseContext { mut state, .. } = use_context::<ExerciseContext>();
    let preparation = state.read().configurations[&exercise_id]
        .draft
        .preparation
        .clone();
    rsx! {
        label { class: "form-control mt-3",
            span { class: "label-text mb-1", "Scene context" }
            textarea {
                id: "exercise-context",
                class: "textarea textarea-bordered",
                rows: 3,
                placeholder: "Equipment, location and names the evaluator should understand.",
                initial_value: preparation.scene_context,
                oninput: move |event| state.write().edit(exercise_id, |draft| draft.preparation.scene_context = event.value()),
            }
        }
        label { class: "form-control mt-3",
            span { class: "label-text mb-1", "Does checklist order matter?" }
            select {
                class: "select select-bordered",
                id: "exercise-order",
                onchange: move |event| state.write().edit(exercise_id, |draft| {
                    draft.preparation.order = match event.value().as_str() {
                        "listed" => ChecklistOrder::ListedOrder,
                        "explicit" => ChecklistOrder::ExplicitOnly,
                        _ => ChecklistOrder::Unspecified,
                    };
                }),
                option {
                    value: "unspecified",
                    selected: preparation.order == ChecklistOrder::Unspecified,
                    "Flag any uncertainty about order"
                }
                option {
                    value: "listed",
                    selected: preparation.order == ChecklistOrder::ListedOrder,
                    "Every step must follow the listed order"
                }
                option {
                    value: "explicit",
                    selected: preparation.order == ChecklistOrder::ExplicitOnly,
                    "Only order explicitly required by a step"
                }
            }
        }
    }
}
/// The author can answer or dismiss questions on the checkpoint they refer to.
#[component]
pub fn CheckpointQuestions(exercise_id: Uuid, criterion: Criterion) -> Element {
    let state = use_context::<ExerciseContext>().state;
    let page = state.read();
    let questions = &page.configurations[&exercise_id]
        .draft
        .preparation
        .questions;
    rsx! {
        for question in questions.iter().filter(|q| q.criterion_id == criterion.id) {
            QuestionRow {
                key: "{question.criterion_id}-{question.question}",
                exercise_id,
                question: question.clone(),
                current_text: criterion.text.clone(),
            }
        }
    }
}
#[component]
fn QuestionRow(exercise_id: Uuid, question: Clarification, current_text: String) -> Element {
    let mut state = use_context::<ExerciseContext>().state;
    let id = question.criterion_id;
    let name = question.question.clone();
    let keep = name.clone();
    let dismiss = name.clone();
    let quote = if question.quote.is_empty() {
        &question.source_text
    } else {
        &question.quote
    };
    rsx! {
        section { class: "rounded-box bg-base-200 p-3", aria_label: "Clarification",
            blockquote { class: "border-l-2 border-base-300 pl-2 text-sm italic", "{quote}" }
            label { class: "form-control mt-2",
                span { class: "label-text font-semibold", "{question.question}" }
                textarea {
                    class: "textarea textarea-bordered",
                    rows: 2,
                    initial_value: question.answer.clone(),
                    placeholder: "Optional instructor answer",
                    oninput: move |event| state.write().edit(exercise_id, |draft| {
                        if let Some(q) = draft.preparation.questions.iter_mut().find(|q| q.criterion_id == id && q.question == name) {
                            q.answer = event.value();
                        }
                    }),
                }
            }
            if question.source_text != current_text {
                p { class: "text-sm text-warning",
                    if question.answer.trim().is_empty() {
                        "This question refers to earlier checkpoint wording."
                    } else {
                        "The checkpoint changed. Confirm that your answer still applies."
                    }
                }
                button {
                    class: "btn btn-outline btn-xs",
                    disabled: current_text.trim().is_empty(),
                    onclick: move |_| state.write().edit(exercise_id, |draft| {
                        let source = draft.checklist.criteria.iter().find(|c| c.id == id);
                        let question = draft.preparation.questions.iter_mut().find(|q| q.criterion_id == id && q.question == keep);
                        if let (Some(c), Some(q)) = (source, question) {
                            q.source_text = c.text.clone();
                            if !c.text.contains(&q.quote) {
                                q.quote.clear();
                            }
                        }
                    }),
                    "Keep with current wording"
                }
            }
            button {
                class: "btn btn-ghost btn-xs",
                onclick: move |_| state.write().edit(exercise_id, |draft| {
                    draft.preparation.questions.retain(|q| q.criterion_id != id || q.question != dismiss);
                }),
                "Dismiss question"
            }
        }
    }
}
