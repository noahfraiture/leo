use dioxus::prelude::*;

use super::state::{SettingsContext, SettingsField};

/// Shows the effective data folder and lets the operator choose or clear an override.
#[component]
pub fn StorageSettingsSection() -> Element {
    let SettingsContext { mut state, store } = use_context::<SettingsContext>();
    let mut picker_generation = use_signal(|| 0_u64);
    let page = state.read();
    let custom = page.draft.data_root.as_ref();
    let directory = custom.unwrap_or(&store.default_data_root).display();
    let error = page.field_errors.get(&SettingsField::DataRoot);
    rsx! {
        section { class: "panel grid gap-3", aria_labelledby: "settings-storage-title",
            h2 { id: "settings-storage-title", "Storage" }
            div { class: "grid gap-1 text-sm",
                span { class: "font-medium", if custom.is_some() { "Selected folder" } else { "Platform default" } }
                p { class: "break-all font-mono", "{directory}" }
            }
            // Replacing the chooser clears its native selection and ignores late changes from it.
            for generation in [picker_generation()] {
                div { key: "{generation}", class: "grid gap-2",
                    label { class: "form-control text-sm",
                        span { class: "font-medium", "Choose data root" }
                        input {
                            id: "settings-data-root-picker", class: "file-input file-input-bordered w-full",
                            r#type: "file", directory: true,
                            aria_invalid: error.map(|_| "true"),
                            aria_describedby: error.map(|_| "settings-data-root-error"),
                            onchange: move |event| {
                                if picker_generation() == generation
                                    && let Some(file) = event.files().into_iter().next()
                                {
                                    state.write().draft.data_root = Some(file.path());
                                }
                            },
                        }
                    }
                    if let Some(error) = error {
                        p { id: "settings-data-root-error", class: "text-error text-sm", role: "alert", "{error}" }
                    }
                    if custom.is_some() {
                        button {
                            class: "btn btn-outline btn-sm justify-self-start", r#type: "button",
                            onclick: move |_| {
                                if picker_generation() == generation {
                                    state.write().draft.data_root = None;
                                    picker_generation.set(generation.wrapping_add(1));
                                }
                            },
                            "Clear selected folder"
                        }
                    }
                }
            }
            p { class: "text-sm opacity-70", "Existing recordings stay in their current folder." }
        }
    }
}
