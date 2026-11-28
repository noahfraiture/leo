//! Instructor context and questions about particular checkpoint requirements.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Checklist, Error, Result};

/// Determines whether list position is part of the grading standard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChecklistOrder {
    #[default]
    Unspecified,
    ListedOrder,
    ExplicitOnly,
}

/// An optional instructor answer bound to the requirement the question was written for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Clarification {
    pub criterion_id: Uuid,
    pub question: String,
    /// The complete requirement when the instructor last accepted this question.
    pub source_text: String,
    /// Exact model-quoted phrase, when still present in the confirmed requirement.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quote: String,
    pub answer: String,
}

impl Clarification {
    fn fits(&self, checklist: &Checklist) -> bool {
        checklist.criteria.iter().any(|criterion| {
            criterion.id == self.criterion_id && criterion.text == self.source_text
        })
    }
}

/// Context shared by checkpoint preparation and grading. Earlier drafts can include retired proposal metadata.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preparation {
    pub scene_context: String,
    pub order: ChecklistOrder,
    pub questions: Vec<Clarification>,
}

impl Preparation {
    /// Unanswered questions and unfinished checkpoint wording can be saved in a draft.
    pub fn validate(&self, checklist: &Checklist) -> Result<()> {
        if self.questions.iter().any(|q| {
            q.question.trim().is_empty()
                || !checklist.criteria.iter().any(|c| c.id == q.criterion_id)
        }) {
            return Err(Error::Invalid(
                "clarification needs a question and an existing checkpoint".into(),
            ));
        }
        Ok(())
    }

    /// Only instructor answers that still describe their checkpoint are grading instructions.
    pub fn answered_questions<'a>(
        &'a self,
        checklist: &'a Checklist,
    ) -> impl Iterator<Item = &'a Clarification> {
        self.questions
            .iter()
            .filter(|q| !q.answer.trim().is_empty() && q.fits(checklist))
    }

    /// Protect the instructor's answers when their requirements change. Unanswered hints are optional.
    pub fn validate_for_publication(&self, checklist: &Checklist) -> Result<()> {
        if self
            .questions
            .iter()
            .any(|q| !q.answer.trim().is_empty() && !q.fits(checklist))
        {
            return Err(Error::Invalid(
                "Review the instructor answers whose checkpoint wording changed".into(),
            ));
        }
        Ok(())
    }
}
