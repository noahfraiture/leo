//! Optional checklist clarification using the saved analysis preset.
use super::state::ExerciseContext;
use crate::{
    inference::{DesktopModels, InferenceGate},
    views::SettingsContext,
};
use backend::model::ModelClient;
use dioxus::prelude::*;
use std::time::Duration;
use uuid::Uuid;
#[component]
pub fn AmbiguityCheck(exercise_id: Uuid) -> Element {
    let context = use_context::<ExerciseContext>();
    let state = context.state;
    let models = use_context::<DesktopModels>();
    let settings = use_context::<SettingsContext>();
    let preset = settings.state.read().saved_preset();
    let gate = use_context::<InferenceGate>();
    let occupied = gate
        .active
        .read()
        .as_ref()
        .map(|task| task.detail.clone().unwrap_or_else(|| task.label.clone()));
    let page = state.read();
    let editor = &page.configurations[&exercise_id];
    let ready = !editor.draft.checklist.criteria.is_empty()
        && editor
            .draft
            .checklist
            .criteria
            .iter()
            .all(|c| !c.text.trim().is_empty());
    rsx! {
        section {
            class: "flex flex-wrap items-center gap-3",
            aria_label: "Checklist clarity",
            button {
                id: "exercise-check-ambiguity",
                class: "btn btn-outline btn-sm",
                disabled: !ready || editor.checking || occupied.is_some() || preset.is_none(),
                onclick: move |_| {
                    if let Some(preset) = preset {
                        request(context.clone(), exercise_id, models.clone(), preset, gate);
                    }
                },
                if editor.checking {
                    "Checking…"
                } else {
                    "Check for ambiguity"
                }
            }
            if let Some(s) = &editor.checked {
                p { role: "status", class: "text-sm", "{s}" }
            }
            if let Some(ref task) = occupied {
                small { class: "opacity-70", "Model in use: {task}" }
            }
        }
    }
}
fn request(
    mut context: ExerciseContext,
    id: Uuid,
    models: DesktopModels,
    preset: backend::runtime::ModelPreset,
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
        let result = async {
            let configuration = models.configuration(preset);
            let provider = models.connect(&configuration.model, &lease).await?;
            let client = ModelClient::new(
                &provider,
                &configuration.model.profile,
                Duration::from_secs(configuration.execution.request_timeout_seconds),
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
