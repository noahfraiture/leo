//! Read-only earlier instructor decisions from the selected run.
use super::{
    assessment::outcome_label,
    citations::{CitationLinks, citation_labels},
    labels::{RecordedCameras, judgment_label, recorded_at, timestamp},
};
use backend::analysis::RunSnapshot;
use dioxus::prelude::*;
use std::collections::HashSet;
use uuid::Uuid;

/// Current decisions live in the review form. Show older entries only when there is history to inspect.
pub fn previous_decisions(snapshot: &RunSnapshot, cameras: &RecordedCameras) -> Element {
    let mut seen = HashSet::new();
    let previous: Vec<_> = snapshot
        .operator_review
        .marks
        .iter()
        .rev()
        .filter(|mark| {
            let latest = seen.insert(mark.criterion_id);
            mark.decision.is_some() && (!latest || !snapshot.is_reviewed(mark.criterion_id))
        })
        .collect();
    let mut assessments = snapshot.operator_review.assessments.as_slice();
    if snapshot.current_student_assessment().is_some() {
        assessments = &assessments[..assessments.len() - 1];
    }
    if previous.is_empty() && assessments.is_empty() && snapshot.corrections.is_empty() {
        return rsx! {};
    }

    let session_id = snapshot.inputs.initial_evidence.session_id;
    let run_id = snapshot.inputs.id;
    let title = |id: Uuid| {
        snapshot
            .inputs
            .exercise
            .checklist
            .criteria
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.display_title())
            .unwrap_or("Checkpoint")
    };
    rsx! {
        details { class: "panel bg-transparent p-3 text-sm",
            summary { "Instructor decision history" }
            ul { class: "divide-y divide-base-300",
                for assessment in assessments.iter().rev() {
                    li { class: "py-2",
                        p { class: "font-medium",
                            "Overall assessment · {outcome_label(assessment.outcome)}"
                        }
                        p { class: "opacity-70", "{recorded_at(assessment.created_utc_ms as i64)}" }
                        if !assessment.note.is_empty() {
                            p { "{assessment.note}" }
                        }
                    }
                }
                for mark in previous {
                    if let Some(decision) = &mark.decision {
                        li { class: "py-2",
                            p { class: "font-medium",
                                "{title(mark.criterion_id)} · {judgment_label(decision.judgment)}"
                            }
                            p { class: "opacity-70", "{recorded_at(mark.created_utc_ms as i64)}" }
                            if !decision.comment.is_empty() {
                                p { "{decision.comment}" }
                            }
                            if let Some(ms) = decision.timestamp_ms {
                                p { "Pinned at {timestamp(ms)}" }
                            }
                        }
                    }
                }
                for correction in snapshot.corrections.iter().rev() {
                    li { class: "py-2",
                        p { class: "font-medium",
                            "{title(correction.criterion_id)} · {judgment_label(correction.judgment)}"
                        }
                        p { class: "opacity-70", "{recorded_at(correction.created_utc_ms as i64)}" }
                        p { "{correction.reason}" }
                        if correction.uses_outside_information {
                            p { "The instructor used information outside the recording." }
                        }
                        if !correction.evidence_ids.is_empty() {
                            CitationLinks {
                                session_id,
                                run_id,
                                citations: citation_labels(snapshot, &correction.evidence_ids, cameras),
                            }
                        }
                    }
                }
            }
        }
    }
}
