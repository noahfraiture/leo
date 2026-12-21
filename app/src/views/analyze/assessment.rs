use crate::analysis::{self, AnalysisContext};
use backend::analysis::StudentOutcome;
use dioxus::prelude::*;
use uuid::Uuid;

/// Optional overall assessment, bound to this run's saved checkpoint decisions.
#[component]
pub fn OverallAssessment(session_id: Uuid, run_id: Uuid) -> Element {
    let context = use_context::<AnalysisContext>();
    let mut state = context.state;
    let page = state.read();
    let Some(session) = page.sessions.get(&session_id) else {
        return rsx! {};
    };
    let Some(entry) = session.runs.get(&run_id) else {
        return rsx! {};
    };
    let snapshot = &entry.snapshot;
    let reviewed = snapshot
        .inputs
        .exercise
        .checklist
        .criteria
        .iter()
        .filter(|c| snapshot.is_reviewed(c.id))
        .count();
    let count = snapshot.inputs.exercise.checklist.criteria.len();
    let saved = snapshot.current_student_assessment();
    let Some(draft) = entry.assessment_draft() else {
        return rsx! {};
    };
    let basis = draft.basis;
    let stale = snapshot.assessment_edit_basis().ok().as_ref() != Some(&basis);
    // Saving a checkpoint changes the version that an overall edit is based on.
    let editing_disabled = stale
        || reviewed != count
        || entry.saving_review
        || !entry.drafts.is_empty()
        || session.is_loading();
    rsx! {
        section {
            class: "panel bg-transparent",
            aria_label: "Review summary",
            if let Some(error) = &entry.review_error {
                p { role: "alert", class: "alert alert-error", "{error}" }
            }
            div { class: "flex flex-wrap items-center justify-between gap-2",
                h3 { class: "font-semibold",
                    if reviewed == count {
                        "Checkpoint review complete"
                    } else {
                        "Review summary"
                    }
                }
                span { class: "text-sm", "{reviewed} of {count} reviewed" }
            }
            if let Some(assessment) = saved {
                p { role: "status", class: "mt-2 text-sm",
                    "Overall decision: {outcome_label(assessment.outcome)}"
                }
            } else if !snapshot.operator_review.assessments.is_empty() {
                p { class: "mt-2 text-sm text-warning",
                    "Checkpoint decisions have changed since the last overall assessment."
                }
            }
            details { id: "overall-assessment", class: "mt-3",
                summary { class: "cursor-pointer text-sm font-medium", "Overall assessment (optional)" }
                if reviewed != count {
                    p { class: "mt-2 text-sm", "Review each checkpoint to save an overall decision." }
                } else if !entry.drafts.is_empty() {
                    p { class: "mt-2 text-sm", "Save pending checkpoint edits first." }
                }
                if stale {
                    p { class: "text-warning",
                        "The reviewed checkpoints or saved assessment changed while you were editing."
                    }
                    button {
                        class: "btn btn-outline btn-sm",
                        onclick: move |_| {
                            if let Some(entry) = state.write().review_entry_mut(session_id, run_id)
                            {
                                entry.assessment_edit = None;
                                entry.review_error = None;
                            }
                        },
                        "Use saved assessment"
                    }
                }
                label { class: "form-control max-w-sm",
                    span { class: "label", "Student outcome" }
                    select {
                        id: "student-outcome",
                        class: "select select-bordered",
                        disabled: editing_disabled,
                        onchange: {
                            let basis = basis.clone();
                            move |event| {
                                if let Some(entry) = state.write().review_entry_mut(session_id, run_id)
                                {
                                    entry
                                        .edit_assessment(
                                            &basis,
                                            |draft| {
                                                draft.outcome = match event.value().as_str() {
                                                    "pass" => StudentOutcome::Pass,
                                                    "practice" => StudentOutcome::NeedsPractice,
                                                    _ => StudentOutcome::NeedsEvidence,
                                                };
                                            },
                                        );
                                }
                            }
                        },
                        for (v, outcome) in [
                            ("evidence", StudentOutcome::NeedsEvidence),
                            ("practice", StudentOutcome::NeedsPractice),
                            ("pass", StudentOutcome::Pass),
                        ]
                        {
                            option { value: v, selected: draft.outcome == outcome,
                                "{outcome_label(outcome)}"
                            }
                        }
                    }
                }
                super::judgment::ReviewComment {
                    id: "student-note", label: "Overall comment (optional)",
                    basis: basis.clone(), text: draft.note, disabled: editing_disabled,
                    oninput: {
                        let basis = basis.clone();
                        move |value| {
                            if let Some(entry) = state.write().review_entry_mut(session_id, run_id) {
                                entry.edit_assessment(&basis, |d| d.note = value);
                            }
                        }
                    }
                }
                button {
                    id: "student-save",
                    class: "btn btn-primary btn-sm mt-2",
                    disabled: editing_disabled || entry.assessment_draft_is_saved(),
                    onclick: move |_| analysis::save_review(context, session_id, run_id, None, &basis),
                    "Save overall assessment"
                }
            }
        }
    }
}

pub fn outcome_label(outcome: StudentOutcome) -> &'static str {
    match outcome {
        StudentOutcome::Pass => "Pass",
        StudentOutcome::NeedsPractice => "Needs further practice",
        StudentOutcome::NeedsEvidence => "Need more evidence",
    }
}
