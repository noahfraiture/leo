use backend::runtime::ModelPreset;
use dioxus::prelude::*;

use super::state::SettingsContext;

/// Sets the local model size for checklist preparation and new recording analyses.
#[component]
pub fn AnalysisPresetSection() -> Element {
    let mut state = use_context::<SettingsContext>().state;
    let selected = state.read().draft.workflow.preset;
    rsx! {
        section { class: "panel", aria_labelledby: "settings-preset-title",
            h2 { id: "settings-preset-title", "Analysis preset" }
            p { class: "mt-1 text-sm opacity-70",
                "The first checklist check or recording analysis downloads the selected model. It then works offline on this computer."
            }
            div {
                class: "mt-3 grid gap-3 sm:grid-cols-2", role: "radiogroup",
                aria_labelledby: "settings-preset-title",
                for preset in ModelPreset::ALL {
                    label {
                        key: "{preset.id()}",
                        class: "flex cursor-pointer items-start gap-3 rounded-lg border border-base-300 p-3 has-checked:border-primary",
                        input {
                            id: "settings-preset-{preset.id()}", class: "radio radio-primary radio-sm mt-0.5",
                            r#type: "radio", name: "analysis-preset", value: preset.id(),
                            checked: preset == selected,
                            onchange: move |_| state.write().draft.workflow.preset = preset,
                        }
                        span { class: "grid gap-1 text-sm",
                            strong { "{preset.label()}" }
                            span { match preset {
                                ModelPreset::Standard => "For everyday exercise preparation and student reviews.",
                                ModelPreset::FastPreview => "For demos, testing or computers with less memory.",
                            } }
                            span { class: "opacity-70",
                                "{preset.download_bytes() as f64 / 1_000_000_000.0:.1} GB download · about {preset.memory_mib().div_ceil(1024)} GiB of working memory"
                            }
                        }
                    }
                }
            }
        }
    }
}
