//! Checkpoint selection and authoring on the exercise preparation screen.
use backend::exercise::Criterion;
use dioxus::prelude::*;
use uuid::Uuid;

use super::{clips::CheckpointClips, preparation::CheckpointQuestions, state::ExerciseContext};

/// Compact list with a single editor for the selected checkpoint.
#[component]
pub fn CheckpointEditor(exercise_id: Uuid) -> Element {
    let mut state = use_context::<ExerciseContext>().state;
    let page = state.read();
    let editor = &page.configurations[&exercise_id];
    let criteria = &editor.draft.checklist.criteria;
    let selected = editor.selected_checkpoint;
    rsx! {
        section { class: "min-w-0 rounded-xl border border-base-300 bg-base-100 p-4 sm:p-5", aria_label: "Checkpoints",
            div { class: "flex items-center justify-between gap-2",
                h2 { class: "font-serif text-2xl leading-tight tracking-tight", "Checkpoints" }
                button { id: "checkpoint-add", class: "btn btn-outline btn-sm",
                    onclick: move |_| state.write().configurations.get_mut(&exercise_id).unwrap().add_checkpoint(),
                    "Add checkpoint"
                }
            }
            if criteria.is_empty() {
                p { class: "my-3 text-sm opacity-70", "Add the first observable requirement for this exercise." }
            }
            ol { class: "my-3 flex flex-col gap-1",
                for (position, item) in criteria.iter().enumerate() {
                    CheckpointRow { key: "{item.id}", exercise_id, position, criterion: item.clone(), selected: selected == Some(item.id),
                        has_questions: editor.draft.preparation.questions.iter().any(|q| q.criterion_id == item.id) }
                }
            }
            for (position, item) in criteria.iter().enumerate().filter(|(_, item)| Some(item.id) == selected) {
                CheckpointFields { key: "{item.id}", exercise_id, criterion: item.clone(), position, count: criteria.len() }
            }
        }
    }
}

#[component]
fn CheckpointRow(
    exercise_id: Uuid,
    position: usize,
    criterion: Criterion,
    selected: bool,
    has_questions: bool,
) -> Element {
    let mut state = use_context::<ExerciseContext>().state;
    let id = criterion.id;
    let title = match criterion.display_title() {
        "" => "New checkpoint",
        title => title,
    };
    rsx! {
        li {
            button { r#type: "button", class: "flex w-full items-center gap-3 rounded-md border px-3 py-2.5 text-left hover:bg-base-200",
                class: if selected { "border-primary/70 bg-base-200 ring-1 ring-primary/70" } else { "border-transparent border-b-base-300" },
                "data-checkpoint": "{id}", aria_pressed: selected,
                onclick: move |_| { state.write().configurations.get_mut(&exercise_id).unwrap().selected_checkpoint = Some(id); },
                span { class: "font-mono text-xs opacity-65", "{position+1:02}" }
                span { class: "min-w-0 flex-1 break-words",
                    b { "{title}" }
                    if criterion.text.is_empty() { small { class: "block opacity-70", "Add an observable requirement" } }
                    else if !criterion.title.is_empty() { small { class: "block opacity-70", "{criterion.text}" } }
                }
                if has_questions { span { class: "badge badge-outline badge-sm", "Clarification" } }
            }
        }
    }
}

#[component]
fn CheckpointFields(
    exercise_id: Uuid,
    criterion: Criterion,
    position: usize,
    count: usize,
) -> Element {
    let mut state = use_context::<ExerciseContext>().state;
    let mut confirming = use_signal(|| false);
    let id = criterion.id;
    rsx! {
        div { class: "grid gap-3 border-t border-base-300 pt-3",
            label { class: "grid gap-1", span { class: "text-sm font-semibold", "Checkpoint name (optional)" }
                input { id: "checkpoint-name", class: "input input-bordered w-full", initial_value: criterion.title.clone(),
                    placeholder: "e.g. Close the cover",
                    oninput: move |event| state.write().edit_checkpoint(exercise_id, id, |c| c.title = event.value()) }
            }
            label { class: "grid gap-1", span { class: "text-sm font-semibold", "What counts as met?" }
                textarea { id: "checkpoint-rule", class: "textarea textarea-bordered w-full", rows: 2,
                    initial_value: criterion.text.clone(), aria_label: "Requirement for checkpoint {position+1}",
                    oninput: move |event| state.write().edit_checkpoint(exercise_id, id, |c| c.text = event.value()) }
            }
            CheckpointClips { exercise_id, criterion: id }
            CheckpointQuestions { exercise_id, criterion: criterion.clone() }
            div { class: "flex flex-wrap items-center gap-2",
                for (offset, label, disabled) in [(-1, "Move up", position == 0), (1, "Move down", position + 1 == count)] {
                    button { class: "btn btn-ghost btn-xs", disabled,
                        onclick: move |_| state.write().configurations.get_mut(&exercise_id).unwrap().move_checkpoint(id, offset),
                        "{label}"
                    }
                }
                if confirming() {
                    span { class: "text-sm", "Remove this checkpoint and its clip ranges?" }
                    button { class: "btn btn-error btn-xs",
                        onclick: move |_| state.write().configurations.get_mut(&exercise_id).unwrap().delete_checkpoint(id), "Remove checkpoint" }
                    button { class: "btn btn-ghost btn-xs", onclick: move |_| confirming.set(false), "Cancel" }
                } else {
                    button { class: "btn btn-ghost btn-xs text-error", onclick: move |_| confirming.set(true), "Remove checkpoint" }
                }
            }
        }
    }
}
