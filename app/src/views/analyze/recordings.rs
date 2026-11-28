use super::labels::{count_label, recorded_at, timeline};
use crate::analysis::{AnalysisContext, AnalysisPageState, AnalysisTab};
use crate::operator::{OperatorState, SessionRunState};
use backend::analysis::{InboxRun, RunStage, RunStore};
use dioxus::prelude::*;
use std::collections::HashMap;

/// Renders completed sessions and their derived analysis state.
#[component]
pub fn Recordings() -> Element {
    let mut operator = use_context::<Signal<OperatorState>>();
    let AnalysisContext {
        state: mut analysis_state,
    } = use_context::<AnalysisContext>();
    // Only catalogue changes and explicit refreshes need another disk scan.
    let catalogue = use_memo(move || {
        let state = operator.read();
        let recordings = state
            .sessions
            .iter()
            .map(|row| (row.stored.session.id, row.stored.directory.clone()))
            .collect::<Vec<_>>();
        (state.completed_session_refresh_id, recordings)
    });
    let saved = use_resource(move || {
        let (_, recordings) = catalogue();
        async move {
            tokio::task::spawn_blocking(move || {
                recordings
                    .into_iter()
                    .map(|(id, directory)| {
                        let summary = match RunStore::new(&directory).latest_inbox_run() {
                            Ok(Some(run)) => RecordingSummary::from(run),
                            Ok(None) => RecordingSummary::without_run("Not analyzed"),
                            Err(_) => RecordingSummary::without_run("Needs attention"),
                        };
                        (directory, (id, summary))
                    })
                    .collect::<HashMap<_, _>>()
            })
            .await
        }
    });
    let rows = {
        let state = operator.read();
        let saved = saved.read();
        state
            .sessions
            .iter()
            .map(|row| {
                let session_id = row.stored.session.id;
                let stored = match &*saved {
                    Some(Ok(statuses)) => statuses
                        .get(&row.stored.directory)
                        .filter(|(id, _)| *id == session_id)
                        .map(|(_, row)| row.clone()),
                    Some(Err(_)) => Some(RecordingSummary::without_run("Needs attention")),
                    None => None,
                };
                let summary = recording_summary(
                    &analysis_state.read(),
                    session_id,
                    &row.stored.directory,
                    stored,
                );
                let recorded = recorded_at(row.stored.session.start_utc_ms);
                let cameras = count_label(row.stored.session.cameras.len(), "camera");
                let duration = timeline(row.stored.session.end_offset.as_millis() as u64);
                let details = format!("{cameras} · {duration}");
                let (title, details) = match summary.exercise_name {
                    Some(name) => (name, format!("{recorded} · {details}")),
                    None => (recorded, details),
                };
                (session_id, title, details, summary.status)
            })
            .collect::<Vec<_>>()
    };

    let incomplete = {
        let state = operator.read();
        // A healthy capture has no end marker yet. Keep its row for any later fault or repair.
        let current_capture = match &state.session {
            SessionRunState::Starting { directory }
            | SessionRunState::Active { directory, .. }
            | SessionRunState::Stopping { directory }
                if state.metadata_error.is_none() =>
            {
                Some(directory)
            }
            _ => None,
        };
        state
            .incomplete_sessions
            .iter()
            .filter(|directory| Some(*directory) != current_capture)
            .cloned()
            .collect::<Vec<_>>()
    };
    let refreshing = operator.read().session_refresh_id.is_some();
    let finalizing = matches!(operator.read().session, SessionRunState::Stopping { .. });
    let refresh_completed = operator
        .read()
        .completed_session_refresh_id
        .map(|id| id.to_string())
        .unwrap_or_default();
    rsx! {
        section {
            class: "flex w-full max-w-[920px] flex-col gap-4",
            aria_labelledby: "completed-sessions-title",
            div { class: "flex items-center justify-between gap-2",
                h1 {
                    id: "completed-sessions-title",
                    "Recordings"
                }
                button {
                    id: "session-refresh",
                    "data-refresh-completed": refresh_completed,
                    class: "btn btn-sm",
                    r#type: "button",
                    disabled: refreshing || finalizing,
                    onclick: move |_| crate::operator::spawn_session_refresh(operator),
                    "Refresh sessions"
                }
            }
            if refreshing {
                p { class: "text-sm", role: "status", "Refreshing sessions..." }
            } else if finalizing {
                p { class: "text-sm", role: "status",
                    "Sessions will refresh when recording finishes."
                }
            }
            if rows.is_empty() {
                p { class: "text-sm", "No completed sessions found." }
            } else {
                ul { class: "divide-y divide-base-300 overflow-hidden rounded-box border border-base-300 bg-base-100",
                    for (session_id, title, details, status) in rows {
                        li { key: "{session_id}",
                            button {
                                class: "flex w-full items-center justify-between gap-3 p-4 text-left hover:bg-base-200 focus-visible:-outline-offset-3",
                                r#type: "button",
                                aria_label: "Session {session_id}, {title}, {details}, status: {status}",
                                onclick: move |_| {
                                    let mut state = operator.write();
                                    state.selected_session_id = Some(session_id);
                                    state.set_transient_message(None);
                                    analysis_state.write().tab = AnalysisTab::Evaluate;
                                },
                                span { class: "flex min-w-0 flex-1 flex-col gap-1",
                                    span { class: "font-semibold", "{title}" }
                                    span { class: "text-sm opacity-70", "{details}" }
                                }
                                span { class: match status {
                                        "Reviewed" | "Ready for review" => "badge badge-sm badge-success whitespace-nowrap",
                                        "Needs attention" | "Processing paused" => "badge badge-sm badge-warning whitespace-nowrap",
                                        _ => "badge badge-sm badge-ghost whitespace-nowrap",
                                    },
                                    "{status}"
                                }
                                span { aria_hidden: "true", "›" }
                            }
                        }
                    }
                }
            }
            if !incomplete.is_empty() {
                h3 { class: "font-semibold", "Recordings needing repair" }
                for directory in incomplete {
                    div { class: "rounded-box border border-base-300 p-3 text-sm",
                        p { "Recording metadata or identity needs repair before analysis." }
                        p { class: "break-all", "{directory.display()}" }
                        button {
                            class: "btn btn-outline btn-sm mt-2",
                            r#type: "button",
                            onclick: move |_| crate::operator::spawn_open_folder(operator, directory.clone()),
                            "Open recording folder"
                        }
                    }
                }
            }

        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RecordingSummary {
    exercise_name: Option<String>,
    status: &'static str,
}

impl RecordingSummary {
    fn without_run(status: &'static str) -> Self {
        Self {
            exercise_name: None,
            status,
        }
    }
}

impl From<InboxRun> for RecordingSummary {
    fn from(run: InboxRun) -> Self {
        Self {
            exercise_name: Some(run.exercise_name),
            status: match run.stage {
                RunStage::Ready if run.reviewed => "Reviewed",
                RunStage::Ready => "Ready for review",
                RunStage::Paused => "Processing paused",
                _ => "Incomplete run",
            },
        }
    }
}

fn recording_summary(
    page: &AnalysisPageState,
    session_id: uuid::Uuid,
    directory: &std::path::Path,
    saved: Option<RecordingSummary>,
) -> RecordingSummary {
    let saved = saved.unwrap_or_else(|| RecordingSummary::without_run("Checking…"));
    let Some(session) = page
        .sessions
        .get(&session_id)
        .filter(|session| session.directory == directory)
    else {
        return saved;
    };
    let latest = session
        .runs
        .values()
        .filter(|entry| entry.available)
        .max_by_key(|entry| {
            (
                entry.snapshot.inputs.created_utc_ms,
                entry.snapshot.inputs.id,
            )
        });
    let mut summary = match latest {
        Some(entry) => RecordingSummary::from(InboxRun::from(&entry.snapshot)),
        None if !session.archived.is_empty() => RecordingSummary::without_run("Needs attention"),
        None if session.loaded => RecordingSummary::without_run("Not analyzed"),
        None => saved,
    };
    if page
        .active
        .is_some_and(|active| active.session_id == session_id)
    {
        summary.status = "Running";
    } else if session.error.is_some() {
        summary.status = "Needs attention";
    }
    summary
}
#[cfg(test)]
#[path = "tests/sidebar.rs"]
mod tests;
