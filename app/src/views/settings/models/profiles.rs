use crate::views::{SettingsContext, settings::field::SettingsInput};
use backend::model::ModelProfile;
use dioxus::prelude::*;

use super::{
    edit::{edit_row, model as find_model},
    numbers::NumberField,
};

/// Models carry their estimated local memory allowance; hosted models use zero.
#[component]
pub fn Models() -> Element {
    let mut state = use_context::<SettingsContext>().state;
    let page = state.read();
    let settings = &page.draft.workflow;
    rsx! {
        div { class: "flex flex-col gap-3",
            for model in &settings.models {
                div {
                    key: "{model.id}",
                    class: "grid gap-3 rounded-lg bg-base-200/60 p-3 sm:grid-cols-2",
                    SettingsInput {
                        label: "Display name", value: model.name.clone(),
                        oninput: edit_row(state, &model.id, find_model, |m, value| m.name = value),
                    }
                    label { class: "form-control text-sm",
                        span { class: "font-medium", "Connection" }
                        select {
                            class: "select select-bordered w-full",
                            value: "{model.provider_id}",
                            onchange: edit_row(state, &model.id, find_model, |m, e: FormEvent| m.provider_id = e.value()),
                            option { value: "", selected: model.provider_id.is_empty(), "Select connection" }
                            for p in &settings.providers {
                                // Select the option when it mounts, before the native select has a value.
                                option { key: "{p.id}", value: "{p.id}", selected: p.id == model.provider_id, "{p.name}" }
                            }
                        }
                    }
                    SettingsInput {
                        label: "Model identifier", value: model.model.clone(), placeholder: "Identifier from your model server",
                        oninput: edit_row(state, &model.id, find_model, |m, value| m.model = value),
                    }
                    NumberField {
                        name: "memory",
                        model_id: model.id.clone(),
                        label: "Local memory allowance (MiB, hosted models = 0)",
                        value: Some(u64::from(model.memory_cost_mib)),
                        minimum: 0,
                        maximum: 49152,
                        onvalid: edit_row(state, &model.id, find_model, |m, value| {
                            if let Some(value) = value {
                                m.memory_cost_mib = value as u32;
                            }
                        }),
                    }
                    NumberField {
                        name: "images",
                        model_id: model.id.clone(),
                        label: "Maximum images per request",
                        value: Some(model.image_limit as u64),
                        maximum: usize::MAX as u64,
                        onvalid: edit_row(state, &model.id, find_model, |m, value| {
                            if let Some(value) = value {
                                m.image_limit = value as usize;
                            }
                        }),
                    }
                    NumberField {
                        name: "tokens",
                        model_id: model.id.clone(),
                        label: "Maximum output tokens",
                        value: model.max_output_tokens,
                        optional: true,
                        onvalid: edit_row(state, &model.id, find_model, |m, value| m.max_output_tokens = value),
                    }
                    label { class: "form-control text-sm",
                        span { class: "font-medium", "Reasoning effort (optional)" }
                        input {
                            class: "input input-bordered w-full",
                            value: model.reasoning_effort.clone().unwrap_or_default(),
                            placeholder: "e.g. low",
                            onchange: edit_row(state, &model.id, find_model, |m, e: FormEvent| {
                                let value = e.value();
                                m.reasoning_effort = (!value.trim().is_empty()).then_some(value);
                            }),
                        }
                    }
                    if let Err(error) = settings.resolve_model(&model.id) {
                        p { class: "text-warning text-sm sm:col-span-2", "{error}" }
                    }
                    button {
                        class: "btn btn-ghost btn-sm justify-self-start sm:col-span-2",
                        r#type: "button",
                        onclick: {
                            let id = model.id.clone();
                            move |_| state.write().remove_workflow_model(&id)
                        },
                        "Remove model"
                    }
                }
            }
            button {
                class: "btn btn-outline btn-sm self-start",
                r#type: "button",
                onclick: move |_| {
                    let mut page = state.write();
                    let provider_id = page
                        .draft
                        .workflow
                        .providers
                        .first()
                        .map(|p| p.id.clone())
                        .unwrap_or_default();
                    page.draft
                        .workflow
                        .models
                        .push(ModelProfile {
                            id: uuid::Uuid::new_v4().to_string(),
                            name: "New model".into(),
                            provider_id,
                            model: String::new(),
                            memory_cost_mib: 0,
                            image_limit: 16,
                            max_output_tokens: Some(6000),
                            reasoning_effort: None,
                        });
                },
                "Add model"
            }
        }
    }
}
