use super::super::{jobs, results, schema};
use super::*;
use crate::analysis::SentImage;
use crate::model::Completion;

#[tokio::test]
async fn provider_connection_rename_keeps_paused_run_inputs_and_allows_resume() {
    let server = ModelServer::new(true);
    let fixture = Fixture::new(&server.base_url);
    assert!(execute_run(fixture.request(), |_| {}).await.is_err());
    let frozen = fixture.snapshot().inputs;
    let mut request = fixture.request();
    request.providers[0].name = "Renamed local connection".into();
    request.providers[0].api_key = "rotated-local-fixture".into();

    let resumed = execute_run(request, |_| {}).await.unwrap();

    assert_eq!(resumed.checkpoint.stage, RunStage::Ready);
    assert_eq!(resumed.inputs, frozen);
    assert_eq!(server.requests.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn provider_connection_destination_changes_stay_rejected() {
    for change_transport in [false, true] {
        let server = ModelServer::new(false);
        let fixture = Fixture::new(&server.base_url);
        let mut request = fixture.request();
        if change_transport {
            request.providers[0].transport = crate::model::Transport::Responses;
        } else {
            request.providers[0].base_url.push_str("/changed");
        }

        let error = execute_run(request, |_| {}).await.unwrap_err();

        assert!(error.to_string().contains("saved model connection changed"));
        assert!(server.requests.lock().unwrap().is_empty());
    }
}

#[test]
fn a_saved_scan_cannot_complete_a_different_window() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let snapshot = fixture.snapshot();
    let jobs = &snapshot.checkpoint.jobs;
    let response = scan_response(&snapshot);
    fixture
        .store
        .save_response(&snapshot, &jobs[0], &response)
        .unwrap();
    let responses = fixture
        .store
        .directory(fixture.run_id)
        .unwrap()
        .join("responses");
    std::fs::copy(
        responses.join(format!("{}.json", jobs[0].id)),
        responses.join(format!("{}.json", jobs[1].id)),
    )
    .unwrap();

    assert!(matches!(
        fixture.store.load(fixture.run_id),
        Err(RunError::Invalid(_))
    ));
}

#[test]
fn oversized_json_cannot_replace_a_checkpoint_or_publish_a_new_file() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let directory = fixture.store.directory(fixture.run_id).unwrap();
    let path = directory.join("checkpoint.json");
    let original = std::fs::read(&path).unwrap();
    let mut checkpoint = fixture.snapshot().checkpoint;
    checkpoint.error = Some("x".repeat(64 * 1024 * 1024));

    assert!(
        fixture
            .store
            .save_checkpoint(fixture.run_id, &checkpoint)
            .is_err()
    );
    assert_eq!(std::fs::read(path).unwrap(), original);
    let unpublished = directory.join("new-checkpoint.json");
    assert!(super::super::store::write_json(&unpublished, &checkpoint, false).is_err());
    assert!(!unpublished.exists());
    assert!(fixture.store.load(fixture.run_id).is_ok());
}

#[tokio::test]
async fn creation_rejects_a_replaced_recording_before_discovering_its_media() {
    use crate::session::{
        OperatorAction, SessionCamera, SessionController, mark_recording_complete,
    };
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let selected = fixture.snapshot();
    std::fs::rename(
        fixture.store.session_directory.join("events.jsonl"),
        fixture
            .store
            .session_directory
            .join("original-events.jsonl"),
    )
    .unwrap();
    let mut replacement = SessionController::create(
        fixture.store.session_directory.join("events.jsonl"),
        vec![SessionCamera {
            id: 1,
            name: "Replacement camera".into(),
            enabled: true,
        }],
    )
    .unwrap();
    replacement.apply(OperatorAction::EndSession).unwrap();
    mark_recording_complete(&fixture.store.session_directory).unwrap();
    let exercises = fixture
        .store
        .session_directory
        .parent()
        .unwrap()
        .join("exercises");

    let error = create_run(CreateRun {
        session_directory: fixture.store.session_directory.clone(),
        expected_session_id: selected.inputs.initial_evidence.session_id,
        exercise_store: crate::exercise::ExerciseStore::new(exercises),
        revision: selected.inputs.exercise,
        model: selected.inputs.model,
        execution: selected.inputs.execution,
        evidence_policy: selected.inputs.evidence_policy,
    })
    .await
    .unwrap_err();

    assert!(
        error.to_string().contains("selected recording changed"),
        "{error}"
    );
    assert!(!fixture.store.session_directory.join("recordings").exists());
}

#[tokio::test]
async fn resumed_analysis_rejects_a_replaced_session_before_model_requests() {
    let server = ModelServer::new(false);
    let fixture = Fixture::new(&server.base_url);
    let checkpoint = fixture
        .store
        .directory(fixture.run_id)
        .unwrap()
        .join("checkpoint.json");
    let original = std::fs::read(&checkpoint).unwrap();
    fixture.replace_session_identity();

    let error = execute_run(fixture.request(), |_| {}).await.unwrap_err();

    assert!(error.to_string().contains("another recording"), "{error}");
    assert!(server.requests.lock().unwrap().is_empty());
    assert_eq!(std::fs::read(checkpoint).unwrap(), original);
}

#[tokio::test]
async fn earlier_prompt_cannot_change_its_saved_checkpoint_on_resume() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let directory = fixture.store.directory(fixture.run_id).unwrap();
    let checkpoint = directory.join("checkpoint.json");
    let before = std::fs::read(&checkpoint).unwrap();
    let mut inputs = fixture.snapshot().inputs;
    inputs.prompt_version = "leo-whole-checklist-v1".into();
    super::super::store::write_json(&directory.join("inputs.json"), &inputs, true).unwrap();
    let result = execute_run(fixture.request(), |_| {
        panic!("Unsupported resume published a change")
    })
    .await;
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("earlier analysis prompt")
    );
    assert_eq!(std::fs::read(checkpoint).unwrap(), before);
}

fn completion<T>(value: T) -> Completion<T> {
    Completion {
        value,
        usage: None,
        elapsed_ms: 1,
    }
}

#[tokio::test]
async fn cached_images_cannot_send_inconsistent_timeline_labels_to_a_provider() {
    let server = ModelServer::new(false);
    let fixture = Fixture::new(&server.base_url);
    let mut snapshot = fixture.snapshot();
    snapshot.checkpoint.evidence.frames[0].session_offset_ms = 1000;
    fixture
        .store
        .save_checkpoint(fixture.run_id, &snapshot.checkpoint)
        .unwrap();
    // The bytes and cache identity are valid; only their claimed session timestamp is wrong.
    fixture.cache_frames();

    assert!(execute_run(fixture.request(), |_| {}).await.is_err());
    assert!(server.requests.lock().unwrap().is_empty());
    let paused = fixture.snapshot();
    assert_eq!(paused.checkpoint.stage, RunStage::Paused);
    assert!(paused.checkpoint.assessments.is_empty());
}

#[test]
fn a_checkpoint_cannot_replace_the_frozen_video_sources() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut checkpoint = fixture.snapshot().checkpoint;
    checkpoint.evidence.sources[0].sha256 = super::super::store::hash(b"replacement");
    fixture
        .store
        .save_checkpoint(fixture.run_id, &checkpoint)
        .unwrap();

    assert!(matches!(
        fixture.store.load(fixture.run_id),
        Err(RunError::Invalid(_))
    ));
}

#[test]
fn scans_reject_a_link_to_another_cache_directory() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let snapshot = fixture.snapshot();
    let directory = fixture.store.directory(fixture.run_id).unwrap();
    let cache = directory.join("cache");
    std::fs::rename(&cache, directory.join("other")).unwrap();
    std::os::unix::fs::symlink("other", &cache).unwrap();

    assert!(matches!(
        jobs::prepare(
            &fixture.store,
            &snapshot,
            &snapshot.checkpoint.jobs[0],
            &Default::default()
        ),
        Err(RunError::Invalid(_))
    ));
}

#[test]
fn cached_frames_from_another_recording_cannot_supply_a_scan_at_the_same_offsets() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    let scan = &snapshot.checkpoint.jobs[0];
    let pause = Default::default();
    // Both recordings use the same camera and frame times. Only the first has cached images.
    jobs::prepare(&fixture.store, &snapshot, scan, &pause).unwrap();
    let other = super::super::store::hash(b"different recording");
    snapshot.checkpoint.evidence.sources[0].sha256 = other.clone();
    snapshot.inputs.initial_evidence.sources[0].sha256 = other;
    std::fs::remove_file(fixture.store.session_directory.join("source.mkv")).unwrap();

    assert!(matches!(
        jobs::prepare(&fixture.store, &snapshot, scan, &pause),
        Err(RunError::Evidence(_))
    ));
}

fn finding(snapshot: &RunSnapshot, judgment: Judgment) -> Finding {
    Finding {
        criterion_id: snapshot.inputs.exercise.checklist.criteria[0]
            .id
            .to_string(),
        judgment,
        reason: "Visible action".into(),
        evidence_ids: vec!["C1-T0".into()],
        configuration_issue: None,
        conflicting_evidence: false,
    }
}
fn scan_response(snapshot: &RunSnapshot) -> SavedResponse {
    let job = &snapshot.checkpoint.jobs[0];
    SavedResponse {
        job_id: job.id.clone(),
        frame_ids: job.frame_ids.clone(),
        sent_images: job
            .frame_ids
            .iter()
            .map(|id| SentImage {
                candidate_id: id.clone(),
                sha256: "a".repeat(64),
                size_bytes: 1,
            })
            .collect(),
        reference_hashes: Vec::new(),
        output: JobOutput::Scan(completion(ScanFinding {
            observations: vec![ScanObservation {
                criterion_id: snapshot.inputs.exercise.checklist.criteria[0]
                    .id
                    .to_string(),
                description: "A cup is visible.".into(),
                evidence_ids: vec!["C1-T0".into()],
            }],
        })),
    }
}

#[test]
fn local_scan_requests_allow_sparse_observations_and_require_window_evidence() {
    use serde_json::json;
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    snapshot.inputs.model = crate::runtime::ModelPreset::FastPreview.snapshot();
    let job = &snapshot.checkpoint.jobs[0];
    let schema = schema::for_job(&snapshot, job).unwrap();
    let observations = &schema.as_value()["properties"]["observations"];
    let observation = &observations["items"]["properties"];
    let criteria = &snapshot.inputs.exercise.checklist.criteria;

    assert_eq!(observations["minItems"].as_u64().unwrap_or(0), 0);
    assert_eq!(
        observation["criterionId"]["enum"],
        json!([criteria[0].id, criteria[1].id])
    );
    assert_eq!(observation["description"]["minLength"], 1);
    assert_eq!(observation["evidenceIds"]["minItems"], 1);
    assert_eq!(
        observation["evidenceIds"]["items"]["enum"],
        json!(job.frame_ids)
    );
}

#[test]
fn local_consolidation_requires_each_checklist_id_once_with_its_own_observed_evidence() {
    use serde_json::json;
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    snapshot.inputs.model = crate::runtime::ModelPreset::Standard.snapshot();
    snapshot.responses.push(scan_response(&snapshot));
    let job = jobs::record(&snapshot.inputs, JobKind::Consolidate, None, Vec::new()).unwrap();
    let schema = schema::for_job(&snapshot, &job).unwrap();
    let findings = &schema.as_value()["properties"]["findings"];
    let rows = findings["prefixItems"].as_array().unwrap();
    let criteria = &snapshot.inputs.exercise.checklist.criteria;

    assert!(findings.get("items").is_none());
    assert_eq!(findings["minItems"], 2);
    assert_eq!(findings["maxItems"], 2);
    assert_eq!(rows.len(), criteria.len());
    let [decisive, uncertain] = rows[0]["anyOf"].as_array().unwrap().as_slice() else {
        panic!("a cited criterion permits decisive and uncertain findings");
    };
    for variant in [decisive, uncertain] {
        let properties = &variant["properties"];
        assert_eq!(properties["criterionId"]["const"], json!(criteria[0].id));
        assert_eq!(properties["evidenceIds"]["items"]["enum"], json!(["C1-T0"]));
    }
    let decisive = &decisive["properties"];
    assert_eq!(decisive["judgment"]["enum"], json!(["met", "notMet"]));
    assert_eq!(decisive["evidenceIds"]["minItems"], 1);
    assert_eq!(decisive["conflictingEvidence"]["const"], false);
    assert_eq!(decisive["configurationIssue"], json!({"const":null}));
    let uncertain = &uncertain["properties"];
    assert_eq!(uncertain["judgment"]["const"], "cannotVerify");
    assert_eq!(uncertain["evidenceIds"]["minItems"], 0);
    let without_evidence = &rows[1]["properties"];
    assert_eq!(
        without_evidence["criterionId"]["const"],
        json!(criteria[1].id)
    );
    assert_eq!(without_evidence["judgment"]["const"], "cannotVerify");
    assert_eq!(without_evidence["evidenceIds"]["maxItems"], 0);
}

#[test]
fn v1_history_requires_the_exact_frozen_reference_selection() {
    use serde_json::json;
    use std::fs;
    use uuid::Uuid;

    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    let directory = fixture.store.directory(fixture.run_id).unwrap();
    let inputs_path = directory.join("inputs.json");
    let criteria = &snapshot.inputs.exercise.checklist.criteria;
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let reference = |id: Uuid, criterion: Uuid| {
        json!({
            "image": {"id": id, "sha256": "a".repeat(64), "byteLength": 2, "mediaType": "png",
                "width": 1, "height": 1, "orientation": 1},
            "objectLabel": "Case", "stateLabel": "", "purpose": "Identify the case", "criterionIds": [criterion]
        })
    };
    let mut inputs = json!(snapshot.inputs);
    inputs["promptVersion"] = json!("leo-whole-checklist-v1");
    inputs["exercise"]["references"] = json!([
        reference(first, criteria[0].id),
        reference(second, criteria[1].id)
    ]);
    let scan = scan_response(&snapshot);
    let job = jobs::record(
        &snapshot.inputs,
        JobKind::Recheck,
        Some(criteria[0].id),
        scan.frame_ids.clone(),
    )
    .unwrap();
    let focused = SavedResponse {
        job_id: job.id.clone(),
        output: JobOutput::Recheck(completion(finding(&snapshot, Judgment::Met))),
        ..scan.clone()
    };
    snapshot.checkpoint.jobs.push(job);
    let job = jobs::record(&snapshot.inputs, JobKind::Consolidate, None, vec![]).unwrap();
    let findings = criteria
        .iter()
        .map(|criterion| Finding {
            criterion_id: criterion.id.to_string(),
            evidence_ids: vec![],
            ..finding(&snapshot, Judgment::CannotVerify)
        })
        .collect();
    let summary = SavedResponse {
        frame_ids: vec![],
        sent_images: vec![],
        reference_hashes: vec![],
        job_id: job.id.clone(),
        output: JobOutput::Consolidate(completion(Consolidation { findings })),
    };
    snapshot.checkpoint.jobs.push(job);
    fixture
        .store
        .save_checkpoint(fixture.run_id, &snapshot.checkpoint)
        .unwrap();

    for (enabled, response, reference_ids, valid) in [
        (true, &scan, vec![], false),
        (true, &scan, vec![first, second], true),
        (true, &scan, vec![second, first], false),
        (true, &scan, vec![first, first], false),
        (false, &scan, vec![first], false),
        (false, &scan, vec![], true),
        (true, &focused, vec![first], true),
        (true, &focused, vec![second], false),
        (true, &focused, vec![first, second], false),
        (true, &summary, vec![], true),
        (true, &summary, vec![first], false),
    ] {
        inputs["evidencePolicy"]["referenceImages"] = json!(enabled);
        fs::write(&inputs_path, serde_json::to_vec(&inputs).unwrap()).unwrap();
        let mut response = response.clone();
        response.reference_hashes = reference_ids
            .iter()
            .map(|id| (id.to_string(), "a".repeat(64)))
            .collect();
        let path = directory
            .join("responses")
            .join(format!("{}.json", response.job_id));
        fs::write(&path, serde_json::to_vec(&response).unwrap()).unwrap();
        let result = fixture.store.load(fixture.run_id);
        if valid {
            assert_eq!(result.unwrap().responses, [response]);
        } else {
            assert!(
                matches!(result, Err(RunError::Invalid(reason)) if reason.contains("Reference image identities"))
            );
        }
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn scan_rejects_unknown_criteria_and_reference_images_as_candidate_citations() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let snapshot = fixture.snapshot();
    for (criterion, evidence) in [
        (uuid::Uuid::new_v4().to_string(), "C1-T0"),
        (
            snapshot.inputs.exercise.checklist.criteria[0]
                .id
                .to_string(),
            "R-reference",
        ),
    ] {
        let mut response = scan_response(&snapshot);
        let JobOutput::Scan(output) = &mut response.output else {
            unreachable!()
        };
        output.value.observations[0].criterion_id = criterion;
        output.value.observations[0].evidence_ids = vec![evidence.into()];
        assert!(
            results::validate_response(&snapshot, &snapshot.checkpoint.jobs[0], &response).is_err()
        );
    }
}

#[test]
fn consolidation_cannot_borrow_another_criterions_citations_or_omit_a_criterion() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    snapshot.responses.push(scan_response(&snapshot));
    let job = jobs::record(
        &snapshot.inputs,
        JobKind::Consolidate,
        None,
        vec!["C1-T0".into()],
    )
    .unwrap();
    let first = finding(&snapshot, Judgment::Met);
    let response = |findings| SavedResponse {
        job_id: job.id.clone(),
        frame_ids: job.frame_ids.clone(),
        sent_images: Vec::new(),
        reference_hashes: Vec::new(),
        output: JobOutput::Consolidate(completion(Consolidation { findings })),
    };
    assert!(results::validate_response(&snapshot, &job, &response(vec![first.clone()])).is_err());
    let mut second = first.clone();
    second.criterion_id = snapshot.inputs.exercise.checklist.criteria[1]
        .id
        .to_string();
    assert!(
        results::validate_response(
            &snapshot,
            &job,
            &response(vec![first.clone(), second.clone()])
        )
        .is_err()
    );
    second.judgment = Judgment::CannotVerify;
    second.evidence_ids.clear();
    assert!(results::validate_response(&snapshot, &job, &response(vec![first, second])).is_ok());
}

#[test]
fn policy_uncertainty_and_conflicting_evidence_cannot_be_published_as_a_pass() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let snapshot = fixture.snapshot();
    let id = snapshot.inputs.exercise.checklist.criteria[0].id;
    let job = jobs::record(
        &snapshot.inputs,
        JobKind::Recheck,
        Some(id),
        vec!["C1-T0".into()],
    )
    .unwrap();
    for policy in [true, false] {
        let mut value = finding(&snapshot, Judgment::Met);
        if policy {
            value.configuration_issue = Some("Is a retry allowed?".into());
        } else {
            value.conflicting_evidence = true;
        }
        let response = SavedResponse {
            job_id: job.id.clone(),
            frame_ids: job.frame_ids.clone(),
            sent_images: vec![SentImage {
                candidate_id: "C1-T0".into(),
                sha256: "a".repeat(64),
                size_bytes: 1,
            }],
            reference_hashes: Vec::new(),
            output: JobOutput::Recheck(completion(value)),
        };
        assert!(results::validate_response(&snapshot, &job, &response).is_err());
    }
}

#[test]
fn contradictory_closer_look_preserves_both_findings_and_requires_review() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    let first = finding(&snapshot, Judgment::NotMet);
    let second = finding(&snapshot, Judgment::Met);
    let response = |output| SavedResponse {
        job_id: String::new(),
        frame_ids: Vec::new(),
        sent_images: Vec::new(),
        reference_hashes: Vec::new(),
        output,
    };
    snapshot.responses = vec![
        response(JobOutput::Consolidate(completion(Consolidation {
            findings: vec![first.clone()],
        }))),
        response(JobOutput::Recheck(completion(second.clone()))),
    ];
    results::assess(&mut snapshot);
    assert_eq!(
        snapshot.checkpoint.assessments[0].judgment,
        Judgment::CannotVerify
    );
    assert_eq!(snapshot.checkpoint.assessments[0].initial, first);
    assert_eq!(
        snapshot.checkpoint.assessments[0].recheck.as_ref(),
        Some(&second)
    );
}

#[tokio::test]
async fn a_literal_negative_policy_answer_allows_one_recheck_and_a_real_policy_gap_blocks_it() {
    const POLICY: &str = "No retry policy is defined.";
    let server = ModelServer::with_responses(false, |kind, output| match kind {
        "consolidate" => {
            output["findings"][0]["configurationIssue"] = "  nO. ".into();
            output["findings"][1]["configurationIssue"] = POLICY.into();
        }
        "recheck" => output["configurationIssue"] = " fAlSe! ".into(),
        _ => {}
    });
    let fixture = Fixture::new(&server.base_url);
    execute_run(fixture.request(), |_| {}).await.unwrap();
    let mut run = fixture.snapshot();
    let initial = &run.checkpoint.assessments;
    assert_eq!(initial[0].initial.configuration_issue, None);
    assert_eq!(
        initial[1].initial.configuration_issue.as_deref(),
        Some(POLICY)
    );
    let eligible = initial[0].criterion_id;

    run.inputs.evidence_policy.automatic_recheck = true;
    super::super::recheck::queue_automatic(&mut run);
    assert_eq!(
        run.checkpoint
            .jobs
            .iter()
            .filter(|j| j.kind == JobKind::Recheck)
            .map(|j| j.criterion_id)
            .collect::<Vec<_>>(),
        vec![Some(eligible)]
    );
    fixture
        .store
        .save_checkpoint(fixture.run_id, &run.checkpoint)
        .unwrap();
    fixture.cache_frames();
    execute_run(fixture.request(), |_| {}).await.unwrap();
    let stored = fixture.snapshot();
    let second_reading = stored.checkpoint.assessments[0].recheck.as_ref().unwrap();
    assert_eq!(second_reading.configuration_issue, None);
    assert_eq!(stored.checkpoint.assessments[0].configuration_issue, None);
    assert!(stored.checkpoint.assessments[1].recheck.is_none());
}

#[tokio::test]
async fn malformed_policy_answers_still_pause_before_publication() {
    for (issue, diagnostic) in [
        (
            serde_json::json!("   "),
            "Configuration issues need an explanation",
        ),
        (
            serde_json::json!(false),
            "did not match the expected JSON structure",
        ),
    ] {
        let server = ModelServer::with_responses(false, move |kind, output| {
            if kind == "consolidate" {
                output["findings"][0]["configurationIssue"] = issue.clone();
            }
        });
        let fixture = Fixture::new(&server.base_url);
        let error = execute_run(fixture.request(), |_| {}).await.unwrap_err();
        assert!(error.to_string().contains(diagnostic), "{error}");
        let checkpoint = fixture.snapshot().checkpoint;
        assert_eq!(checkpoint.stage, RunStage::Paused);
        assert!(checkpoint.assessments.is_empty());
    }
}

#[test]
fn a_policy_issue_found_by_the_closer_look_remains_visible_in_the_combined_result() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    let initial = finding(&snapshot, Judgment::Met);
    let mut recheck = finding(&snapshot, Judgment::CannotVerify);
    recheck.configuration_issue = Some("The required placement order is unspecified".into());
    let response = |output| SavedResponse {
        job_id: String::new(),
        frame_ids: Vec::new(),
        sent_images: Vec::new(),
        reference_hashes: Vec::new(),
        output,
    };
    snapshot.responses = vec![
        response(JobOutput::Consolidate(completion(Consolidation {
            findings: vec![initial],
        }))),
        response(JobOutput::Recheck(completion(recheck.clone()))),
    ];
    results::assess(&mut snapshot);
    assert_eq!(
        snapshot.checkpoint.assessments[0].judgment,
        Judgment::CannotVerify
    );
    assert_eq!(
        snapshot.checkpoint.assessments[0].configuration_issue,
        recheck.configuration_issue
    );
}

#[test]
fn distant_evidence_is_not_dropped_to_force_a_bounded_closer_look() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    let mut initial = finding(&snapshot, Judgment::CannotVerify);
    initial.evidence_ids.push("C1-T2000".into());
    snapshot.responses.push(SavedResponse {
        job_id: String::new(),
        frame_ids: Vec::new(),
        sent_images: Vec::new(),
        reference_hashes: Vec::new(),
        output: JobOutput::Consolidate(completion(Consolidation {
            findings: vec![initial],
        })),
    });
    results::assess(&mut snapshot);
    snapshot.checkpoint.evidence.frames[2].session_offset_ms = 90_000;
    snapshot.checkpoint.evidence.duration_ms = 100_000;
    let before = snapshot.checkpoint.clone();
    let id = snapshot.inputs.exercise.checklist.criteria[0].id;
    snapshot.inputs.evidence_policy.automatic_recheck = true;
    super::super::recheck::queue_automatic(&mut snapshot);
    let assessment = snapshot
        .checkpoint
        .assessments
        .iter()
        .find(|a| a.criterion_id == id)
        .unwrap();
    assert!(assessment.recheck_note.is_some());
    assert_eq!(snapshot.checkpoint.jobs, before.jobs);
    assert_eq!(snapshot.checkpoint.evidence, before.evidence);
}

#[test]
fn recheck_restores_missing_frozen_frames_and_preserves_checkpoint_identities() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    let mut initial = finding(&snapshot, Judgment::CannotVerify);
    initial.evidence_ids.push("C1-T2000".into());
    snapshot.responses.push(SavedResponse {
        job_id: String::new(),
        frame_ids: Vec::new(),
        sent_images: Vec::new(),
        reference_hashes: Vec::new(),
        output: JobOutput::Consolidate(completion(Consolidation {
            findings: vec![initial],
        })),
    });
    results::assess(&mut snapshot);
    let missing = snapshot.checkpoint.evidence.frames.remove(1);
    // Persisted identities take precedence in the checkpoint, while the independent request
    // uses frozen ordering. Materialization validates the timeline again before inference.
    let saved = &mut snapshot.checkpoint.evidence.frames[1];
    saved.session_offset_ms = 100;
    let saved = saved.clone();
    snapshot.inputs.evidence_policy.automatic_recheck = true;

    super::super::recheck::queue_automatic(&mut snapshot);

    let evidence = &snapshot.checkpoint.evidence;
    assert_eq!(evidence.frame(&missing.id), Some(&missing));
    assert_eq!(evidence.frame(&saved.id), Some(&saved));
    let job = snapshot.checkpoint.jobs.last().unwrap();
    assert_eq!(job.kind, JobKind::Recheck);
    assert_eq!(
        job.frame_ids,
        [
            "C1-T0", "C1-T250", "C1-T500", "C1-T750", "C1-T1250", "C1-T1500", "C1-T1750",
            "C1-T2000"
        ]
    );
}
