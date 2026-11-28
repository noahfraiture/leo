//! Persistent navigation and route-specific operator controls.

use crate::{
    Route, RuntimeAvailability,
    analysis::{AnalysisContext, AnalysisTab},
    views::{SettingsSidebar, monitor},
};
use dioxus::prelude::*;

#[component]
pub fn Sidebar(route: Route) -> Element {
    let availability = use_context::<RuntimeAvailability>();
    if matches!(route, Route::Analyze {}) {
        if matches!(availability, RuntimeAvailability::Ready { .. }) {
            return rsx! { AnalysisNavigation {} };
        }
        return rsx! {
            header { class: "bg-base-200 p-2",
                PrimaryNavigation { route }
            }
        };
    }
    rsx! {
        aside {
            id: "sidebar",
            class: "flex shrink-0 flex-col bg-base-200 p-3 lg:w-80 lg:overflow-y-auto",
            div {
                class: "shrink-0",
                PrimaryNavigation { route: route.clone() }
            }

            hr {
                class: "border-t shrink-0 my-4",
            }

            div {
                class: "min-h-0 flex-1 overflow-y-auto",
                RoutePanel { route }
            }
        }
    }
}

/// Keep both instructor workflows and the way back to capture in one compact header.
#[component]
fn AnalysisNavigation() -> Element {
    let AnalysisContext { mut state } = use_context();
    let tab = state.read().tab;
    rsx! {
        header { class: "analysis-bar",
            div { class: "mx-auto flex w-full max-w-7xl flex-wrap items-center gap-x-4 gap-y-1 px-4 py-2 sm:px-6",
                span { class: "text-2xl font-bold tracking-tight", "Leo" }
                nav { class: "flex items-center gap-1", aria_label: "Analysis workspace",
                    for (id, label, target, selected) in [
                        ("analysis-configure-tab", "Exercise editor", AnalysisTab::Configure, tab == AnalysisTab::Configure),
                        ("analysis-evaluate-tab", "Recordings", AnalysisTab::Recordings, tab != AnalysisTab::Configure),
                    ] {
                        button {
                            id,
                            aria_current: selected.then_some("page"),
                            onclick: move |_| state.write().tab = target,
                            "{label}"
                        }
                    }
                }
                nav { class: "ml-auto flex gap-1", aria_label: "Primary navigation",
                    Link { to: Route::Monitor {}, "Monitor" }
                    Link { to: Route::Settings {}, "Settings" }
                }
            }
        }
    }
}

#[component]
fn PrimaryNavigation(route: Route) -> Element {
    rsx! {
        nav {
            id: "navbutton",
            class: "flex flex-wrap justify-center gap-2",
            aria_label: "Primary navigation",
            Link {
                to: Route::Monitor {},
                aria_current: if matches!(&route, Route::Monitor {}) { Some("page") } else { None },
                class: if matches!(&route, Route::Monitor {}) {
                    "btn btn-success"
                } else {
                    "btn"
                },
                "Monitor"
            }

            Link {
                to: Route::Analyze {},
                aria_current: if matches!(&route, Route::Analyze {}) { Some("page") } else { None },
                class: if matches!(&route, Route::Analyze {}) {
                    "btn btn-success"
                } else {
                    "btn"
                },
                "Analyze"
            }

            Link {
                to: Route::Settings {},
                aria_current: if matches!(&route, Route::Settings {}) { Some("page") } else { None },
                class: if matches!(&route, Route::Settings {}) {
                    "btn btn-success"
                } else {
                    "btn"
                },
                "Settings"
            }
        }
    }
}

#[component]
fn RoutePanel(route: Route) -> Element {
    let availability = use_context::<RuntimeAvailability>();
    match (route, availability) {
        (Route::Monitor {}, RuntimeAvailability::Ready { camera_count }) if camera_count > 0 => {
            rsx! {
                monitor::Sidebar {}
            }
        }
        (Route::Settings {}, _) | (Route::Monitor {}, _) | (Route::Analyze {}, _) => {
            rsx! {
                SettingsSidebar {}
            }
        }
    }
}
