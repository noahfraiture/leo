use backend::exercise::{ChecklistOrder, ExerciseRevision};
use dioxus::prelude::*;

/// The operator policy used by this run, independent of later edits to the reusable exercise.
#[component]
pub fn FrozenExercise(exercise: ExerciseRevision) -> Element {
    let policy = match exercise.preparation.order {
        ChecklistOrder::Unspecified => {
            "Not specified; flag ordering ambiguity when it affects a decision"
        }
        ChecklistOrder::ListedOrder => "Every step must follow the listed order",
        ChecklistOrder::ExplicitOnly => "Only order explicitly required by a step",
    };
    rsx! {
        details { class: "rounded-box border border-base-300 p-3 text-sm",
            summary { class: "font-semibold", "Exercise saved with this run" }
            p { class: "mt-3", "Context: {exercise.preparation.scene_context}" }
            p { class: "mt-2", "Order: {policy}" }
            h4 { class: "mt-3 font-semibold", "Instructor answers saved with this exercise" }
            for question in exercise.preparation.questions.iter().filter(|q| !q.answer.trim().is_empty()) {
                div { class: "mt-2",
                    blockquote { class: "text-sm opacity-70", "{question.source_text}" }
                    p { "{question.question}" }
                    p { "{question.answer}" }
                }
            }
        }
    }
}
