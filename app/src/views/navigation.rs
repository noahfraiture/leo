use crate::{
    Route,
    analysis::{AnalysisContext, AnalysisTab},
};
use dioxus::prelude::*;

/// The desktop header exposes the two instructor workflows while Analyze is open.
#[component]
pub fn Navigation(analysis_open: bool) -> Element {
    rsx! {
        header { class: "app-bar",
            nav {
                id: "navbutton",
                class: "page-width flex flex-wrap items-center gap-x-2 gap-y-1 py-2 sm:gap-x-4",
                aria_label: "Primary navigation",
                span { class: "text-2xl font-bold tracking-tight", "Leo" }
                if analysis_open {
                    AnalysisTabs {}
                } else {
                    Link { to: Route::Analyze {}, "Analyze" }
                }
                div { class: "ml-auto flex gap-1",
                    Link { to: Route::Monitor {}, "Monitor" }
                    Link { to: Route::Settings {}, "Settings" }
                }
            }
        }
    }
}

/// Only the ready Analyze route provides the editor and recording review actions.
#[component]
fn AnalysisTabs() -> Element {
    let AnalysisContext { mut state } = use_context();
    let active = match state.read().tab {
        AnalysisTab::Configure => AnalysisTab::Configure,
        AnalysisTab::Recordings | AnalysisTab::Evaluate => AnalysisTab::Recordings,
    };
    rsx! {
        div { class: "flex gap-1", role: "group", aria_label: "Analysis workspace",
            for (id, label, target) in [
                ("analysis-configure-tab", "Exercise editor", AnalysisTab::Configure),
                ("analysis-evaluate-tab", "Recordings", AnalysisTab::Recordings),
            ] {
                button {
                    id,
                    aria_current: (target == active).then_some("page"),
                    onclick: move |_| state.write().tab = target,
                    "{label}"
                }
            }
        }
    }
}
