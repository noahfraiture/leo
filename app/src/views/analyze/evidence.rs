use super::{
    citations::{CitedClips, cited_clips},
    footage::SynchronizedFootage,
    judgment::JudgmentEditor,
    labels::{judgment_class, judgment_label},
    references::InstructorReferences,
};
use crate::analysis::AnalysisContext;
use backend::analysis::Judgment;
use dioxus::prelude::*;
use uuid::Uuid;

/// Footage, model evidence and the instructor's decision for the selected checkpoint.
#[component]
pub fn EvidenceViewer(session_id: Uuid, run_id: Uuid, criterion_id: Uuid) -> Element {
    let AnalysisContext { mut state } = use_context();
    let page = state.read();
    let Some(session) = page.sessions.get(&session_id) else {
        return rsx! {};
    };
    let Some(entry) = session.runs.get(&run_id) else {
        return rsx! {};
    };
    let snapshot = &entry.snapshot;
    let Some((index, checkpoint)) = snapshot
        .inputs
        .exercise
        .checklist
        .criteria
        .iter()
        .enumerate()
        .find(|(_, c)| c.id == criterion_id)
    else {
        return rsx! {};
    };
    let Some(finding) = snapshot
        .checkpoint
        .assessments
        .iter()
        .find(|a| a.criterion_id == criterion_id)
    else {
        return rsx! {
            p { role: "status", "No finding is available for this checkpoint." }
        };
    };
    let Some(draft) = entry.checkpoint_draft(criterion_id) else {
        return rsx! {};
    };
    let evidence = &snapshot.checkpoint.evidence;
    let clips = cited_clips(evidence, &finding.evidence_ids);
    let (start_ms, clip_end_ms) = match (draft.decision.timestamp_ms, clips.first()) {
        (Some(pin), _) => (pin, None),
        (None, Some(clip)) => (clip.start, Some(clip.end)),
        (None, None) => (0, None),
    };
    // Older analyses could request a second reading of a decisive finding.
    let disagreement = finding.recheck.as_ref().filter(|later| {
        finding.initial.judgment != Judgment::CannotVerify
            && later.judgment != finding.initial.judgment
    });
    let pin_basis = (!session.is_loading()
        && !entry.saving_review
        && snapshot.criterion_basis(criterion_id).ok().as_ref() == Some(&draft.basis))
    .then_some(draft.basis);
    // Older runs store the analysis error prefix even when skipping a closer look was expected.
    let skipped = finding
        .recheck_note
        .as_deref()
        .map(|note| note.strip_prefix("invalid analysis run: ").unwrap_or(note));
    rsx! {
        section {
            class: "panel flex flex-col gap-4",
            aria_label: "Checkpoint review",
            header {
                p { class: "text-sm opacity-70",
                    "Checkpoint {index+1} of {snapshot.inputs.exercise.checklist.criteria.len()}"
                }
                h3 { class: "text-lg font-semibold", "{checkpoint.display_title()}" }
                if !checkpoint.title.trim().is_empty() && checkpoint.text != checkpoint.title {
                    p { class: "text-sm", "{checkpoint.text}" }
                }
            }
            CitedClips { session_id, run_id, clips }
            SynchronizedFootage {
                session_id,
                run_id,
                start_ms,
                clip_end_ms,
                pin_basis,
                on_pin: move |(ms, basis): (u64, String)| {
                    state
                        .write()
                        .edit_checkpoint(
                            session_id,
                            run_id,
                            criterion_id,
                            &basis,
                            |d| d.timestamp_ms = Some(ms),
                        )
                },
            }
            section {
                class: "rounded-lg bg-base-200 p-3 text-sm",
                aria_label: "Model finding",
                div { class: "flex flex-wrap items-center gap-2",
                    h4 { class: "font-semibold", "Model finding" }
                    span { class: judgment_class(finding.judgment), "{judgment_label(finding.judgment)}" }
                }
                p { class: "mt-1", "{finding.reason}" }
                if finding.recheck.is_none() && let Some(reason) = skipped {
                    p { class: "mt-1", "Automatic closer look skipped. {reason}" }
                }
                if let Some(issue) = finding.policy_issue() {
                    p { class: "mt-1 text-warning", "Exercise needs clarification: {issue}" }
                }
                if let Some(later) = disagreement {
                    details { class: "mt-2",
                        summary { class: "cursor-pointer font-medium", "Conflicting observations" }
                        for observation in [&finding.initial, later] {
                            div { class: "mt-2 border-l-2 border-base-300 pl-2",
                                p { class: "font-medium", "{judgment_label(observation.judgment)}" }
                                p { "{observation.reason}" }
                                CitedClips { session_id, run_id, clips: cited_clips(evidence, &observation.evidence_ids) }
                            }
                        }
                    }
                }
            }
            InstructorReferences {
                session_id,
                run_id,
                criterion_id,
            }
            JudgmentEditor {
                session_id,
                run_id,
                criterion_id,
            }
        }
    }
}
