//! One independent look at additional recorded frames around the original citations.
use super::{RunError, RunResult, jobs, model::*};
use crate::analysis::{
    CandidateFrame, EvidenceInterval, EvidenceManifest, evidence::plan_additional_frames,
};
use std::collections::{HashMap, HashSet};

/// Plan a bounded request before changing any checkpoint state.
fn plan_recheck(
    inputs: &RunInputs,
    evidence: &EvidenceManifest,
    assessment: &CriterionAssessment,
) -> RunResult<(JobRecord, Vec<CandidateFrame>)> {
    let criterion_id = assessment.criterion_id;
    let required = &assessment.initial.evidence_ids;
    let cited = required
        .iter()
        .map(|id| {
            evidence
                .frame(id)
                .ok_or_else(|| RunError::Invalid("Unknown candidate frame".into()))
        })
        .collect::<RunResult<Vec<_>>>()?;
    let Some(start) = cited.iter().map(|frame| frame.session_offset_ms).min() else {
        return Err(RunError::Invalid(
            "The first pass did not locate a recording interval to check.".into(),
        ));
    };
    let end = cited
        .iter()
        .map(|frame| frame.session_offset_ms)
        .max()
        .unwrap();
    let start = start.saturating_sub(2_000);
    let end = end.saturating_add(2_000).min(evidence.duration_ms);
    if end <= start || end - start > 60_000 {
        return Err(RunError::Invalid(
            "The evidence spans more than one bounded episode. Review it manually.".into(),
        ));
    }
    let references = super::examples::for_checkpoint(&inputs.exercise, Some(criterion_id)).count();
    let capacity = inputs.model.profile.image_limit.saturating_sub(references);
    if capacity <= required.len() {
        return Err(RunError::Invalid("No room for additional images without dropping original evidence. Review manually or use a new run with a larger image limit.".into()));
    }
    let mut cameras = cited
        .iter()
        .map(|frame| frame.camera_id)
        .collect::<Vec<_>>();
    cameras.sort_unstable();
    cameras.dedup();
    let intervals = cameras
        .into_iter()
        .map(|camera_id| EvidenceInterval {
            camera_id,
            start_ms: start,
            end_ms: end,
        })
        .collect::<Vec<_>>();
    let (frame_ids, missing) = plan_recheck_frames(
        &inputs.initial_evidence,
        evidence,
        cited,
        &intervals,
        (capacity - required.len()).min(128),
    )?;
    let job = jobs::record(inputs, JobKind::Recheck, Some(criterion_id), frame_ids)?;
    Ok((job, missing))
}

/// Each criterion samples the same frozen baseline, even if an earlier closer look covered it.
/// Return the ordered citations and just the frames missing from the current checkpoint.
fn plan_recheck_frames(
    initial: &EvidenceManifest,
    checkpoint: &EvidenceManifest,
    cited: Vec<&CandidateFrame>,
    intervals: &[EvidenceInterval],
    budget: usize,
) -> RunResult<(Vec<String>, Vec<CandidateFrame>)> {
    let mut baseline: Vec<_> = initial.frames.iter().collect();
    baseline.sort_by_key(|frame| (frame.session_offset_ms, frame.camera_id));
    // Frozen frames take precedence over checkpoint-only citations. With duplicate IDs,
    // the first frame on the frozen timeline is the one the original plan resolves.
    let available: HashMap<_, _> = cited
        .iter()
        .copied()
        .chain(baseline.iter().rev().copied())
        .map(|frame| (frame.id.as_str(), frame))
        .collect();
    let extra =
        plan_additional_frames(initial, intervals, budget, |id| available.contains_key(id))?;
    if extra.is_empty() {
        return Err(RunError::Invalid(
            "No additional recorded images are available in this episode".into(),
        ));
    }
    let mut requested: Vec<_> = cited
        .iter()
        .map(|frame| available[frame.id.as_str()])
        .chain(&extra)
        .collect();
    requested.sort_by_key(|frame| (frame.session_offset_ms, frame.camera_id));
    let frame_ids = requested
        .into_iter()
        .map(|frame| frame.id.clone())
        .collect();

    // A resumed checkpoint can lack even an original frame. Keep the existing identity
    // wherever present, and restore the first planned frame for each missing ID.
    let mut present: HashSet<_> = checkpoint
        .frames
        .iter()
        .map(|frame| frame.id.as_str())
        .collect();
    let missing = baseline
        .into_iter()
        .chain(&extra)
        .filter(|frame| present.insert(frame.id.as_str()))
        .cloned()
        .collect();
    Ok((frame_ids, missing))
}

pub fn queue_automatic(snapshot: &mut RunSnapshot) {
    if !snapshot.inputs.evidence_policy.automatic_recheck {
        return;
    }
    let checkpoint = &mut snapshot.checkpoint;
    for assessment in &mut checkpoint.assessments {
        if assessment.initial.judgment != Judgment::CannotVerify
            || assessment.policy_issue().is_some()
            || assessment.recheck_note.is_some()
            || checkpoint.jobs.iter().any(|job| {
                job.kind == JobKind::Recheck && job.criterion_id == Some(assessment.criterion_id)
            })
        {
            continue;
        }
        match plan_recheck(&snapshot.inputs, &checkpoint.evidence, assessment) {
            Ok((job, missing)) => {
                checkpoint.evidence.frames.extend(missing);
                checkpoint
                    .evidence
                    .frames
                    .sort_by_key(|frame| (frame.session_offset_ms, frame.camera_id));
                checkpoint.jobs.push(job);
                checkpoint.stage = RunStage::Rechecking;
            }
            Err(error) => assessment.recheck_note = Some(error.to_string()),
        }
    }
}
