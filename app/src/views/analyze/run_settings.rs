use backend::{
    analysis::EvidencePolicy,
    model::{ExecutionPolicy, ModelSnapshot},
    profiles::{ImageDetailPolicy, ImageSizePolicy},
};
use dioxus::prelude::*;

/// Inspectable limits from saved run inputs, independent of the current Settings draft.
#[component]
pub fn FrozenRunSettings(
    model: ModelSnapshot,
    execution: ExecutionPolicy,
    evidence: EvidencePolicy,
) -> Element {
    let model = &model.profile;
    let output_limit = model
        .max_output_tokens
        .map_or_else(|| "Provider default".into(), |n| n.to_string());
    let image_size = match evidence.image_size {
        ImageSizePolicy::Original => "Original resolution".into(),
        ImageSizePolicy::MaximumLongEdge(pixels) => {
            format!("Maximum long edge: {pixels} px")
        }
    };
    let image_detail = match evidence.image_detail {
        ImageDetailPolicy::ProviderDefault => "Provider default",
        ImageDetailPolicy::Low => "Low",
        ImageDetailPolicy::High => "High",
    };
    rsx! {
        details {
            id: "analysis-frozen-settings",
            class: "rounded-box border border-base-300 p-3 text-sm",
            summary { class: "font-semibold", "Settings saved with this run" }
            p { class: "mt-3 font-medium", "{model.name} · {model.model}" }
            p { class: "text-sm",
                "{model.image_limit} images per request · {output_limit} output tokens"
            }
            div { class: "mt-3 flex flex-col gap-1",
                p {
                    "Window span: {evidence.max_window_span_ms} ms. Overlap: {evidence.overlap_frame_sets} frame sets."
                }
                p { "Images: {image_size}. Image detail: {image_detail}." }
                p {
                    "Memory budget: {execution.memory_budget_mib} MiB. Concurrent requests: {execution.max_concurrent_jobs}. Requests per model: {execution.max_jobs_per_model}."
                }
                p { "Request timeout: {execution.request_timeout_seconds} seconds." }
            }
        }
    }
}
