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
    let configuration_error = use_context::<crate::settings::ResolvedSettings>().analysis_error;
    rsx! {
        article { id: "analysis-content", class: "mx-auto flex w-full max-w-7xl flex-col gap-4 px-4 pt-5 pb-10 sm:px-6 sm:pt-7",
            if let Some(error) = configuration_error {
                p { class: "alert alert-warning", role: "alert",
                    "Analysis settings need attention: {error}"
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
