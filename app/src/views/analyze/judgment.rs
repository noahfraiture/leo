use super::labels::{judgment_label, timestamp};
use crate::analysis::{self, AnalysisContext, PlaybackCommand};
use backend::analysis::Judgment;
use dioxus::prelude::*;
use uuid::Uuid;

/// A single save records the instructor's judgment and supporting moment for this checkpoint.
#[component]
pub fn JudgmentEditor(session_id: Uuid, run_id: Uuid, criterion_id: Uuid) -> Element {
    let context = use_context::<AnalysisContext>();
    let mut state = context.state;
    let page = state.read();
    let Some(session) = page.sessions.get(&session_id) else {
        return rsx! {};
    };
    let Some(entry) = session.runs.get(&run_id) else {
        return rsx! {};
    };
    let Some(draft) = entry.checkpoint_draft(criterion_id) else {
        return rsx! {};
    };
    let stale = entry.snapshot.criterion_basis(criterion_id).as_ref().ok() != Some(&draft.basis);
    let disabled = entry.saving_review || stale || session.is_loading();
    let reviewed = entry.snapshot.is_reviewed(criterion_id);
    let last = !entry
        .snapshot
        .inputs
        .exercise
        .checklist
        .criteria
        .iter()
        .any(|c| c.id != criterion_id && !entry.snapshot.is_reviewed(c.id));
    let basis = draft.basis;
    rsx! {
        section {
            class: "flex flex-col items-start gap-2",
            aria_label: "Your judgment",
            h4 { class: "font-semibold", "Your judgment" }
            div {
                class: "join flex flex-wrap",
                role: "group",
                aria_label: "Checkpoint judgment",
                for (judgment, code) in [
                    (Judgment::Met, "met"),
                    (Judgment::NotMet, "unmet"),
                    (Judgment::CannotVerify, "unknown"),
                ]
                {
                    button {
                        class: if draft.decision.judgment == judgment { "btn btn-primary join-item btn-sm" } else { "btn join-item btn-sm" },
                        "data-judgment": code,
                        aria_pressed: draft.decision.judgment == judgment,
                        disabled,
                        onclick: {
                            let basis = basis.clone();
                            move |_| {
                                state
                                    .write()
                                    .edit_checkpoint(
                                        session_id,
                                        run_id,
                                        criterion_id,
                                        &basis,
                                        |d| d.judgment = judgment,
                                    )
                            }
                        },
                        "{judgment_label(judgment)}"
                    }
                }
            }
            ReviewComment {
                id: "correction-reason", label: "Comment (optional)",
                basis: basis.clone(), text: draft.decision.comment, disabled,
                oninput: {
                    let basis = basis.clone();
                    move |value| state.write().edit_checkpoint(session_id, run_id, criterion_id, &basis, |d| d.comment=value)
                }
            }
            if let Some(ms) = draft.decision.timestamp_ms {
                div { class: "flex items-center gap-2",
                    button {
                        id: "review-moment",
                        class: "btn btn-outline btn-sm",
                        onclick: move |_| PlaybackCommand::Seek(ms).send(context, session_id, run_id),
                        "Pinned at {timestamp(ms)}"
                    }
                    button {
                        class: "btn btn-ghost btn-sm",
                        disabled,
                        onclick: {
                            let basis = basis.clone();
                            move |_| {
                                state
                                    .write()
                                    .edit_checkpoint(
                                        session_id,
                                        run_id,
                                        criterion_id,
                                        &basis,
                                        |d| d.timestamp_ms = None,
                                    )
                            }
                        },
                        "Remove timestamp"
                    }
                }
            }
            if stale {
                p { class: "text-sm text-warning", "This finding changed while you were editing." }
                button {
                    class: "btn btn-outline btn-sm",
                    onclick: move |_| {
                        if let Some(entry) = state.write().selected_run_mut(session_id, run_id)
                        {
                            entry.drafts.remove(&criterion_id);
                            entry.review_error = None;
                        }
                    },
                    "Use saved review"
                }
            }
            div { class: "flex items-center gap-2",
                button {
                    id: "analysis-save-review",
                    class: "btn btn-primary",
                    disabled,
                    onclick: move |_| analysis::save_checkpoint(
                        context,
                        session_id,
                        run_id,
                        criterion_id,
                        basis.clone(),
                    ),
                    if last {
                        "Save review"
                    } else {
                        "Save and next"
                    }
                }
                if entry.saving_review {
                    span { role: "status", "Saving…" }
                } else if reviewed && !entry.drafts.contains_key(&criterion_id) {
                    span { class: "text-sm text-success", role: "status", "Reviewed" }
                }
            }
        }
    }
}

/// Remount the native textarea when its saved version changes, while preserving live typing.
#[component]
pub fn ReviewComment(
    id: &'static str,
    label: &'static str,
    basis: String,
    text: String,
    disabled: bool,
    oninput: EventHandler<String>,
) -> Element {
    rsx! {
        for version in [basis.as_str()] {
            label { key: "{version}", class: "form-control w-full max-w-2xl",
                span { class: "label", "{label}" }
                textarea {
                    id, class: "textarea textarea-bordered", rows: 2, disabled,
                    initial_value: text.clone(),
                    oninput: move |event| oninput.call(event.value()),
                }
            }
        }
    }
}
