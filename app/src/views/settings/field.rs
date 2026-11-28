use dioxus::prelude::*;

/// A labeled native input keeps typed text across renders and links its validation message.
#[component]
pub fn SettingsInput(
    label: &'static str,
    value: String,
    oninput: EventHandler<String>,
    id: Option<String>,
    error: Option<String>,
    #[props(extends = input, extends = GlobalAttributes)] attributes: Vec<Attribute>,
) -> Element {
    let error_id = id
        .as_ref()
        .zip(error.as_ref())
        .map(|(id, _)| format!("{id}-error"));
    rsx! {
        div { class: "grid min-w-0 content-start gap-1 text-sm",
            label { class: "form-control",
                span { class: "font-medium", "{label}" }
                input {
                    id, class: "input input-bordered w-full", initial_value: value,
                    aria_invalid: error.as_ref().map(|_| "true"),
                    aria_describedby: error_id.clone(),
                    oninput: move |event| oninput.call(event.value()),
                    ..attributes
                }
            }
            if let Some(ref error) = error {
                span { id: error_id.clone(), class: "text-error", role: "alert", "{error}" }
            }
        }
    }
}
