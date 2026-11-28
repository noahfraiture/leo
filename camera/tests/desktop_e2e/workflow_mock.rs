//! Deterministic provider contracts for the real operator UI, never model quality evidence.
use serde_json::{Value, json};

pub fn input_document(request: &Value) -> Value {
    request["input"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|message| message["role"] == "user")
        .flat_map(|message| message["content"].as_array().into_iter().flatten())
        .filter_map(|content| content["text"].as_str())
        .find_map(|text| serde_json::from_str(text).ok())
        .expect("workflow request includes a JSON input document")
}

pub fn answer(request: &Value) -> Value {
    let document = input_document(request);
    if let Some(sources) = document["source"].as_array() {
        return json!({"questions":[{"criterion_id":sources[0]["id"],"quote":sources[0]["text"],"question":"Should pauses be allowed?"}]});
    }
    let criteria = document["detail"]["checklist"]["criteria"]
        .as_array()
        .unwrap();
    match document["jobKind"].as_str().expect("typed workflow job") {
        "scan" => {
            let frame = document["candidateFrames"][0]["id"].as_str().unwrap();
            let observations: Vec<_> = criteria
                .iter()
                .map(|criterion| {
                    json!({
                        "criterionId": criterion["id"],
                        "description": "A marker is visible.",
                        "evidenceIds": [frame],
                    })
                })
                .collect();
            json!({ "observations": observations })
        }
        "consolidate" => {
            let observations = document["detail"]["observations"].as_array().unwrap();
            let findings: Vec<_> = criteria
                .iter()
                .enumerate()
                .map(|(index, criterion)| {
                    let observation = observations
                        .iter()
                        .find(|observation| observation["criterionId"] == criterion["id"])
                        .expect("scan cited this checkpoint");
                    // Only the first checkpoint needs more frames of its cited episode.
                    if index == 0 {
                        finding(
                            criterion,
                            "cannotVerify",
                            "The marker needs a closer look.",
                            &observation["evidenceIds"],
                        )
                    } else {
                        finding(
                            criterion,
                            "met",
                            "The marker is visible.",
                            &observation["evidenceIds"],
                        )
                    }
                })
                .collect();
            json!({ "findings": findings })
        }
        "recheck" => finding(
            &document["detail"]["criterion"],
            "met",
            "The closer frames show the marker.",
            &json!([document["candidateFrames"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["id"]]),
        ),
        other => panic!("unexpected workflow stage {other}"),
    }
}

fn finding(criterion: &Value, judgment: &str, reason: &str, evidence: &Value) -> Value {
    json!({
        "criterionId": criterion["id"],
        "judgment": judgment,
        "reason": reason,
        "evidenceIds": evidence,
        "configurationIssue": null,
        "conflictingEvidence": false,
    })
}
