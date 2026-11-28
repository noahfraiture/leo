use crate::views::SettingsContext;
use dioxus::prelude::*;

use super::numbers::NumberField;

/// Scheduling is expressed as one memory allowance and bounded request parallelism.
#[component]
pub fn Execution() -> Element {
    let mut state = use_context::<SettingsContext>().state;
    let page = state.read();
    let settings = &page.draft.workflow;
    rsx! {
        div { class: "grid gap-3 sm:grid-cols-2",
            p { class: "text-sm opacity-70 sm:col-span-2",
                "Leo processes one request at a time. Allow space for image processing and other apps. Your local server manages idle models."
            }
            NumberField {
                name: "memory",
                label: "Memory available for models (MiB, maximum 49152)",
                value: Some(u64::from(settings.execution.memory_budget_mib)),
                minimum: 0,
                maximum: 49152,
                onvalid: move |value| {
                    if let Some(value) = value {
                        state.write().draft.workflow.execution.memory_budget_mib = value as u32;
                    }
                },
            }
            NumberField {
                name: "concurrent",
                label: "Maximum simultaneous requests",
                value: Some(settings.execution.max_concurrent_jobs as u64),
                maximum: 16,
                onvalid: move |value| {
                    if let Some(value) = value {
                        state.write().draft.workflow.execution.max_concurrent_jobs = value as usize;
                    }
                },
            }
            NumberField {
                name: "per-model",
                label: "Requests per model",
                value: Some(settings.execution.max_jobs_per_model as u64),
                maximum: 16,
                onvalid: move |value| {
                    if let Some(value) = value {
                        state.write().draft.workflow.execution.max_jobs_per_model = value as usize;
                    }
                },
            }
            NumberField {
                name: "timeout",
                label: "Request timeout (seconds)",
                value: Some(settings.execution.request_timeout_seconds),
                onvalid: move |value| {
                    if let Some(value) = value {
                        state.write().draft.workflow.execution.request_timeout_seconds = value;
                    }
                },
            }
            NumberField {
                name: "span",
                label: "Maximum span of a frame window (milliseconds)",
                value: Some(settings.evidence.max_prompt_span_ms),
                onvalid: move |value| {
                    if let Some(value) = value {
                        state.write().draft.workflow.evidence.max_prompt_span_ms = value;
                    }
                },
            }
            NumberField {
                name: "overlap",
                label: "Overlapping timestamps between windows",
                value: Some(settings.evidence.overlap_frame_sets as u64),
                minimum: 0,
                maximum: usize::MAX as u64,
                onvalid: move |value| {
                    if let Some(value) = value {
                        state.write().draft.workflow.evidence.overlap_frame_sets = value as usize;
                    }
                },
            }
            p { class: "text-xs opacity-70 sm:col-span-2",
                "References count toward each request's image limit. Sampling intervals and camera participation come from the recording."
            }
        }
    }
}
