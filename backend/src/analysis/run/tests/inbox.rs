use super::*;
use std::fs;
use uuid::Uuid;

#[test]
fn inbox_skips_foreign_runs_and_flags_a_recording_with_no_local_run() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let local = fixture.snapshot();
    let session_id = local.inputs.initial_evidence.session_id;
    let mut other = local.inputs.clone();
    other.id = Uuid::new_v4();
    other.created_utc_ms += 1;
    other.initial_evidence.session_id = Uuid::new_v4();
    let folder = fixture
        .store
        .session_directory
        .join("analyses")
        .join(other.id.to_string());
    fs::create_dir(&folder).unwrap();
    store::write_json(&folder.join("inputs.json"), &other, false).unwrap();

    assert_eq!(
        fixture.store.latest_inbox_run(session_id).unwrap(),
        Some((&local).into())
    );
    assert!(fixture.store.latest_inbox_run(Uuid::new_v4()).is_err());
}

#[test]
fn inbox_reads_the_newest_frozen_exercise_and_stage_without_opening_its_responses() {
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(
        RunStore::new(empty.path())
            .latest_inbox_run(Uuid::new_v4())
            .unwrap(),
        None
    );

    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut run = fixture.snapshot();
    let session_id = run.inputs.initial_evidence.session_id;
    run.checkpoint.stage = RunStage::Ready;
    fixture
        .store
        .save_checkpoint(fixture.run_id, &run.checkpoint)
        .unwrap();
    assert_eq!(
        fixture.store.latest_inbox_run(session_id).unwrap(),
        Some((&run).into())
    );

    run.inputs.id = Uuid::new_v4();
    run.inputs.created_utc_ms += 1;
    run.inputs.exercise.name = "Later exercise".into();
    let directory = fixture
        .store
        .session_directory
        .join("analyses")
        .join(run.inputs.id.to_string());
    fs::create_dir(&directory).unwrap();
    store::write_json(&directory.join("inputs.json"), &run.inputs, false).unwrap();
    run.checkpoint.stage = RunStage::Paused;
    fixture
        .store
        .save_checkpoint(run.inputs.id, &run.checkpoint)
        .unwrap();
    // A full history read checks every response path. The inbox row needs no response.
    let responses = directory.join("responses");
    fs::create_dir(&responses).unwrap();
    fs::write(
        responses.join(format!("{}.json", run.checkpoint.jobs[0].id)),
        b"unavailable",
    )
    .unwrap();
    let expected = Some(InboxRun {
        exercise_name: "Later exercise".into(),
        stage: RunStage::Paused,
        reviewed: false,
    });
    assert_eq!(
        fixture.store.latest_inbox_run(session_id).unwrap(),
        expected
    );
    assert!(fixture.store.load(run.inputs.id).is_err());

    // Moving the stage after a long valid field takes the streaming fallback.
    let mut fields = serde_json::to_value(&run.checkpoint).unwrap();
    let stage = fields.as_object_mut().unwrap().remove("stage").unwrap();
    let fields = serde_json::to_string(&fields).unwrap();
    let reordered = format!(
        "{},\n{:1024}\"stage\":{stage}}}",
        fields.strip_suffix('}').unwrap(),
        ""
    );
    fs::write(directory.join("checkpoint.json"), reordered).unwrap();
    assert_eq!(
        fixture.store.latest_inbox_run(session_id).unwrap(),
        expected
    );

    fs::write(directory.join("checkpoint.json"), b"broken").unwrap();
    assert!(fixture.store.latest_inbox_run(session_id).is_err());
}

#[tokio::test]
async fn inbox_requires_current_marks_for_every_checkpoint_and_no_overall_assessment() {
    let server = ModelServer::new(false);
    let fixture = Fixture::new(&server.base_url);
    let mut run = execute_run(fixture.request(), |_| {}).await.unwrap();
    let session_id = run.inputs.initial_evidence.session_id;
    let criteria = run.inputs.exercise.checklist.criteria.clone();
    for (index, criterion) in criteria.iter().enumerate() {
        run = fixture
            .store
            .save_checkpoint_review(
                run.inputs.id,
                criterion.id,
                run.checkpoint_decision(criterion.id).unwrap(),
                &run.criterion_basis(criterion.id).unwrap(),
            )
            .unwrap();
        let row = fixture.store.latest_inbox_run(session_id).unwrap().unwrap();
        assert_eq!(row.reviewed, index + 1 == criteria.len());
        assert_eq!(row, InboxRun::from(&run));
    }
    assert!(run.operator_review.assessments.is_empty());

    let correction = HumanCorrection {
        id: Uuid::new_v4(),
        criterion_id: criteria[0].id,
        judgment: Judgment::Met,
        reason: "Revised observation".into(),
        evidence_ids: Vec::new(),
        uses_outside_information: true,
        created_utc_ms: 2,
        supersedes: None,
    };
    let run_path = fixture.store.directory(run.inputs.id).unwrap();
    store::write_json(&run_path.join("review.json"), &[correction], false).unwrap();
    let changed = fixture.snapshot();
    assert!(!changed.is_reviewed(criteria[0].id));
    assert_eq!(
        fixture.store.latest_inbox_run(session_id).unwrap(),
        Some((&changed).into())
    );
}
