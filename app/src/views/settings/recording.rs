use dioxus::prelude::*;

use super::{
    field::SettingsInput,
    state::{SettingsContext, SettingsField},
};

/// Edits the recorder timeout applied at the next startup.
#[component]
pub fn RecordingSettingsSection() -> Element {
    let mut state = use_context::<SettingsContext>().state;
    let page = state.read();
    rsx! {
        section { class: "panel grid gap-3", aria_labelledby: "settings-recording-title",
            h2 { id: "settings-recording-title", "Recording" }
            SettingsInput {
                id: "settings-recorder-timeout", label: "Recorder timeout (seconds)",
                r#type: "number", min: "1", step: "1", value: page.draft.recorder_timeout_secs.clone(),
                error: page.field_errors.get(&SettingsField::RecorderTimeout).cloned(),
                oninput: move |value| state.write().draft.recorder_timeout_secs = value,
            }
        }
    }
}
