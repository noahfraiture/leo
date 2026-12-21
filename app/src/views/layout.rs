use super::navigation::Navigation;
use crate::{Route, RuntimeAvailability, operator::OperatorState, views::SettingsContext};
use dioxus::prelude::*;

/// All routes share a header and page. Setup and recovery can render before the recorder starts.
#[component]
pub fn Layout() -> Element {
    let route = use_route::<Route>();
    let availability = use_context::<RuntimeAvailability>();
    let ready = matches!(availability, RuntimeAvailability::Ready { .. });
    let monitoring = matches!(route, Route::Monitor {})
        && matches!(
            availability,
            RuntimeAvailability::Ready { camera_count: 1.. }
        );
    let settings = use_context::<SettingsContext>();
    rsx! {
        div { class: "flex h-screen flex-col",
            class: if monitoring { "monitor-layout" },
            Navigation {}
            // A new route starts at its heading even when the previous page was scrolled to the bottom.
            for page in [route] {
                main { key: "{page}", id: "body", class: "min-h-0 flex-1 overflow-y-auto",
                    div { class: "page-width flex flex-col gap-4",
                        class: if monitoring { "h-full py-4" } else { "pt-5 pb-10 sm:pt-7" },
                        if ready && !matches!(page, Route::Settings {}) {
                            OperatorAlert {}
                            if !matches!(page, Route::Monitor {})
                                && let Some(error) = &settings.state.read().preset_error
                            {
                                p { class: "alert alert-warning", role: "alert", "{error}" }
                            }
                        }
                        {route_content(page, availability.clone())}
                    }
                }
            }
        }
    }
}

fn route_content(route: Route, availability: RuntimeAvailability) -> Element {
    use RuntimeAvailability::{Failed, Ready, SetupRequired};
    let title = match route {
        Route::Settings {} => return rsx! { Outlet::<Route> {} },
        Route::Monitor {} if matches!(availability, Ready { camera_count: 0 }) => {
            return settings_prompt(
                "No cameras are configured",
                "Add a camera in Settings, save, then restart Leo before recording.",
                None,
            );
        }
        Route::Monitor {} => "Monitor is unavailable",
        Route::Exercises {} => "Exercises are unavailable",
        Route::Recordings {} | Route::Recording { .. } => "Recordings are unavailable",
    };
    let failure = match availability {
        Ready { .. } => return rsx! { Outlet::<Route> {} },
        Failed { message } => Some(message),
        SetupRequired => None,
    };
    settings_prompt(
        title,
        "Configure Leo, save, then restart to make this route available.",
        failure,
    )
}

fn settings_prompt(title: &str, guidance: &str, failure: Option<String>) -> Element {
    rsx! {
        section { class: "panel flex max-w-3xl flex-col items-start gap-3", aria_labelledby: "setup-title",
            h1 { id: "setup-title", "{title}" }
            if let Some(message) = failure {
                p { class: "alert alert-error", role: "alert", "Leo could not start: {message}" }
            }
            p { "{guidance}" }
            Link { class: "btn btn-primary", to: Route::Settings {}, "Settings" }
        }
    }
}

/// Read the operator context only after the recorder runtime has started.
#[component]
fn OperatorAlert() -> Element {
    let operator = use_context::<Signal<OperatorState>>();
    let message = operator.read().message.clone();
    rsx! {
        if let Some(message) = message {
            p { class: "alert alert-error", role: "alert", "{message}" }
        }
    }
}
