//! Constrain local generation to the checklist and evidence actually present in each request.
use super::{RunError, RunResult, jobs, model::*};
use crate::exercise::Criterion;
use crate::runtime::ModelPreset;
use rig_core::schemars::{Schema, generate::SchemaSettings};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub fn for_job(snapshot: &RunSnapshot, job: &JobRecord) -> RunResult<Schema> {
    let local = snapshot.inputs.model.provider.id == ModelPreset::PROVIDER_ID;
    let generator = SchemaSettings::default()
        .with(|settings| settings.inline_subschemas = local)
        .into_generator();
    let mut schema = match job.kind {
        JobKind::Scan => generator.into_root_schema_for::<ScanFinding>(),
        JobKind::Consolidate => generator.into_root_schema_for::<Consolidation>(),
        JobKind::Recheck => generator.into_root_schema_for::<Finding>(),
    };
    if !local {
        return Ok(schema);
    }
    match job.kind {
        JobKind::Scan => {
            let observations = schema
                .pointer_mut("/properties/observations")
                .expect("scan response schema");
            constrain_scan(
                observations,
                &snapshot.inputs.exercise.checklist.criteria,
                &job.frame_ids,
            );
        }
        JobKind::Consolidate => {
            let findings = schema
                .pointer_mut("/properties/findings")
                .expect("consolidation response schema");
            constrain_consolidation(findings, snapshot);
        }
        JobKind::Recheck => {
            let criterion = job
                .criterion_id
                .ok_or_else(|| RunError::Invalid("Unknown closer-look criterion".into()))?;
            let row = finding(
                schema.to_value(),
                &criterion.to_string(),
                job.frame_ids.iter().map(String::as_str).collect(),
            );
            return Ok(Schema::try_from(row)?);
        }
    }
    Ok(schema)
}

fn constrain_scan(observations: &mut Value, criteria: &[Criterion], frames: &[String]) {
    if criteria.is_empty() || frames.is_empty() {
        observations["maxItems"] = json!(0);
        return;
    }
    let observation = &mut observations["items"]["properties"];
    observation["criterionId"]["enum"] = json!(criteria.iter().map(|c| c.id).collect::<Vec<_>>());
    observation["description"]["minLength"] = json!(1);
    observation["evidenceIds"] = citations(frames.iter().map(String::as_str).collect(), 1);
}

fn constrain_consolidation(findings: &mut Value, snapshot: &RunSnapshot) {
    let template = findings["items"].take();
    let observations = jobs::observations(snapshot);
    let mut rows = Vec::new();
    for criterion in &snapshot.inputs.exercise.checklist.criteria {
        let id = criterion.id.to_string();
        let evidence = observations
            .iter()
            .filter(|observation| observation.criterion_id == id)
            .flat_map(|observation| observation.evidence_ids.iter().map(String::as_str));
        rows.push(finding(template.clone(), &id, evidence.collect()));
    }
    // The pinned llama.cpp converter reads prefixItems as an exact tuple when items is absent.
    *findings = json!({"type": "array", "minItems": rows.len(), "maxItems": rows.len()});
    if !rows.is_empty() {
        findings["prefixItems"] = json!(rows);
    }
}

fn finding(mut row: Value, id: &str, evidence: BTreeSet<&str>) -> Value {
    // Rig requires every property in a strict response. It doesn't traverse tuple entries.
    row["required"] = json!(
        row["properties"]
            .as_object()
            .expect("finding properties")
            .keys()
            .collect::<Vec<_>>()
    );
    let has_evidence = !evidence.is_empty();
    let properties = &mut row["properties"];
    properties["criterionId"] = json!({"type":"string", "const":id});
    properties["evidenceIds"] = citations(evidence, 0);
    properties["reason"]["minLength"] = json!(1);
    properties["configurationIssue"]["minLength"] = json!(1);
    properties["judgment"] = json!({"const":Judgment::CannotVerify});
    if !has_evidence {
        return row;
    }

    let mut decisive = row.clone();
    let properties = &mut decisive["properties"];
    properties["judgment"] = json!({"enum":[Judgment::Met, Judgment::NotMet]});
    properties["evidenceIds"]["minItems"] = json!(1);
    properties["configurationIssue"] = json!({"const":null});
    properties["conflictingEvidence"] = json!({"const":false});
    json!({"anyOf":[decisive, row]})
}

fn citations(ids: BTreeSet<&str>, minimum: usize) -> Value {
    if ids.is_empty() {
        return json!({"type":"array", "items":{"type":"string"}, "maxItems":0});
    }
    json!({
        "type": "array", "items": {"type": "string", "enum": ids},
        "minItems": minimum, "maxItems": ids.len(), "uniqueItems": true,
    })
}
