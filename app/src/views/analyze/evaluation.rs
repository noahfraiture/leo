use super::{
    checkpoints::CheckpointList,
    evidence::EvidenceViewer,
    history::{ArchivedHistory, RunHistory},
    labels::{RecordedCameras, count_label, recorded_at, timeline},
    progress::RunProgress,
    setup::RunSetup,
};
use crate::{
    analysis::{self, AnalysisContext, AnalysisTab},
    operator::OperatorState,
};
use dioxus::prelude::*;
use std::path::PathBuf;
use uuid::Uuid;

/// Recording selection, immutable run history, and the selected run's review workspace.
#[component]
pub fn Evaluation() -> Element {
    let operator = use_context::<Signal<OperatorState>>();
    let selected = {
        let operator = operator.read();
        operator
            .selected_session_id
            .and_then(|id| {
                operator
                    .sessions
                    .iter()
                    .find(|row| row.stored.session.id == id)
            })
            .map(|row| {
                (
                    row.stored.session.id,
                    row.stored.directory.clone(),
                    row.stored.session.start_utc_ms,
                    row.stored.session.end_offset.as_millis() as u64,
                    row.stored.session.cameras.clone(),
                )
            })
    };
    rsx! {
        if let Some((session_id, directory, start_ms, duration_ms, cameras)) = selected {
            SelectedRecording {
                key: "{session_id}",
                session_id,
                directory,
                start_ms,
                duration_ms,
                cameras,
            }
        } else {
            super::recordings::Recordings {}
        }
    }
}

#[component]
fn SelectedRecording(
    session_id: Uuid,
    directory: PathBuf,
    start_ms: i64,
    duration_ms: u64,
    cameras: Vec<backend::session::SessionCamera>,
) -> Element {
    let camera_count = count_label(cameras.len(), "camera");
    use_context_provider(move || RecordedCameras(cameras));
    let context = use_context::<AnalysisContext>();
    let work_in_progress =
        use_memo(move || context.state.read().session_work_in_progress(session_id));
    use_effect(use_reactive((&directory,), move |(directory,)| {
        let _ = work_in_progress();
        analysis::load_session(context, session_id, directory, false)
    }));
    let (selected_run, exercise_name, loading, error, directory_matches) = context
        .state
        .read()
        .sessions
        .get(&session_id)
        .map(|session| {
            (
                session.selected_run_id,
                session
                    .selected_run_id
                    .and_then(|id| session.runs.get(&id))
                    .filter(|entry| entry.available && session.directory == directory)
                    .map(|entry| entry.snapshot.inputs.exercise.name.clone()),
                session.loading,
                session.error.clone(),
                session.directory == directory,
            )
        })
        .unwrap_or((None, None, false, None, true));
    rsx! {
        header { class: "flex flex-col items-start gap-2",
            button {
                id: "analysis-back",
                class: "btn btn-ghost btn-sm",
                onclick: {
                    let mut state = context.state;
                    move |_| state.write().tab = AnalysisTab::Recordings
                },
                "‹ Recordings"
            }
            h1 { {exercise_name.as_deref().unwrap_or("Recording")} }
            p { class: "text-sm opacity-70", "{recorded_at(start_ms)} · {camera_count} · {timeline(duration_ms)}" }
        }
        if !directory_matches && work_in_progress() {
            p { role: "status",
                "Waiting for current analysis or review to finish before loading this recording folder."
            }
        } else if loading || !directory_matches {
            p { role: "status", "Loading saved runs..." }
        }
        if let Some(error) = error {
            p { class: "alert alert-error", role: "alert", "{error}" }
        }
        if directory_matches {
            RunHistory { session_id, directory }
            for run_id in selected_run {
                SelectedRun { key: "{run_id}", session_id, run_id }
            }
            if selected_run.is_none() && !loading {
                RunSetup { session_id }
            }
            ArchivedHistory { session_id }
        }
    }
}

#[component]
fn SelectedRun(session_id: Uuid, run_id: Uuid) -> Element {
    let context = use_context::<AnalysisContext>();
    let cameras = use_context::<RecordedCameras>();
    let page = context.state.read();
    let Some(entry) = page
        .sessions
        .get(&session_id)
        .and_then(|s| s.runs.get(&run_id))
        .filter(|entry| entry.available)
    else {
        return rsx! {};
    };
    let snapshot = &entry.snapshot;
    rsx! {
        section {
            class: "flex min-w-0 flex-col gap-4",
            aria_label: "Saved run review",
            if snapshot.checkpoint.stage == backend::analysis::RunStage::Ready {
                div { class: "flex flex-wrap items-center gap-3",
                    h2 { "Checkpoint review" }
                    span { class: "text-sm opacity-70", "Revision {snapshot.inputs.exercise.edit_version}" }
                    span { class: "badge badge-success",
                        if snapshot.all_checkpoints_reviewed() { "Reviewed" } else { "Ready for review" }
                    }
                }
                div { class: "grid items-start gap-4 min-[851px]:grid-cols-[minmax(13rem,0.57fr)_minmax(0,1.52fr)]",
                    CheckpointList { session_id, run_id }
                    // The keyed list resets the native player and inputs on a checkpoint switch.
                    for criterion_id in entry.selected_criterion {
                        EvidenceViewer { key: "{criterion_id}", session_id, run_id, criterion_id }
                    }
                }
                super::assessment::OverallAssessment { session_id, run_id }
            } else {
                RunProgress { session_id, run_id }
            }
            details { class: "rounded-box border border-base-300 p-3 text-sm",
                summary { class: "cursor-pointer font-medium", "Analysis details" }
                if snapshot.checkpoint.stage == backend::analysis::RunStage::Ready {
                    RunProgress { session_id, run_id }
                }
                {super::review_history::previous_decisions(snapshot, &cameras)}
                super::configuration::FrozenExercise { exercise: snapshot.inputs.exercise.clone() }
                super::run_settings::FrozenRunSettings {
                    model: snapshot.inputs.model.clone(),
                    execution: snapshot.inputs.execution.clone(),
                    evidence: snapshot.inputs.evidence_policy.clone(),
                }
            }
        }
    }
}
