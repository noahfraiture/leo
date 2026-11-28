use dioxus::prelude::*;

use super::state::SettingsContext;
use crate::settings::LogLevel;

const LEVELS: [LogLevel; 5] = [
    LogLevel::Error,
    LogLevel::Warn,
    LogLevel::Info,
    LogLevel::Debug,
    LogLevel::Trace,
];

/// Selects the logging verbosity applied at the next startup.
#[component]
pub fn ApplicationSettingsSection() -> Element {
    let mut state = use_context::<SettingsContext>().state;
    let level = state.read().draft.log_level;
    rsx! {
        section { class: "panel grid gap-3", aria_labelledby: "settings-application-title",
            h2 { id: "settings-application-title", "Application" }
            label { class: "form-control text-sm",
                span { class: "font-medium", "Log level" }
                select {
                    id: "settings-log-level", class: "select select-bordered w-full",
                    value: level.as_str(),
                    oninput: move |event| {
                        let value = event.value();
                        if let Some(level) = LEVELS.into_iter().find(|level| level.as_str() == value) {
                            state.write().draft.log_level = level;
                        }
                    },
                    for option in LEVELS {
                        option { value: option.as_str(), selected: level == option, "{option.as_str()}" }
                    }
                }
            }
        }
    }
}
