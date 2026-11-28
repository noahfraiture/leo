use super::labels::{judgment_class, judgment_label};
use crate::analysis::AnalysisContext;
use backend::analysis::Judgment;
use dioxus::prelude::*;
use uuid::Uuid;

/// One clickable row per checkpoint, showing the effective judgment and its review state.
#[component]
pub fn CheckpointList(session_id: Uuid, run_id: Uuid) -> Element {
    let AnalysisContext { mut state } = use_context();
    let page = state.read();
    let Some(entry) = page
        .sessions
        .get(&session_id)
        .and_then(|s| s.runs.get(&run_id))
    else {
        return rsx! {};
    };
    let criteria = &entry.snapshot.inputs.exercise.checklist.criteria;
    let rows: Vec<_> = criteria
        .iter()
        .enumerate()
        .filter_map(|(index, checkpoint)| {
            let judgment = entry.snapshot.checkpoint_decision(checkpoint.id)?.judgment;
            Some((
                index,
                checkpoint,
                judgment,
                entry.snapshot.is_reviewed(checkpoint.id),
            ))
        })
        .collect();
    let reviewed = rows.iter().filter(|(_, _, _, reviewed)| *reviewed).count();
    let first_attention = rows
        .iter()
        .find(|(_, _, grade, _)| *grade != Judgment::Met)
        .map(|(_, checkpoint, _, _)| checkpoint.id);
    let selected = entry.selected_criterion;
    rsx! {
        section {
            class: "rounded-box border border-base-300 bg-base-100 p-3",
            aria_label: "Checkpoints",
            h3 { class: "font-semibold", "Checkpoints" }
            p { class: "text-sm opacity-70", "{reviewed} of {criteria.len()} reviewed" }
            label { class: "my-3 flex items-center gap-2 text-sm",
                input {
                    r#type: "checkbox",
                    class: "checkbox checkbox-sm",
                    checked: entry.attention_only,
                    disabled: first_attention.is_none(),
                    onchange: move |evt| {
                        if let Some(entry) = state.write().selected_run_mut(session_id, run_id)
                        {
                            entry.attention_only = evt.checked();
                            if entry.attention_only
                                && entry.selected_criterion.is_none_or(|id| !entry.needs_attention(id))
                            {
                                entry.selected_criterion = first_attention;
                            }
                        }
                    },
                }
                "Needs attention only"
            }
            ul { class: "grid gap-1 max-[850px]:grid-cols-[repeat(auto-fit,minmax(min(100%,11rem),1fr))]",
                for (index, checkpoint, judgment, reviewed) in rows.into_iter()
                    .filter(|(_, _, grade, _)| !entry.attention_only || *grade != Judgment::Met)
                {
                    li { key: "{checkpoint.id}",
                        button {
                            class: if selected == Some(checkpoint.id) { "flex w-full flex-col items-start gap-1 rounded-lg bg-base-200 p-3 text-left" } else { "flex w-full flex-col items-start gap-1 rounded-lg p-3 text-left hover:bg-base-200" },
                            "data-assessment-criterion": "{checkpoint.id}",
                            aria_pressed: selected == Some(checkpoint.id),
                            onclick: {
                                let id = checkpoint.id;
                                move |_| {
                                    if let Some(entry) = state.write().selected_run_mut(session_id, run_id)
                                    {
                                        entry.selected_criterion = Some(id);
                                    }
                                }
                            },
                            span { class: "font-medium", "{index+1}. {checkpoint.display_title()}" }
                            if !checkpoint.title.trim().is_empty() && checkpoint.title != checkpoint.text {
                                span { class: "text-sm opacity-70", "{checkpoint.text}" }
                            }
                            span { class: "flex items-center gap-2",
                                span { class: judgment_class(judgment), "{judgment_label(judgment)}" }
                                if reviewed {
                                    span { class: "text-xs", "Reviewed" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
