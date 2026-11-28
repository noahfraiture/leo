use super::{evaluation::Evaluation, recordings::Recordings};
use crate::{
    analysis::{AnalysisContext, AnalysisTab},
    exercises::ExerciseEditor,
};
use dioxus::prelude::*;

/// Prepare a reusable exercise or review the recording selected from the inbox.
#[component]
pub fn Analyze() -> Element {
    let AnalysisContext { state } = use_context();
    let tab = state.read().tab;
    let settings = use_context::<crate::views::SettingsContext>();
    let page = settings.state.read();
    rsx! {
        article { id: "analysis-content", class: "flex min-w-0 flex-col gap-4",
            if let Some(error) = &page.preset_error {
                p { class: "alert alert-warning", role: "alert",
                    "{error}"
                }
            }
            match tab {
                AnalysisTab::Configure => rsx! {
                    ExerciseEditor {}
                },
                AnalysisTab::Recordings => rsx! {
                    Recordings {}
                },
                AnalysisTab::Evaluate => rsx! {
                    Evaluation {}
                },
            }
        }
    }
}
