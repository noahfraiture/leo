use super::edit::{edit_row, model_set};
use crate::views::{SettingsContext, settings::field::SettingsInput};
use backend::model::ModelSet;
use dioxus::prelude::*;

/// Preserves editable model sets from earlier workflows without applying their roles to Analyze.
#[component]
pub fn ModelSets() -> Element {
    let mut state = use_context::<SettingsContext>().state;
    let page = state.read();
    let settings = &page.draft.workflow;
    rsx! {
        div { class: "flex flex-col gap-3",
            p { class: "text-sm opacity-70",
                "Earlier workflows used separate reader, reviewer and checklist roles. Choose a model directly in Analyze."
            }
            for set in &settings.model_sets {
                div {
                    key: "{set.id}",
                    class: "grid gap-3 rounded-lg bg-base-200/60 p-3 sm:grid-cols-2",
                    SettingsInput {
                        label: "Set name", value: set.name.clone(),
                        oninput: edit_row(state, &set.id, model_set, |s, value| s.name = value),
                    }
                    fieldset {
                        legend { class: "font-medium", "Independent readers" }
                        for model in &settings.models {
                            label { key: "{model.id}", class: "flex items-center gap-2 py-1",
                                input {
                                    r#type: "checkbox",
                                    class: "checkbox checkbox-sm",
                                    checked: set.reader_ids.contains(&model.id),
                                    onchange: {
                                        let id = model.id.clone();
                                        let set_id = set.id.clone();
                                        move |event| {
                                            let mut page = state.write();
                                            if !page.draft.workflow.models.iter().any(|m| m.id == id) {
                                                return;
                                            }
                                            if let Some(set) = model_set(&mut page.draft.workflow, &set_id) {
                                                set.reader_ids.retain(|r| r != &id);
                                                if event.checked() {
                                                    set.reader_ids.push(id.clone());
                                                }
                                            }
                                        }
                                    },
                                }
                                "{model.name}"
                            }
                        }
                    }
                    label { class: "form-control text-sm",
                        span { class: "font-medium", "Visual reviewer" }
                        select {
                            class: "select select-bordered w-full",
                            value: "{set.reviewer_id}",
                            onchange: edit_row(state, &set.id, model_set, |s, e: FormEvent| s.reviewer_id = e.value()),
                            option { value: "", selected: set.reviewer_id.is_empty(), "Select reviewer" }
                            for model in &settings.models {
                                option { key: "{model.id}", value: "{model.id}", selected: model.id == set.reviewer_id, "{model.name}" }
                            }
                        }
                    }
                    label { class: "form-control text-sm",
                        span { class: "font-medium", "Checklist assistant" }
                        select {
                            class: "select select-bordered w-full",
                            value: "{set.formatter_id}",
                            onchange: edit_row(state, &set.id, model_set, |s, e: FormEvent| s.formatter_id = e.value()),
                            option { value: "", selected: set.formatter_id.is_empty(), "Select checklist model" }
                            for model in &settings.models {
                                option { key: "{model.id}", value: "{model.id}", selected: model.id == set.formatter_id, "{model.name}" }
                            }
                        }
                    }
                    if let Err(error) = settings.resolve(&set.id) {
                        p { class: "text-warning text-sm sm:col-span-2", "{error}" }
                    }
                    button {
                        class: "btn btn-ghost btn-sm justify-self-start sm:col-span-2",
                        r#type: "button",
                        onclick: {
                            let id = set.id.clone();
                            move |_| state.write().draft.workflow.model_sets.retain(|s| s.id != id)
                        },
                        "Remove set"
                    }
                }
            }
            button {
                class: "btn btn-outline btn-sm self-start",
                r#type: "button",
                onclick: move |_| {
                    state
                        .write()
                        .draft
                        .workflow
                        .model_sets
                        .push(ModelSet {
                            id: uuid::Uuid::new_v4().to_string(),
                            name: "New model set".into(),
                            reader_ids: vec![],
                            reviewer_id: String::new(),
                            formatter_id: String::new(),
                        })
                },
                "Add model set"
            }
        }
    }
}
