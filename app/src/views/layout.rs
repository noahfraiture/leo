use super::navigation::Navigation;
use crate::{Route, RuntimeAvailability, operator::OperatorState};
use dioxus::prelude::*;

/// All routes share a header and page. Setup and recovery can render before the recorder starts.
#[component]
pub fn Layout() -> Element {
    let route = use_route::<Route>();
    let availability = use_context::<RuntimeAvailability>();
    let ready = matches!(availability, RuntimeAvailability::Ready { .. });
    rsx! {
        div { class: "flex h-screen flex-col",
            Navigation { analysis_open: ready && matches!(route, Route::Analyze {}) }
            // A new route starts at its heading even when the previous page was scrolled to the bottom.
            for page in [route] {
                main { key: "{page}", id: "body", class: "min-h-0 flex-1 overflow-y-auto",
                    div { class: "page-width flex flex-col gap-4 pt-5 pb-10 sm:pt-7",
                        if ready && !matches!(page, Route::Settings {}) {
                            OperatorAlert {}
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
    let failure = match (&route, availability) {
        (Route::Monitor {}, Ready { camera_count: 0 }) => {
            return settings_prompt(
                "No cameras are configured",
                "Add a camera in Settings, save, then restart Leo before recording.",
                None,
            );
        }
        (Route::Monitor {}, Ready { .. }) => return rsx! {
            div { class: "grid items-start gap-4 min-[851px]:grid-cols-[minmax(0,1fr)_18rem]",
                Outlet::<Route> {}
                aside { class: "panel", super::monitor::Sidebar {} }
            }
        },
        (Route::Settings {}, _) => return rsx! {
            div { class: "grid items-start gap-4 min-[851px]:grid-cols-[18rem_minmax(0,1fr)]",
                aside { class: "panel", super::settings::SettingsSidebar {} }
                Outlet::<Route> {}
            }
        },
        (_, Ready { .. }) => return rsx! { Outlet::<Route> {} },
        (_, Failed { message }) => Some(message),
        (_, SetupRequired) => None,
    };
    let title = if matches!(route, Route::Monitor {}) {
        "Monitor is unavailable"
    } else {
        "Analyze is unavailable"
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
