use dioxus::prelude::*;

use super::{
    application::ApplicationSettingsSection,
    camera::CameraSettingsSection,
    preset::AnalysisPresetSection,
    recording::RecordingSettingsSection,
    state::{SaveOutcome, SettingsContext, SettingsField, SettingsPageState, camera_has_error},
    storage::StorageSettingsSection,
};
use crate::settings::Settings as ApplicationSettings;

const SAVE_ERROR: &str =
    "Settings could not be saved. Check the selected paths and permissions, then try again.";

/// Renders the complete editable application settings form.
#[component]
pub fn Settings() -> Element {
    let SettingsContext { mut state, store } = use_context::<SettingsContext>();
    let running = try_consume_context::<crate::settings::ResolvedSettings>();
    let ready = running.is_some();
    let saving = state.read().saving;

    rsx! {
        article { aria_labelledby: "application-settings-title",
            form {
                class: "grid min-w-0 gap-4",
                novalidate: true,
                onsubmit: move |event| {
                    event.prevent_default();
                    let (settings, submitted) = {
                        let mut page = state.write();
                        let Some(settings) = begin_save(&mut page) else {
                            return;
                        };
                        (settings, page.draft.clone())
                    };
                    let outcome = save_outcome(running.as_ref(), &settings);
                    let store = store.clone();
                    dioxus::dioxus_core::spawn_forever(async move {
                        let result = tokio::task::spawn_blocking(move || store.save(&settings)).await;
                        let mut page = state.write();
                        match result {
                            Ok(Ok(())) => page.finish_save(submitted, outcome),
                            _ => {
                                page.saving = false;
                                page.save_error = Some(SAVE_ERROR.into());
                            }
                        }
                    });
                },
                header { class: "flex flex-wrap items-end justify-between gap-3",
                    div { class: "grid gap-1",
                        h1 { id: "application-settings-title", "Application settings" }
                        p { class: "text-sm opacity-70",
                            if ready {
                                "Save to use the analysis preset for new work. Other changes take effect after restart."
                            } else {
                                "Save your settings, then restart Leo to finish setup."
                            }
                        }
                    }
                    button { class: "btn btn-primary", r#type: "submit", disabled: saving,
                        if saving { "Saving settings..." } else { "Save settings" }
                    }
                }
                SettingsNotices {}
                fieldset {
                    class: "grid min-w-0 gap-4", disabled: saving,
                    div { class: "grid items-start gap-4 min-[851px]:grid-cols-[minmax(0,1.3fr)_minmax(0,1fr)]",
                        CameraSettingsSection {}
                        div { class: "grid min-w-0 gap-4",
                            StorageSettingsSection {}
                            div { class: "grid gap-4 sm:grid-cols-2",
                                RecordingSettingsSection {}
                                ApplicationSettingsSection {}
                            }
                        }
                    }
                    AnalysisPresetSection {}
                }
            }
        }
    }
}

/// Renders save and restart status independently from the form layout.
#[component]
fn SettingsNotices() -> Element {
    let state = use_context::<SettingsContext>().state;
    let page = state.read();
    let startup_error =
        try_consume_context::<crate::desktop::RuntimeAvailability>().and_then(|availability| {
            match availability {
                crate::desktop::RuntimeAvailability::Failed { message } => Some(message),
                _ => None,
            }
        });
    rsx! {
        for error in [page.preset_error.as_deref(), startup_error.as_deref()].into_iter().flatten() {
            div { class: "alert alert-warning", role: "alert", "{error}" }
        }
        if let Some(error) = &page.save_error {
            div { class: "alert alert-error", role: "alert", "{error}" }
        } else if !page.saving && page.has_unsaved_changes() {
            div { class: "alert alert-warning", role: "status", aria_live: "polite",
                "Unsaved changes. Save settings to keep your latest edits."
            }
        } else if !page.saving && let Some(outcome) = page.last_save {
            div {
                class: "alert alert-success",
                role: "status",
                aria_live: "polite",
                match outcome {
                    SaveOutcome::Applied => rsx! { "Settings saved. New work uses {page.draft.workflow.preset.label()}." },
                    SaveOutcome::RestartRequired => rsx! { "Settings saved. Restart Leo to apply them." },
                }
            }
        }
    }
}

// The preset updates when Save succeeds. All other fields are owned by the startup snapshot.
fn save_outcome(
    running: Option<&crate::settings::ResolvedSettings>,
    submitted: &ApplicationSettings,
) -> SaveOutcome {
    if let Some(running) = running.filter(|settings| settings.participation_error.is_none()) {
        let mut active = running.settings.clone();
        active.workflow = submitted.workflow;
        if active == *submitted {
            return SaveOutcome::Applied;
        }
    }
    SaveOutcome::RestartRequired
}

fn begin_save(page: &mut SettingsPageState) -> Option<ApplicationSettings> {
    if page.saving {
        return None;
    }
    match page.submission() {
        Ok(settings) => {
            page.field_errors.clear();
            page.save_error = None;
            page.saving = true;
            Some(settings)
        }
        Err(errors) => {
            if let Some(camera) = page
                .draft
                .cameras
                .iter()
                .find(|camera| camera_has_error(&errors, camera.id))
            {
                page.selected_camera_id = Some(camera.id);
            }
            let mut groups: Vec<_> = errors
                .keys()
                .map(|field| match field {
                    SettingsField::CameraName(_) | SettingsField::CameraRtspUrl(_) => "Cameras",
                    SettingsField::DataRoot => "Storage",
                    SettingsField::RecorderTimeout => "Recording",
                })
                .collect();
            groups.sort_unstable();
            groups.dedup();
            page.save_error = Some(format!(
                "Settings could not be saved. Check {}.",
                groups.join(", ")
            ));
            page.field_errors = errors;
            None
        }
    }
}

#[cfg(test)]
#[path = "tests/page.rs"]
mod tests;
