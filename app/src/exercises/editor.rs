use super::{
    checklist::CheckpointEditor, demonstration::DemonstrationPanel, references::ReferenceLibrary,
    state::ExerciseContext, tasks,
};
use crate::analysis::{AnalysisContext, AnalysisTab};
use dioxus::prelude::*;
use uuid::Uuid;

/// Select an exercise and edit its checkpoint requirements and instructional material.
#[component]
pub fn ExerciseEditor() -> Element {
    let context = use_context::<ExerciseContext>();
    let mut state = context.state;
    let operator = use_context::<Signal<crate::operator::OperatorState>>();
    let (choices, selected_id, loading, creating, error) = {
        let page = state.read();
        (
            page.configurations
                .values()
                .map(|editor| (editor.draft.id, editor.draft.name.clone()))
                .collect::<Vec<_>>(),
            page.selected_id,
            page.loading,
            page.creating,
            page.error.clone(),
        )
    };
    let creator = context.clone();
    let unavailable = state
        .read()
        .unavailable
        .iter()
        .map(|issue| (issue.directory.clone(), issue.to_string()))
        .collect::<Vec<_>>();
    rsx! {
        section {
            class: "flex min-w-0 flex-col gap-4",
            aria_label: "Exercise library",
            header { class: "flex flex-wrap items-end justify-between gap-x-6 gap-y-3",
                div { class: "min-w-0 flex-1",
                    for id in selected_id {
                        ExerciseTitle { key: "{id}", exercise_id: id }
                    }
                    if selected_id.is_none() {
                        h1 { class: "font-serif text-4xl leading-tight tracking-tight", "Exercise preparation" }
                    }
                }
                div { class: "flex flex-wrap items-end gap-2",
                    label { class: "grid min-w-40 gap-1",
                        span { class: "text-xs font-semibold opacity-75", "Exercise library" }
                        select {
                            id: "exercise-selector",
                            class: "select select-bordered select-sm w-full max-w-xs",
                            value: selected_id.map(|id| id.to_string()).unwrap_or_default(),
                            disabled: loading,
                            onchange: move |event| {
                                state.write().selected_id = Uuid::parse_str(&event.value()).ok();
                            },
                            if choices.is_empty() {
                                option { value: "", "Create your first exercise" }
                            }
                            for (id, name) in choices {
                                option {
                                    key: "{id}",
                                    value: "{id}",
                                    selected: selected_id == Some(id),
                                    "{name}"
                                }
                            }
                        }
                    }
                    button {
                        id: "exercise-create",
                        class: "btn btn-outline btn-sm",
                        disabled: loading || creating,
                        onclick: move |_| tasks::create(creator.clone()),
                        if creating {
                            "Creating..."
                        } else {
                            "New exercise"
                        }
                    }
                }
            }
            if let Some(error) = error {
                p { class: "alert alert-error", role: "alert", "{error}" }
            }
            if !unavailable.is_empty() {
                section {
                    class: "rounded-box border border-warning p-3 text-sm",
                    aria_label: "Configurations needing repair",
                    h3 { class: "font-semibold", "Configurations needing repair" }
                    p { class: "mt-1",
                        "Other saved configurations remain available. Damaged files have been kept for repair."
                    }
                    for (directory, error) in unavailable {
                        div { key: "{directory.display()}", class: "mt-3",
                            p { "{error}" }
                            p { class: "break-all opacity-70", "{directory.display()}" }
                            button {
                                class: "btn btn-outline btn-sm mt-2",
                                r#type: "button",
                                onclick: move |_| crate::operator::spawn_open_folder(operator, directory.clone()),
                                "Open configuration folder"
                            }
                        }
                    }
                }
            }
            if loading {
                p { role: "status", "Loading exercises..." }
            }
            // A keyed iteration remounts native input values and pending clip state on selection.
            for exercise_id in selected_id {
                ConfigurationBody { key: "{exercise_id}", exercise_id }
            }
            if selected_id.is_none() && !loading {
                p { class: "text-sm opacity-70",
                    "Create an exercise to describe the checkpoints and choose a demonstration."
                }
            }
        }
    }
}

/// Keep the editable name with the title and give new exercises immediate access to it.
#[component]
fn ExerciseTitle(exercise_id: Uuid) -> Element {
    let mut state = use_context::<ExerciseContext>().state;
    let page = state.read();
    let editor = &page.configurations[&exercise_id];
    let name = editor.draft.name.as_str();
    let title = if name.trim().is_empty() {
        "Untitled exercise"
    } else {
        name
    };
    let initially_untitled = use_hook(|| name == "New exercise" && editor.published.is_none());
    rsx! {
        p { class: "mb-1 text-xs font-semibold uppercase tracking-widest opacity-70", "Exercise preparation" }
        h1 { class: "break-words font-serif text-4xl leading-tight tracking-tight", "{title}" }
        details { class: "mt-1 text-sm", open: initially_untitled,
            summary { class: "w-fit cursor-pointer underline underline-offset-2", "Rename exercise" }
            label { class: "mt-2 grid max-w-lg gap-1",
                span { class: "font-semibold", "Exercise name" }
                input {
                    id: "exercise-name",
                    class: "input input-bordered w-full",
                    initial_value: name.to_owned(),
                    oninput: move |event| state.write().edit(exercise_id, |draft| draft.name = event.value()),
                }
            }
        }
    }
}

#[component]
fn ConfigurationBody(exercise_id: Uuid) -> Element {
    let context = use_context::<ExerciseContext>();
    let state = context.state;
    let mut analysis = use_context::<AnalysisContext>().state;
    let page = state.read();
    let editor = &page.configurations[&exercise_id];
    let dirty = editor.saved != editor.draft;
    let published = editor
        .published
        .as_ref()
        .is_some_and(|revision| revision.edit_version == editor.saved.edit_version);
    let busy = editor.saving || editor.importing;
    let validation = editor
        .draft
        .validate_for_publication()
        .err()
        .map(|e| e.to_string());
    let saver = context.clone();
    rsx! {
        if let Some(error) = &editor.storage_error {
            p {
                class: "alert alert-warning whitespace-pre-wrap",
                role: "alert",
                "{error}"
            }
        }
        div { class: "grid items-start gap-4 min-[851px]:grid-cols-[minmax(0,1.32fr)_minmax(320px,0.95fr)]",
            DemonstrationPanel { exercise_id, selected: editor.selected_checkpoint }
            CheckpointEditor { exercise_id }
        }
        ReferenceLibrary { exercise_id }
        details { class: "rounded-xl border border-base-300 bg-base-100 p-4",
            summary { class: "cursor-pointer font-semibold", "Scene and checkpoint order" }
            super::preparation::ContextEditor { exercise_id }
        }
        super::ambiguity::AmbiguityCheck { exercise_id }
        if let Some(error) = &editor.error {
            p { class: "alert alert-error", role: "alert", "{error}" }
        }
        if let Some(reason) = &validation {
            p {
                id: "exercise-publication-error",
                class: "text-sm text-base-content/70",
                role: "status",
                "{reason}"
            }
        }
        footer { class: "flex flex-wrap items-center gap-3 border-t border-base-300 pt-3",
            p { class: "mr-auto text-sm", role: "status",
                if busy {
                    "Saving or importing…"
                } else if dirty {
                    "Unsaved changes."
                } else if published {
                    "Exercise ready for analysis."
                } else {
                    "Draft saved."
                }
                if let Some(revision) = &editor.published {
                    span { class: "ml-2 opacity-75", "Published revision {revision.edit_version}" }
                }
            }
            button {
                id: "exercise-save-draft",
                class: "btn btn-ghost btn-sm",
                disabled: busy || !dirty,
                onclick: move |_| tasks::save(saver.clone(), exercise_id, false),
                "Save draft"
            }
            button {
                id: "exercise-publish",
                class: "btn btn-primary btn-sm",
                disabled: busy || validation.is_some() || (!dirty && published),
                aria_describedby: validation.as_ref().map(|_| "exercise-publication-error"),
                onclick: move |_| tasks::save(context.clone(), exercise_id, true),
                "Save exercise"
            }
            button {
                id: "exercise-open-recordings",
                class: "btn btn-outline btn-sm",
                onclick: move |_| analysis.write().tab = AnalysisTab::Recordings,
                "Open recordings"
            }
        }
    }
}
