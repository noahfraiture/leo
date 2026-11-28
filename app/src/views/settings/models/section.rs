use dioxus::prelude::*;

use super::{connections::Connections, policy::Execution, profiles::Models, sets::ModelSets};
use crate::views::settings::state::{SettingsContext, SettingsField};

/// Lists model configuration groups while keeping their native editors and unfinished drafts mounted.
#[component]
pub fn ModelSettingsSection() -> Element {
    let state = use_context::<SettingsContext>().state;
    let page = state.read();
    let workflow = &page.draft.workflow;
    let invalid_numbers = |per_model| {
        page.field_errors.keys().any(|field| match field {
            SettingsField::WorkflowNumber { model_id, .. } => model_id.is_some() == per_model,
            _ => false,
        })
    };
    rsx! {
        section { class: "panel", aria_labelledby: "settings-analysis-title",
            h2 { id: "settings-analysis-title", "Analysis models" }
            p { class: "mt-1 text-sm opacity-70", "Manage the connections and models available in Analyze." }
            div { class: "mt-3 divide-y divide-base-300 border-y border-base-300",
                ModelGroup { id: "settings-connections", title: "Connections", count: workflow.providers.len(),
                    needs_setup: workflow.providers.iter().any(|p| p.snapshot().is_err()),
                    Connections {}
                }
                ModelGroup { id: "settings-models", title: "Models", count: workflow.models.len(),
                    blocked: invalid_numbers(true), needs_setup: workflow.models.iter().any(|m| workflow.resolve_model(&m.id).is_err()),
                    Models {}
                }
                ModelGroup { id: "settings-resources", title: "Resources and evidence", blocked: invalid_numbers(false),
                    Execution {}
                }
                ModelGroup { id: "settings-legacy-sets", title: "Legacy model sets", count: workflow.model_sets.len(),
                    needs_setup: workflow.model_sets.iter().any(|set| workflow.resolve(&set.id).is_err()),
                    ModelSets {}
                }
            }
        }
    }
}

#[component]
fn ModelGroup(
    id: &'static str,
    title: &'static str,
    count: Option<usize>,
    #[props(default)] blocked: bool,
    #[props(default)] needs_setup: bool,
    children: Element,
) -> Element {
    rsx! {
        details { id,
            summary { class: "cursor-pointer rounded py-3 font-medium",
                "{title}"
                if let Some(count) = count {
                    span { class: "ml-2 text-sm font-normal opacity-70", " {count} configured" }
                }
                if blocked {
                    span { class: "badge badge-error badge-sm ml-2", " Fix to save" }
                } else if needs_setup {
                    span { class: "badge badge-warning badge-sm ml-2", " Check setup" }
                }
            }
            div { class: "pb-4", {children} }
        }
    }
}
