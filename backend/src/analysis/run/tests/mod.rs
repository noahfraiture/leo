mod inbox;
mod references;
mod review;
mod support;
mod validation;
use super::*;
use support::{Fixture, ModelServer, request_body};

#[tokio::test]
async fn an_execution_owner_prevents_competing_inference_until_its_guard_is_dropped() {
    let server = ModelServer::new(false);
    let fixture = Fixture::new(&server.base_url);
    let owner = fixture.store.write_lock(fixture.run_id).unwrap();

    assert!(matches!(
        execute_run(fixture.request(), |_| {}).await,
        Err(RunError::Busy)
    ));
    assert!(server.requests.lock().unwrap().is_empty());
    drop(owner);

    let completed = execute_run(fixture.request(), |_| {}).await.unwrap();
    assert_eq!(completed.checkpoint.stage, RunStage::Ready);
}

#[tokio::test]
async fn complete_scan_uses_one_request_per_window_and_one_consolidation() {
    let server = ModelServer::new(false);
    let fixture = Fixture::new(&server.base_url);
    let result = execute_run(fixture.request(), |_| {}).await.unwrap();
    assert_eq!(result.checkpoint.stage, RunStage::Ready);
    assert_eq!(result.checkpoint.assessments.len(), 2);
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    let bodies = requests.iter().map(request_body).collect::<Vec<_>>();
    for (body, window) in bodies[..2].iter().zip(&result.inputs.windows) {
        assert_eq!(
            body["detail"]["checklist"]["criteria"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            body["candidateFrames"]
                .as_array()
                .unwrap()
                .iter()
                .map(|frame| frame["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            window.frame_ids
        );
    }
    assert_eq!(
        bodies[2]["detail"]["observations"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
}

#[tokio::test]
async fn provider_failure_pauses_without_retry_and_explicit_resume_keeps_failure_history() {
    let server = ModelServer::new(true);
    let fixture = Fixture::new(&server.base_url);
    assert!(execute_run(fixture.request(), |_| {}).await.is_err());
    assert_eq!(server.requests.lock().unwrap().len(), 1);
    let paused = fixture.snapshot();
    assert_eq!(paused.checkpoint.stage, RunStage::Paused);
    assert!(paused.checkpoint.assessments.is_empty());
    let completed = execute_run(fixture.request(), |_| {}).await.unwrap();
    assert_eq!(completed.checkpoint.jobs[0].failures.len(), 1);
    assert_eq!(server.requests.lock().unwrap().len(), 4);
    execute_run(fixture.request(), |_| {}).await.unwrap();
    assert_eq!(
        server.requests.lock().unwrap().len(),
        4,
        "completed run must not call a provider again"
    );
}

#[tokio::test]
async fn instructor_pause_disconnects_an_inflight_scan_and_resume_reuses_accepted_work() {
    use std::{
        io::{Read, Write},
        time::Duration,
    };
    use tokio_util::sync::CancellationToken;

    let pause = CancellationToken::new();
    let request_pause = pause.clone();
    let server = ModelServer::scripted(
        false,
        |_, _| {},
        move |number, socket| {
            if number != 2 {
                return false;
            }
            // Hold the second scan open after the body started. No final response is ever sent.
            let partial = b"HTTP/1.1 200 OK\r\nContent-Length: 4096\r\n\r\n{";
            socket.write_all(partial).unwrap();
            request_pause.cancel();
            match socket.read(&mut [0]) {
                Ok(0) => {}
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => {}
                result => panic!("pause must close the model request: {result:?}"),
            }
            true
        },
    );
    let fixture = Fixture::new(&server.base_url);
    let finished = tokio::time::timeout(
        Duration::from_secs(5),
        execute_pausable_run(
            fixture.store.session_directory.clone(),
            fixture.run_id,
            async |_| Ok(fixture.provider.clone()),
            &pause,
            |_| {},
        ),
    )
    .await
    .unwrap()
    .unwrap();

    let saved = fixture.snapshot();
    assert_eq!(finished.checkpoint, saved.checkpoint);
    assert_eq!(saved.checkpoint.stage, RunStage::Paused);
    assert!(saved.checkpoint.error.is_none());
    assert_eq!(saved.checkpoint.jobs[0].state, JobState::Complete);
    assert_eq!(saved.checkpoint.jobs[1].state, JobState::Pending);
    assert!(saved.checkpoint.jobs[1].failures.is_empty());
    assert_eq!(saved.responses.len(), 1);
    let resumed = execute_run(fixture.request(), |_| {}).await.unwrap();
    assert_eq!(resumed.checkpoint.stage, RunStage::Ready);
    assert_eq!(resumed.responses[0], saved.responses[0]);
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert_eq!(request_body(&requests[1]), request_body(&requests[2]));
}

#[tokio::test]
async fn response_survives_a_missing_checkpoint_update_without_duplicate_inference() {
    let server = ModelServer::new(false);
    let fixture = Fixture::new(&server.base_url);
    let initial = fixture.snapshot();
    execute_run(fixture.request(), |_| {}).await.unwrap();
    // Simulate interruption after all scan responses were written but before jobs were marked complete.
    fixture
        .store
        .save_checkpoint(fixture.run_id, &initial.checkpoint)
        .unwrap();
    let result = execute_run_with_model(
        fixture.store.session_directory.clone(),
        fixture.run_id,
        async |_| panic!("recovering saved model responses must work offline"),
        |_| {},
    )
    .await;
    // Consolidation has a stable ID too, so recovery must reuse its existing response.
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(server.requests.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn automatic_closer_look_sends_extra_frames_and_withholds_the_initial_verdict() {
    let server = ModelServer::new(false);
    let fixture = Fixture::new(&server.base_url);
    let initial = execute_run(fixture.request(), |_| {}).await.unwrap();
    let mut queued = initial.clone();
    queued.inputs.evidence_policy.automatic_recheck = true;
    super::recheck::queue_automatic(&mut queued);
    let count = queued.checkpoint.jobs.len();
    super::recheck::queue_automatic(&mut queued);
    assert_eq!(queued.checkpoint.jobs.len(), count);
    fixture
        .store
        .save_checkpoint(fixture.run_id, &queued.checkpoint)
        .unwrap();
    fixture.cache_frames();
    let job = queued.checkpoint.jobs.last().unwrap();
    let prepared = super::jobs::prepare(&fixture.store, &queued, job, &Default::default()).unwrap();
    let text: serde_json::Value = serde_json::from_str(&prepared.request.text).unwrap();
    assert!(text["detail"].get("criterion").is_some());
    assert_eq!(
        text["detail"]["checklist"]["criteria"]
            .as_array()
            .unwrap()
            .len(),
        2,
        "the independent judge needs neighboring requirements to interpret order"
    );
    assert!(
        !prepared
            .request
            .text
            .contains(&initial.checkpoint.assessments[0].reason)
    );
    assert!(text["detail"].get("observations").is_none());
    assert!(prepared.request.images.len() > initial.checkpoint.assessments[0].evidence_ids.len());
    let result = execute_run(fixture.request(), |_| {}).await.unwrap();
    assert!(result.checkpoint.assessments[0].recheck.is_some());
    assert_eq!(
        result.checkpoint.assessments[0].initial,
        initial.checkpoint.assessments[0].initial
    );
}

#[test]
fn removed_criteria_cannot_supply_active_operator_policy() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    let removed = snapshot.inputs.exercise.checklist.criteria.remove(1);
    snapshot
        .inputs
        .exercise
        .preparation
        .questions
        .push(crate::exercise::Clarification {
            criterion_id: removed.id,
            quote: "discarded".into(),
            source_text: removed.text,
            question: "Where must this discarded step happen?".into(),
            answer: "On the shelf".into(),
        });
    let prepared = super::jobs::prepare(
        &fixture.store,
        &snapshot,
        &snapshot.checkpoint.jobs[0],
        &Default::default(),
    )
    .unwrap();
    let text: serde_json::Value = serde_json::from_str(&prepared.request.text).unwrap();
    assert_eq!(text["operatorClarifications"], serde_json::json!([]));
}

#[tokio::test]
async fn rechecks_for_two_criteria_share_samples_without_competing_for_them() {
    let server = ModelServer::new(false);
    let fixture = Fixture::new(&server.base_url);
    let mut snapshot = execute_run(fixture.request(), |_| {}).await.unwrap();
    let ids = snapshot
        .inputs
        .exercise
        .checklist
        .criteria
        .iter()
        .map(|item| item.id)
        .collect::<Vec<_>>();
    snapshot.inputs.evidence_policy.automatic_recheck = true;
    super::recheck::queue_automatic(&mut snapshot);
    let job_frames = |id| {
        &snapshot
            .checkpoint
            .jobs
            .iter()
            .find(|j| j.kind == JobKind::Recheck && j.criterion_id == Some(id))
            .unwrap()
            .frame_ids
    };
    assert_eq!(job_frames(ids[0]), job_frames(ids[1]));
    let ids = snapshot
        .checkpoint
        .evidence
        .frames
        .iter()
        .map(|frame| &frame.id)
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(ids.len(), snapshot.checkpoint.evidence.frames.len());
}
