//! Optional authoring assistance using the configured text-capable model.
use super::state::ExerciseContext;
use crate::{
    inference::InferenceGate,
    settings::{ResolvedSettings, WorkflowSettings},
};
use backend::model::ModelClient;
use dioxus::prelude::*;
use std::time::Duration;
use uuid::Uuid;
#[component]
pub fn AmbiguityCheck(exercise_id: Uuid) -> Element {
    let context = use_context::<ExerciseContext>();
    let mut state = context.state;
    let workflow = use_context::<ResolvedSettings>().settings.workflow;
    let gate = use_context::<InferenceGate>();
    let occupied = gate.active.read().as_ref().map(|task| task.label.clone());
    let page = state.read();
    let editor = &page.configurations[&exercise_id];
    let ready = !editor.draft.checklist.criteria.is_empty()
        && editor
            .draft
            .checklist
            .criteria
            .iter()
            .all(|c| !c.text.trim().is_empty());
    let selected = workflow
        .models
        .iter()
        .find(|model| Some(&model.id) == page.clarification_model_id.as_ref())
        .or_else(|| workflow.models.first())
        .map(|model| model.id.clone());
    let model = selected
        .as_deref()
        .ok_or_else(|| "Add a checklist review model in Settings to use this option.".to_owned())
        .and_then(|id| workflow.resolve_model(id).map_err(|e| e.to_string()));
    rsx! {
        section {
            class: "flex flex-wrap items-center gap-3",
            aria_label: "Checklist clarity",
            button {
                id: "exercise-check-ambiguity",
                class: "btn btn-outline btn-sm",
                disabled: !ready || editor.checking || occupied.is_some() || model.is_err(),
                onclick: {
                    let workflow = workflow.clone();
                    let selected = selected.clone();
                    move |_| {
                        if let Some(id) = selected.clone() {
                            request(context.clone(), exercise_id, workflow.clone(), id, gate);
                        }
                    }
                },
                if editor.checking {
                    "Checking…"
                } else {
                    "Check for ambiguity"
                }
            }
            if workflow.models.len() > 1 {
                label { class: "flex items-center gap-2 text-sm",
                    "Review model"
                    select {
                        id: "exercise-clarification-model",
                        class: "select select-bordered select-sm",
                        disabled: editor.checking,
                        onchange: move |event| state.write().clarification_model_id = Some(event.value()),
                        for model in &workflow.models {
                            option {
                                key: "{model.id}",
                                value: model.id.clone(),
                                selected: Some(&model.id) == selected.as_ref(),
                                "{model.name}"
                            }
                        }
                    }
                }
            }
            if let Some(s) = &editor.checked {
                p { role: "status", class: "text-sm", "{s}" }
            }
            if let Err(ref e) = model {
                small { class: "opacity-70", "{e}" }
            } else if let Some(ref task) = occupied {
                small { class: "opacity-70", "Model in use: {task}" }
            }
        }
    }
}
fn request(
    mut context: ExerciseContext,
    id: Uuid,
    workflow: WorkflowSettings,
    model_id: String,
    gate: InferenceGate,
) {
    let mut page = context.state.write();
    let Some(editor) = page.configurations.get_mut(&id) else {
        return;
    };
    if editor.checking {
        return;
    }
    let lease = match gate.acquire("checking checklist ambiguity") {
        Ok(lease) => lease,
        Err(error) => {
            editor.error = Some(error);
            return;
        }
    };
    let draft = editor.draft.clone();
    editor.checking = true;
    editor.error = None;
    editor.checked = None;
    drop(page);
    dioxus::dioxus_core::spawn_forever(async move {
        let _lease = lease;
        let result = async {
            let model = workflow
                .resolve_model(&model_id)
                .map_err(|e| e.to_string())?;
            let provider = workflow
                .providers
                .iter()
                .find(|p| p.id == model.provider.id)
                .ok_or("The selected provider is unavailable.")?;
            let client = ModelClient::new(
                provider,
                &model.profile,
                Duration::from_secs(workflow.execution.request_timeout_seconds),
            )
            .map_err(|e| e.to_string())?;
            backend::exercise::check_for_ambiguity(&draft, &client)
                .await
                .map(|response| response.value)
                .map_err(|error| error.to_string())
        }
        .await;
        if let Some(editor) = context.state.write().configurations.get_mut(&id) {
            editor.checking = false;
            match result {
                Ok(questions) => editor.receive_questions(&draft, questions),
                Err(error) => editor.error = Some(error),
            }
        }
    });
}
