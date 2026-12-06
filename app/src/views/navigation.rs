use crate::Route;
use dioxus::prelude::*;

/// The same destinations remain available while preparing, recording and reviewing an exercise.
#[component]
pub fn Navigation() -> Element {
    let route = use_route::<Route>();
    let viewing_recording = matches!(route, Route::Recording { .. });
    rsx! {
        header { class: "app-bar",
            nav {
                class: "page-width flex flex-wrap items-center gap-x-2 gap-y-1 py-2 sm:gap-x-4",
                aria_label: "Primary navigation",
                span { class: "text-2xl font-bold tracking-tight", "Leo" }
                Link { to: Route::Monitor {}, "Monitor" }
                // Link sets aria-current itself on an exact match. Keep the section override on a separate node.
                if viewing_recording {
                    Link { key: "{viewing_recording}", to: Route::Recordings {}, aria_current: "location", "Recordings" }
                } else {
                    Link { key: "{viewing_recording}", to: Route::Recordings {}, "Recordings" }
                }
                Link { to: Route::Exercises {}, "Exercises" }
                Link { to: Route::Settings {}, class: "ml-auto", "Settings" }
            }
        }
    }
}
