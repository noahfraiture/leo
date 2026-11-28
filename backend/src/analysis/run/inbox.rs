//! Lightweight recording-inbox projection of the latest saved run.
use super::{
    CriterionAssessment, HumanCorrection, OperatorReview, RunError, RunResult, RunSnapshot,
    RunStage, RunStore, review,
    store::{MAX_JSON_BYTES, read_json, require_directory},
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
struct FrozenExercise {
    exercise: ExerciseHeader,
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
    pub fn latest_inbox_run(&self) -> RunResult<Option<InboxRun>> {
        let root = self.session_directory.join("analyses");
        if !root.try_exists()? {
            return Ok(None);
        }
        require_directory(&root)?;
        let mut latest = None;
        let mut unavailable = false;
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(id) = name.to_str().and_then(|name| Uuid::parse_str(name).ok()) else {
                continue;
            };
            if name != id.to_string().as_str() || !entry.file_type()?.is_dir() {
                unavailable = true;
                continue;
            }
            match read_header::<RunHeader>(&entry.path().join("inputs.json")) {
                Ok(header) if header.id == id && header.schema_version == 2 => {
                    latest = latest.max(Some((header.created_utc_ms, id)));
                }
                _ => unavailable = true,
            }
        }
        match latest {
            Some((_, id)) => {
                let directory = root.join(id.to_string());
                let FrozenExercise { exercise } = read_header(&directory.join("inputs.json"))?;
                let CheckpointHeader { stage } = read_header(&directory.join("checkpoint.json"))?;
                let reviewed = stage == RunStage::Ready
                    && all_checkpoints_reviewed(&directory, id, &exercise.checklist)?;
                Ok(Some(InboxRun {
                    exercise_name: exercise.name,
                    stage,
                    reviewed,
                }))
            }
            None if unavailable => Err(RunError::Invalid("Saved analysis is unavailable".into())),
            None => Ok(None),
        }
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
    let mut start = 0;
    while head.read_until(b'\n', &mut fields)? != 0 {
        let line = &fields[start..];
        if line.starts_with(b"  ")
            && line.get(2).is_some_and(|c| !c.is_ascii_whitespace())
            && line.ends_with(b",\n")
        {
            let comma = fields.len() - 2;
            fields[comma] = b'}';
            if let Ok(value) = serde_json::from_slice(&fields) {
                return Ok(value);
            }
            fields[comma] = b',';
        }
        start = fields.len();
    }
    Ok(serde_json::from_reader(fields.as_slice().chain(input))?)
}
