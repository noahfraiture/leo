//! Lightweight recording-inbox projection of the latest saved run.
use super::{
    CriterionAssessment, HumanCorrection, OperatorReview, RunError, RunResult, RunSnapshot,
    RunStage, RunStore,
    history::{RunFolder, discover},
    review,
    store::{MAX_JSON_BYTES, read_json},
};
use crate::exercise::Checklist;
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::Path,
};
use uuid::Uuid;

/// The analysis information shown on one recording row before full history is opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboxRun {
    pub exercise_name: String,
    pub stage: RunStage,
    /// Every checkpoint has a current instructor judgment. The overall assessment is optional.
    pub reviewed: bool,
}

impl From<&RunSnapshot> for InboxRun {
    fn from(run: &RunSnapshot) -> Self {
        let exercise = &run.inputs.exercise;
        Self {
            exercise_name: exercise.name.clone(),
            stage: run.checkpoint.stage,
            reviewed: run.all_checkpoints_reviewed(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunHeader {
    schema_version: u8,
    id: Uuid,
    created_utc_ms: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InputHeader {
    exercise: ExerciseHeader,
    initial_evidence: RecordingHeader,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecordingHeader {
    session_id: Uuid,
}

#[derive(Deserialize)]
struct ExerciseHeader {
    name: String,
    checklist: Checklist,
}

#[derive(Deserialize)]
struct CheckpointHeader {
    stage: RunStage,
}

#[derive(Deserialize)]
struct Findings {
    assessments: Vec<CriterionAssessment>,
}

impl RunStore {
    /// Summarize the newest saved run without opening recording media or provider responses.
    pub fn latest_inbox_run(&self, session_id: Uuid) -> RunResult<Option<InboxRun>> {
        let mut candidates = Vec::new();
        let mut unavailable = false;
        for folder in discover(self)? {
            let RunFolder::Canonical { id, path } = folder else {
                unavailable = true;
                continue;
            };
            match read_header::<RunHeader>(&path.join("inputs.json")) {
                Ok(header) if header.id == id && header.schema_version == 2 => {
                    candidates.push((header.created_utc_ms, id, path));
                }
                _ => unavailable = true,
            }
        }
        // Inspect the larger exercise header only until we find this recording's latest run.
        candidates.sort_unstable();
        for (_, id, directory) in candidates.into_iter().rev() {
            let frozen: InputHeader = read_header(&directory.join("inputs.json"))?;
            if frozen.initial_evidence.session_id != session_id {
                unavailable = true;
                continue;
            }
            let exercise = frozen.exercise;
            let CheckpointHeader { stage } = read_header(&directory.join("checkpoint.json"))?;
            let reviewed = stage == RunStage::Ready
                && all_checkpoints_reviewed(&directory, id, &exercise.checklist)?;
            return Ok(Some(InboxRun {
                exercise_name: exercise.name,
                stage,
                reviewed,
            }));
        }
        if unavailable {
            return Err(RunError::Invalid("Saved analysis is unavailable".into()));
        }
        Ok(None)
    }
}

fn all_checkpoints_reviewed(
    directory: &Path,
    run_id: Uuid,
    checklist: &Checklist,
) -> RunResult<bool> {
    let review_path = directory.join("operator-review.json");
    if checklist.criteria.is_empty() || !review_path.try_exists()? {
        return Ok(false);
    }
    let review: OperatorReview = read_json(&review_path)?;
    // Appended decisions supersede earlier marks for the same checkpoint.
    let latest_marks: std::collections::HashMap<_, _> = review
        .marks
        .iter()
        .map(|mark| (mark.criterion_id, &mark.basis))
        .collect();
    if !checklist
        .criteria
        .iter()
        .all(|c| latest_marks.contains_key(&c.id))
    {
        return Ok(false);
    }
    let findings: Findings = read_header(&directory.join("checkpoint.json"))?;
    let corrections_path = directory.join("review.json");
    let corrections: Vec<HumanCorrection> = if corrections_path.try_exists()? {
        read_json(&corrections_path)?
    } else {
        Vec::new()
    };
    Ok(checklist.criteria.iter().all(|c| {
        review::finding_basis(run_id, c.id, &findings.assessments, &corrections)
            .is_ok_and(|basis| &basis == latest_marks[&c.id])
    }))
}

/// Leo writes identity, exercise and stage near the top of its pretty-printed JSON. Try complete
/// outer fields first. For another valid layout, stream the projection, skipping unrelated values.
fn read_header<T: DeserializeOwned>(path: &Path) -> RunResult<T> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_JSON_BYTES {
        return Err(RunError::Invalid("Invalid analysis file".into()));
    }
    let mut input = BufReader::new(File::open(path)?.take(MAX_JSON_BYTES + 1));
    let mut head = (&mut input).take(32 * 1024);
    let mut fields = Vec::new();
    loop {
        let start = fields.len();
        if head.read_until(b'\n', &mut fields)? == 0 {
            break;
        }
        let line = &fields[start..];
        if !line.ends_with(b",\n") {
            continue;
        }
        // sessionId opens initialEvidence. Close both objects before its large frame arrays.
        let ending = if line.starts_with(b"    \"sessionId\": ") {
            b"}}"
        } else if line.starts_with(b"  ") && !line[2].is_ascii_whitespace() {
            b"}\n"
        } else {
            continue;
        };
        let comma = fields.len() - 2;
        fields[comma..].copy_from_slice(ending);
        if let Ok(value) = serde_json::from_slice(&fields) {
            return Ok(value);
        }
        fields[comma..].copy_from_slice(b",\n");
    }
    Ok(serde_json::from_reader(fields.as_slice().chain(input))?)
}
