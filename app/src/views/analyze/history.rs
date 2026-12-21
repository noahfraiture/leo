use super::labels::{recorded_at, stage_label};
use crate::analysis::{self, AnalysisContext};
use dioxus::prelude::*;
use std::path::PathBuf;
use uuid::Uuid;

#[component]
pub fn RunHistory(session_id: Uuid, directory: PathBuf) -> Element {
    let context = use_context::<AnalysisContext>();
    let mut state = context.state;
    let (mut runs, selected, needs_refresh) = state
        .read()
        .sessions
        .get(&session_id)
        .map(|session| {
            let review_failed = session
                .selected_run_id
                .and_then(|id| session.runs.get(&id))
                .is_some_and(|run| run.review_error.is_some());
            (
                session
                    .runs
                    .values()
                    .filter(|entry| entry.available)
                    .map(|entry| {
                        let run = &entry.snapshot;
                        (
                            run.inputs.created_utc_ms,
                            run.inputs.id,
                            run.inputs.exercise.name.clone(),
                            run.inputs.exercise.edit_version,
                            run.checkpoint.stage,
                            if run.inputs.model.provider.id
                                == backend::runtime::ModelPreset::PROVIDER_ID
                            {
                                format!(" · {}", run.inputs.model.profile.name)
                            } else {
                                String::new()
                            },
                        )
                    })
                    .collect::<Vec<_>>(),
                session.selected_run_id,
                !session.is_loading() && (session.error.is_some() || review_failed),
            )
        })
        .unwrap_or_default();
    runs.sort_by_key(|run| std::cmp::Reverse((run.0, run.1)));
    rsx! {
        if !runs.is_empty() {
            div { class: "flex flex-wrap items-end gap-2",
                label { class: "form-control min-w-0 max-w-full sm:max-w-md",
                    span { class: "label-text mb-1 font-semibold", "Previous analyses" }
                    select {
                        id: "analysis-run-history",
                        class: "select select-bordered w-full",
                        value: selected.map(|id| id.to_string()).unwrap_or_default(),
                        onchange: move |event| {
                            if let Some(session) = state.write().sessions.get_mut(&session_id) {
                                session.selected_run_id = Uuid::parse_str(&event.value()).ok();
                            }
                        },
                        if selected.is_none() {
                            option { value: "", selected: true, disabled: true, "Open a saved run…" }
                        }
                        for (index, (time, id, name, revision, stage, preset)) in runs.iter().enumerate() {
                            option {
                                key: "{id}",
                                value: "{id}",
                                selected: selected == Some(*id),
                                "Run {runs.len() - index} · {recorded_at(*time as i64)} · {name} (v{revision}) · {stage_label(*stage)}{preset}"
                            }
                        }
                    }
                }
                if selected.is_some() {
                    button {
                        id: "analysis-new",
                        class: "btn btn-outline btn-sm",
                        onclick: move |_| {
                            if let Some(session) = state.write().sessions.get_mut(&session_id) {
                                session.selected_run_id = None;
                            }
                        },
                        "New analysis"
                    }
                }
            }
        }
        if needs_refresh {
            button {
                class: "btn btn-ghost btn-xs self-start",
                onclick: move |_| analysis::load_session(context, session_id, directory.clone(), true),
                "Refresh history"
            }
        }
    }
}

#[component]
pub fn ArchivedHistory(session_id: Uuid) -> Element {
    let context = use_context::<AnalysisContext>();
    let archived = context
        .state
        .read()
        .sessions
        .get(&session_id)
        .map(|session| session.archived.clone())
        .unwrap_or_default();
    rsx! {
        if !archived.is_empty() {
            details { class: "panel bg-transparent p-3 text-sm",
                summary { "Previous strategy and unavailable runs ({archived.len()})" }
                for run in archived {
                    section { class: "mt-3 border-t border-base-300 pt-3",
                        h3 { class: "font-semibold", "{run.name}" }
                        p { "{run.message}" }
                        p { class: "mt-1 break-all text-xs", "{run.directory.display()}" }
                        for (criterion, judgment, reason) in run.criteria {
                            p { class: "mt-2", "{criterion}: {judgment}. {reason}" }
                        }
                    }
                }
            }
        }
    }
}
