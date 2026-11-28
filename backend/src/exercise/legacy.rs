//! Reads the original source-based exercise format without carrying it into the authoring model.
use std::{collections::HashMap, path::Path};

use serde_json::Value;

use super::{Checklist, Error, Preparation, Result, persistence};

/// Both representations used schema 1. Old writers stored proposal fields even when null.
fn is_source_based(record: &Value) -> bool {
    let preparation = &record["preparation"];
    ["source", "proposal", "lastReview", "reviewedBasis"]
        .iter()
        .any(|key| preparation.get(key).is_some())
        || record["references"].as_array().is_some_and(|references| {
            references
                .iter()
                .any(|reference| reference.get("criterionIds").is_some())
        })
}

/// Keep the exact original before the first current-format save. The caller owns the draft lock.
pub fn archive_before_edit(path: &Path) -> Result<()> {
    let bytes = persistence::read_json_bytes(path)?;
    if is_source_based(&serde_json::from_slice(&bytes)?) {
        let archive = path.with_file_name(format!(
            "draft-original-{}.json",
            super::image::hash(&bytes)
        ));
        if archive.try_exists()? {
            if persistence::read_json_bytes(&archive)? != bytes {
                return Err(Error::Invalid(
                    "The archived original draft has changed".into(),
                ));
            }
        } else {
            persistence::write_bytes(&archive, &bytes, false)?;
        }
    }
    Ok(())
}

/// Old drafts allowed wording edits while publications required the original answer context to match.
pub enum ExerciseFile {
    Draft,
    Publication,
}

impl ExerciseFile {
    /// Return whether the record used the original question format, validating its own links first.
    pub fn validate_source_questions(
        self,
        bytes: &[u8],
        preparation: &Preparation,
    ) -> Result<bool> {
        let record: Value = serde_json::from_slice(bytes)?;
        if !is_source_based(&record) {
            return Ok(false);
        }
        let source = record["preparation"]
            .get("source")
            .filter(|value| !value.is_null())
            .unwrap_or(&record["checklist"]);
        let source: Checklist = serde_json::from_value(source.clone())?;
        let mut wording = HashMap::new();
        for item in source.criteria {
            if item.id.is_nil() || wording.insert(item.id, item.text).is_some() {
                return Err(Error::Invalid(
                    "Original checkpoint IDs must be nonempty and unique".into(),
                ));
            }
        }
        for question in &preparation.questions {
            let Some(original) = wording.get(&question.criterion_id) else {
                return Err(Error::Invalid(
                    "A saved question has no original checkpoint".into(),
                ));
            };
            if question.question.trim().is_empty()
                || (matches!(self, Self::Publication) && *original != question.source_text)
            {
                return Err(Error::Invalid(
                    "A saved question does not match its original requirement".into(),
                ));
            }
        }
        Ok(true)
    }
}
