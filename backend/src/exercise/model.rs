use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Demonstration, Error, ReferenceAsset, Result};

pub const SCHEMA_VERSION: u8 = 1;

/// One operator-confirmed requirement. Its ID survives wording edits and reordering.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Criterion {
    pub id: Uuid,
    /// Short display name; the observable requirement lives in text.
    #[serde(default)]
    pub title: String,
    pub text: String,
}

impl Criterion {
    /// Name for checkpoint lists; an untitled checkpoint uses its observable requirement.
    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() {
            &self.text
        } else {
            &self.title
        }
    }
}

/// The only authoritative checklist in an exercise. Comments and proposals live elsewhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Checklist {
    /// Identifies the operator text representation, not a hidden grading checklist.
    pub format_version: String,
    pub criteria: Vec<Criterion>,
}

/// Editable configuration. Saving advances edit_version; analysis consumes only a revision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExerciseDraft {
    pub schema_version: u8,
    pub id: Uuid,
    pub name: String,
    pub edit_version: u64,
    pub checklist: Checklist,
    pub references: Vec<ReferenceAsset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub demonstration: Option<Demonstration>,
    #[serde(default)]
    pub preparation: super::Preparation,
}

impl ExerciseDraft {
    /// Validate structure and links while allowing unfinished operator wording in a draft.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != SCHEMA_VERSION || self.id.is_nil() {
            return Err(Error::Invalid(
                "unsupported schema or empty exercise ID".into(),
            ));
        }
        let mut criteria = HashSet::new();
        for item in &self.checklist.criteria {
            if item.id.is_nil() || !criteria.insert(item.id) {
                return Err(Error::Invalid(
                    "criterion IDs must be nonempty and unique".into(),
                ));
            }
        }
        let mut images = HashSet::new();
        for reference in &self.references {
            if reference.image.id.is_nil() || !images.insert(reference.image.id) {
                return Err(Error::Invalid(
                    "reference image IDs must be nonempty and unique".into(),
                ));
            }
        }
        if let Some(demo) = &self.demonstration {
            demo.validate(&self.checklist)?;
        }
        self.preparation.validate(&self.checklist)?;
        Ok(())
    }

    /// Require a usable final checklist without inventing exercise policy or visual facts.
    pub fn validate_for_publication(&self) -> Result<()> {
        self.validate()?;
        self.preparation.validate_for_publication(&self.checklist)?;
        if self.name.trim().is_empty()
            || self.checklist.format_version.trim().is_empty()
            || self.checklist.criteria.is_empty()
            || self
                .checklist
                .criteria
                .iter()
                .any(|item| item.text.trim().is_empty())
        {
            return Err(Error::Invalid(
                "a named exercise and nonempty checklist are required".into(),
            ));
        }
        if self
            .references
            .iter()
            .any(|item| item.caption.trim().is_empty())
        {
            return Err(Error::Invalid(
                "Describe each object image before publishing".into(),
            ));
        }
        Ok(())
    }
}

/// An immutable operator publication copied into new analysis runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExerciseRevision {
    pub schema_version: u8,
    pub id: Uuid,
    pub exercise_id: Uuid,
    pub edit_version: u64,
    pub name: String,
    pub checklist: Checklist,
    pub references: Vec<ReferenceAsset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub demonstration: Option<Demonstration>,
    #[serde(default)]
    pub preparation: super::Preparation,
}
