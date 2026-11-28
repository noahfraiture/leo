//! Optional text-only review of instructor-authored requirements.
use rig_core::schemars::{self, JsonSchema};
use serde::Deserialize;
use uuid::Uuid;

use super::{Checklist, Clarification, Error, ExerciseDraft, Result};
use crate::model::{Completion, JobRole, ModelClient, StructuredJob};

const INSTRUCTIONS: &str = "Identify ambiguities that would stop an instructor from judging a checkpoint consistently. Return one short question for each material ambiguity. Write the question in the same language as the checkpoint text. An English checkpoint needs an English question. Quote the exact ambiguous phrase and use the checkpoint's existing id. Use the provided context, order policy and answers. Do not rewrite the checklist, invent requirements, give answers or ask generic questions. A clear checklist needs no questions. Return JSON matching the schema.";

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Response {
    questions: Vec<Question>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
struct Question {
    criterion_id: String,
    quote: String,
    question: String,
}

/// Ask for source-quoted questions. The response cannot change checkpoint wording or publish the exercise.
pub async fn check_for_ambiguity(
    draft: &ExerciseDraft,
    client: &ModelClient,
) -> Result<Completion<Vec<Clarification>>> {
    draft.validate()?;
    if draft.checklist.criteria.is_empty()
        || draft
            .checklist
            .criteria
            .iter()
            .any(|item| item.text.trim().is_empty())
    {
        return Err(Error::Invalid(
            "Add a requirement to every checkpoint before checking for ambiguity".into(),
        ));
    }
    let mut schema = schemars::schema_for!(Response);
    let properties = schema
        .get_mut("properties")
        .expect("question response schema");
    // A small model can copy a UUID incorrectly even when it asks a relevant question.
    properties["questions"]["items"]["properties"]["criterion_id"]["enum"] = serde_json::json!(
        draft
            .checklist
            .criteria
            .iter()
            .map(|c| c.id)
            .collect::<Vec<_>>()
    );
    let request = StructuredJob {
        role: JobRole::ChecklistClarifier,
        instructions: format!(
            "{INSTRUCTIONS}\nSchema: {}",
            serde_json::to_string(&schema)?
        ),
        text: serde_json::to_string(&serde_json::json!({
            "source": draft.checklist.criteria,
            "sceneContext": draft.preparation.scene_context,
            "orderPolicy": draft.preparation.order,
            "clarifications": draft.preparation.answered_questions(&draft.checklist).collect::<Vec<_>>(),
        }))?,
        images: Vec::new(),
        max_output_tokens: None,
    };
    let completion: Completion<Response> = client.complete_with_schema(&request, schema).await?;
    Ok(Completion {
        value: questions_for(&draft.checklist, completion.value)?,
        usage: completion.usage,
        elapsed_ms: completion.elapsed_ms,
    })
}

fn questions_for(checklist: &Checklist, response: Response) -> Result<Vec<Clarification>> {
    response
        .questions
        .into_iter()
        .map(|item| {
            let id = Uuid::parse_str(&item.criterion_id).ok();
            let source = checklist
                .criteria
                .iter()
                .find(|c| Some(c.id) == id)
                .ok_or_else(|| {
                    Error::Invalid("The model asked about an unknown checkpoint".into())
                })?;
            if item.quote.trim().is_empty()
                || !source.text.contains(&item.quote)
                || item.question.trim().is_empty()
            {
                return Err(Error::Invalid(
                    "The model returned a question without a matching source phrase".into(),
                ));
            }
            Ok(Clarification {
                criterion_id: source.id,
                source_text: source.text.clone(),
                quote: item.quote,
                question: item.question,
                answer: String::new(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exercise::Criterion;

    #[test]
    fn question_must_quote_its_own_checkpoint() {
        let criterion = Criterion {
            id: Uuid::new_v4(),
            title: String::new(),
            text: "Place the finished sample in the case.".into(),
        };
        let checklist = Checklist {
            format_version: "operator-text-v1".into(),
            criteria: vec![criterion.clone()],
        };
        let reply = |quote: &str| Response {
            questions: vec![Question {
                criterion_id: criterion.id.to_string(),
                quote: quote.into(),
                question: "Which case?".into(),
            }],
        };
        let questions = questions_for(&checklist, reply("the case")).unwrap();
        assert_eq!(questions[0].quote, "the case");
        assert_eq!(questions[0].source_text, criterion.text);
        assert!(questions_for(&checklist, reply("the cabinet")).is_err());
    }
}
