use super::labels::{stage_label, timestamp};
use crate::{
    analysis::{self, AnalysisContext},
    inference::{DesktopModels, InferenceGate},
    operator::{OperatorState, SessionRunState},
};
use backend::analysis::{AnalysisWarning, JobKind, JobState, RunStage};
use dioxus::prelude::*;
use uuid::Uuid;

/// Shows the current stage, resumable failures and a compact request log for diagnosis.
#[component]
pub fn RunProgress(session_id: Uuid, run_id: Uuid) -> Element {
    let context = use_context::<AnalysisContext>();
    let operator = use_context::<Signal<OperatorState>>();
    let models = use_context::<DesktopModels>();
    let gate = use_context::<InferenceGate>();
    let page = context.state.read();
    let current = page
        .active
        .as_ref()
        .is_some_and(|active| active.session_id == session_id && active.run_id == Some(run_id));
    let detail = gate
        .active
        .read()
        .as_ref()
        .filter(|_| current)
        .and_then(|activity| activity.detail.clone());
    let busy = gate.active.read().is_some();
    let session = page.sessions.get(&session_id);
    let disabled = busy
        || !matches!(operator.read().session, SessionRunState::Idle)
        || session.is_none_or(|s| s.loading || s.runs.get(&run_id).is_none_or(|r| r.saving_review));
    let Some(entry) = session.and_then(|s| s.runs.get(&run_id)) else {
        return rsx! {};
    };
    let checkpoint = &entry.snapshot.checkpoint;
    let total = checkpoint.jobs.len();
    let complete = checkpoint
        .jobs
        .iter()
        .filter(|j| j.state == JobState::Complete)
        .count();
    rsx! {
        section {
            class: "panel flex w-full max-w-3xl flex-col gap-3",
            aria_label: "Analysis run progress",
            h3 { class: "font-semibold", role: "status", "{stage_label(checkpoint.stage)}" }
            if checkpoint.stage != RunStage::Ready {
                progress {
                    class: "progress progress-primary w-full",
                    value: complete,
                    max: total.max(1),
                    aria_label: "Completed requests",
                }
                p { class: "text-sm", "{complete} of {total} requests complete" }
                if let Some(detail) = detail {
                    p { role: "status", class: "text-sm", "{detail}" }
                }
                if let Some(error) = &checkpoint.error {
                    p { role: "alert", class: "alert alert-warning", "{error}" }
                }
                if let Err(error) = entry.snapshot.inputs.check_execution_version() {
                    p { class: "text-sm", "{error}" }
                } else if current {
                    PauseAnalysis { session_id, run_id: Some(run_id) }
                } else if !busy {
                    button {
                        id: "analysis-resume",
                        class: "btn btn-outline self-start",
                        disabled,
                        onclick: move |_| analysis::resume(
                            context,
                            operator,
                            models.clone(),
                            gate,
                            session_id,
                            run_id,
                        ),
                        "Resume analysis"
                    }
                }
            }
            details {
                summary { class: "cursor-pointer font-medium", "Activity log" }
                ul { class: "mt-2 max-h-48 overflow-y-auto text-sm",
                    for (index, job) in checkpoint.jobs.iter().enumerate() {
                        li {
                            key: "{job.id}",
                            class: "border-b border-base-300 py-1",
                            "{index+1}. "
                            match job.kind {
                                JobKind::Scan => rsx! { "Scan student footage" },
                                JobKind::Consolidate => rsx! { "Combine checkpoint findings" },
                                JobKind::Recheck => rsx! { "Review additional footage" },
                            }
                            " · "
                            match &job.state {
                                JobState::Complete => rsx! { "Complete" },
                                JobState::Running => rsx! { "Running" },
                                JobState::Pending => rsx! { "Pending" },
                                JobState::Failed { message } => rsx! { "Failed: {message}" },
                            }
                            for failure in &job.failures {
                                if !matches!(job.state, JobState::Failed { .. }) {
                                    p { class: "text-warning", "Previous attempt: {failure}" }
                                }
                            }
                        }
                    }
                }
            }
            for warning in &checkpoint.evidence.warnings {
                match warning {
                    AnalysisWarning::RecordingGap { camera_id, start_offset_ms, end_offset_ms } => {
                        rsx! {
                            p { class: "text-sm text-warning",
                                "Camera {camera_id} has a recording gap from {timestamp(*start_offset_ms)} to {timestamp(*end_offset_ms)}."
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Bind the button to a single execution, including the preparation before it has a saved run ID.
#[component]
pub fn PauseAnalysis(session_id: Uuid, run_id: Option<Uuid>) -> Element {
    let AnalysisContext { mut state } = use_context();
    let page = state.read();
    let Some(active) = page
        .active
        .as_ref()
        .filter(|a| a.session_id == session_id && a.run_id == run_id)
    else {
        return rsx! {};
    };
    let token = active.token;
    let pausing = active.pause.is_cancelled();
    rsx! {
        button {
            id: "analysis-pause",
            class: "btn btn-outline self-start",
            disabled: pausing,
            onclick: move |_| {
                if let Some(active) = state.write().active.as_ref().filter(|a| a.token == token) {
                    active.pause.cancel();
                }
            },
            if pausing && run_id.is_none() {
                "Saving the new run before pausing…"
            } else if pausing {
                "Pausing…"
            } else {
                "Pause analysis"
            }
        }
    }
}
