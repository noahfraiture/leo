use super::labels::count_label;
use crate::{
    analysis::{self, AnalysisContext, AnalysisTab},
    exercises::ExerciseContext,
    inference::InferenceGate,
    operator::{OperatorState, SessionRunState},
    settings::ResolvedSettings,
};
use dioxus::prelude::*;
use uuid::Uuid;

/// New runs freeze the selected saved exercise and selected model, preserving previous results.
#[component]
pub fn RunSetup(session_id: Uuid) -> Element {
    let context = use_context::<AnalysisContext>();
    let mut state = context.state;
    let exercises = use_context::<ExerciseContext>();
    let exercise_state = exercises.state;
    let operator = use_context::<Signal<OperatorState>>();
    let settings = use_context::<ResolvedSettings>();
    let gate = use_context::<InferenceGate>();
    let recording = !matches!(operator.read().session, SessionRunState::Idle);
    let history_loading = state
        .read()
        .sessions
        .get(&session_id)
        .is_some_and(|session| session.loading);
    let active = gate
        .active
        .read()
        .as_ref()
        .map(|activity| activity.label.clone());
    let selected_model = state.read().model_profile_id.clone().or_else(|| {
        settings
            .settings
            .workflow
            .models
            .first()
            .map(|model| model.id.clone())
    });
    let resolved = selected_model
        .as_ref()
        .ok_or_else(|| "Add an analysis model in Settings and restart Leo.".to_string())
        .and_then(|id| {
            settings
                .settings
                .workflow
                .resolve_model(id)
                .map_err(|error| error.to_string())
        });
    let library = exercise_state.read();
    let revision = library.publication_for_analysis(state.read().exercise_id);
    let selected_exercise = revision.map(|r| r.exercise_id);
    let mut exercise_choices = library
        .configurations
        .values()
        .filter_map(|editor| editor.published.as_ref())
        .map(|r| (r.exercise_id, r.name.clone()))
        .collect::<Vec<_>>();
    exercise_choices.sort_by(|a, b| a.1.cmp(&b.1));
    let model_choices = settings
        .settings
        .workflow
        .models
        .iter()
        .map(|model| (model.id.clone(), model.name.clone()))
        .collect::<Vec<_>>();
    let disabled =
        history_loading || recording || active.is_some() || revision.is_none() || resolved.is_err();
    let summary = revision.map(|exercise| {
        (
            exercise.edit_version,
            count_label(exercise.checklist.criteria.len(), "checkpoint"),
            count_label(
                exercise.demonstration.as_ref().map_or(0, |d| d.clips.len()),
                "sequence clip",
            ),
            count_label(exercise.references.len(), "object image"),
        )
    });
    rsx! {
        section {
            class: "w-full max-w-3xl rounded-box border border-base-300 bg-base-100 p-5",
            aria_label: "Start an analysis run",
            h2 { "Start an analysis" }
            div { class: "mt-3 grid gap-3 md:grid-cols-2",
                label { class: "form-control",
                    span { class: "label-text mb-1", "Published exercise" }
                    select {
                        id: "analysis-exercise",
                        class: "select select-bordered w-full",
                        value: selected_exercise.map(|id| id.to_string()).unwrap_or_default(),
                        onchange: move |event| {
                            state.write().exercise_id = Uuid::parse_str(&event.value()).ok();
                        },
                        if exercise_choices.is_empty() {
                            option { value: "", "Publish an exercise first" }
                        }
                        for (id, name) in exercise_choices {
                            option {
                                key: "{id}",
                                value: "{id}",
                                selected: selected_exercise == Some(id),
                                "{name}"
                            }
                        }
                    }
                }
                label { class: "form-control",
                    span { class: "label-text mb-1", "Analysis model" }
                    select {
                        id: "analysis-model",
                        class: "select select-bordered w-full",
                        value: selected_model.clone().unwrap_or_default(),
                        onchange: move |event| state.write().model_profile_id = Some(event.value()),
                        if model_choices.is_empty() {
                            option { value: "", "Configure a model in Settings" }
                        }
                        for (id, name) in model_choices {
                            option {
                                key: "{id}",
                                value: "{id}",
                                selected: selected_model.as_ref() == Some(&id),
                                "{name}"
                            }
                        }
                    }
                }
            }
            if let Some((version, checkpoints, clips, photos)) = summary {
                p { class: "my-3 text-sm opacity-70",
                    "Published revision {version} · {checkpoints}"
                }
                div { class: "mb-3 text-sm",
                    span { class: "font-medium", "Instructor examples" }
                    span { class: "ml-2", "{clips} · {photos}" }
                }
            }
            if let Err(ref error) = resolved {
                p { class: "mt-3 text-sm text-warning", "{error}" }
            }
            if revision.is_none() {
                p { class: "mt-3 text-sm",
                    "Publish an exercise in the editor to use it for analysis."
                }
                button {
                    class: "btn btn-ghost btn-sm",
                    onclick: move |_| state.write().tab = AnalysisTab::Configure,
                    "Open exercise editor"
                }
            }
            if recording {
                p { class: "alert alert-warning mt-3",
                    "Analysis is unavailable while recording is active."
                }
            }
            if let Some(active) = active {
                p { class: "mt-3 text-sm", role: "status", "Model task in progress: {active}" }
            }
            button {
                id: "analysis-start",
                class: "btn btn-primary mt-3",
                disabled,
                onclick: move |_| {
                    analysis::start(
                        context,
                        operator,
                        exercises.clone(),
                        settings.clone(),
                        gate,
                        session_id,
                    );
                },
                "Start analysis"
            }
        }
    }
}
