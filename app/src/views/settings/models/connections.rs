use super::edit::{connection, edit_row};
use crate::views::{SettingsContext, settings::field::SettingsInput};
use backend::model::{ProviderConnection, Transport};
use dioxus::prelude::*;

/// Named provider endpoints with explicit protocol selection and masked private credentials.
#[component]
pub fn Connections() -> Element {
    let mut state = use_context::<SettingsContext>().state;
    let page = state.read();
    let providers = &page.draft.workflow.providers;
    rsx! {
        div { class: "flex flex-col gap-3",
            for provider in providers {
                div {
                    key: "{provider.id}",
                    class: "grid gap-3 rounded-lg bg-base-200/60 p-3 sm:grid-cols-2",
                    SettingsInput {
                        label: "Connection name", value: provider.name.clone(),
                        oninput: edit_row(state, &provider.id, connection, |p, value| p.name = value),
                    }
                    SettingsInput {
                        label: "Server address", value: provider.base_url.clone(), r#type: "url",
                        placeholder: "http://localhost:1234/v1",
                        oninput: edit_row(state, &provider.id, connection, |p, value| p.base_url = value),
                    }
                    label { class: "form-control text-sm",
                        span { class: "font-medium", "API format" }
                        select {
                            class: "select select-bordered w-full",
                            value: if provider.transport == Transport::Responses { "responses" } else { "chat" },
                            onchange: edit_row(state, &provider.id, connection, |p, e: FormEvent| {
                                p.transport = if e.value() == "responses" {
                                    Transport::Responses
                                } else {
                                    Transport::ChatCompletions
                                };
                            }),
                            option { value: "chat", selected: provider.transport == Transport::ChatCompletions, "Chat Completions (LM Studio / OpenRouter)" }
                            option { value: "responses", selected: provider.transport == Transport::Responses, "Responses (OpenAI)" }
                        }
                    }
                    SettingsInput {
                        id: "provider-{provider.id}-key", label: "API key (optional for local servers)",
                        r#type: "password", autocomplete: "off", value: provider.api_key.clone(),
                        oninput: edit_row(state, &provider.id, connection, |p, value| p.api_key = value),
                    }
                    if provider.snapshot().is_err() {
                        p { class: "text-warning text-sm sm:col-span-2",
                            "Enter a name and an HTTP or HTTPS base address without credentials or query parameters."
                        }
                    }
                    button {
                        class: "btn btn-ghost btn-sm justify-self-start sm:col-span-2",
                        r#type: "button",
                        onclick: {
                            let id = provider.id.clone();
                            move |_| state.write().draft.workflow.providers.retain(|p| p.id != id)
                        },
                        "Remove connection"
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
                        .providers
                        .push(ProviderConnection {
                            id: uuid::Uuid::new_v4().to_string(),
                            name: "New connection".into(),
                            base_url: "http://localhost:1234/v1".into(),
                            transport: Transport::ChatCompletions,
                            api_key: String::new(),
                        })
                },
                "Add connection"
            }
        }
    }
}
