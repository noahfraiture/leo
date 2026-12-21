use dioxus::prelude::*;

use super::{
    field::SettingsInput,
    state::{SettingsContext, SettingsField, camera_has_error},
};

/// Selects a configured camera by stable ID and edits its capture settings.
#[component]
pub fn CameraSettingsSection() -> Element {
    let mut state = use_context::<SettingsContext>().state;
    let page = state.read();
    let cameras = &page.draft.cameras;
    rsx! {
        section { class: "panel @container grid gap-4", aria_labelledby: "settings-cameras-title",
            header { class: "flex items-center justify-between gap-3",
                div { class: "flex items-baseline gap-2",
                    h2 { id: "settings-cameras-title", "Cameras" }
                    if !cameras.is_empty() {
                        span { class: "text-sm opacity-70", "{cameras.len()} configured" }
                    }
                }
                button {
                    class: "btn btn-outline btn-sm", r#type: "button",
                    onclick: move |_| { state.write().add_camera(); },
                    "Add camera"
                }
            }
            if cameras.is_empty() {
                p { class: "text-sm opacity-70", "No cameras are configured." }
            } else {
                div { class: "grid items-start gap-4 @md:grid-cols-[minmax(8rem,0.55fr)_minmax(0,1fr)]",
                    ol { class: "grid content-start gap-1",
                        for (id, name) in cameras.iter().map(|camera| (camera.id, &camera.name)) {
                            li { key: "{id}",
                                button {
                                    class: "grid w-full gap-0.5 rounded-lg px-3 py-2 text-left hover:bg-base-200 aria-pressed:bg-base-200",
                                    r#type: "button", aria_pressed: page.selected_camera_id == Some(id),
                                    onclick: move |_| state.write().selected_camera_id = Some(id),
                                    span { class: "break-words font-medium", "{name}" }
                                    span { class: "text-xs opacity-70", "Camera ID {id}" }
                                    if camera_has_error(&page.field_errors, id) {
                                        span { class: "badge badge-error badge-sm", "Needs attention" }
                                    }
                                }
                            }
                        }
                    }
                    for id in page.selected_camera_id {
                        CameraEditor { key: "{id}", id }
                    }
                }
            }
        }
    }
}

/// Keyed by camera ID so switching cameras replaces the native input values together.
#[component]
fn CameraEditor(id: u32) -> Element {
    let mut state = use_context::<SettingsContext>().state;
    let page = state.read();
    let Some(camera) = page.draft.cameras.iter().find(|camera| camera.id == id) else {
        return rsx! {};
    };
    rsx! {
        div { class: "grid min-w-0 gap-3 border-t border-base-300 pt-3 @md:border-t-0 @md:border-l @md:pt-0 @md:pl-4",
            h3 { class: "font-semibold", "Selected camera" }
            SettingsInput {
                id: "camera-{id}-name", label: "Name", value: camera.name.clone(),
                error: page.field_errors.get(&SettingsField::CameraName(id)).cloned(),
                oninput: move |value| state.write().edit_camera(id, |camera| camera.name = value),
            }
            SettingsInput {
                id: "camera-{id}-rtsp-url", label: "RTSP URL", value: camera.rtsp_url.clone(),
                error: page.field_errors.get(&SettingsField::CameraRtspUrl(id)).cloned(),
                oninput: move |value| state.write().edit_camera(id, |camera| camera.rtsp_url = value),
            }
            if camera.control_url.is_some() {
                p { class: "text-sm opacity-80",
                    "Zoom uses a separate control URL in settings.json. Changing the RTSP URL leaves it unchanged."
                }
            }
            label { class: "flex items-center gap-2 text-sm",
                input {
                    class: "checkbox checkbox-sm", r#type: "checkbox",
                    checked: camera.initially_included_in_analysis,
                    onchange: move |event| state.write().edit_camera(id, |camera| {
                        camera.initially_included_in_analysis = event.checked();
                    }),
                }
                "Initially include in analysis"
            }
            button {
                class: "btn btn-error btn-sm justify-self-start", r#type: "button",
                onclick: move |_| {
                    let mut page = state.write();
                    if page.selected_camera_id == Some(id) {
                        page.remove_selected_camera();
                    }
                },
                "Remove camera"
            }
        }
    }
}
