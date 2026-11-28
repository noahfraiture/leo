//! Exercise authoring through the native WebView with local media and a single loopback model call.
use super::*;
use backend::exercise::{Criterion, Demonstration, ExerciseStore, ReferenceAsset};

#[test]
#[ignore = "requires a macOS GUI session, FFmpeg and disposable local fixture settings"]
fn desktop_preparation_publishes_the_selected_clip_caption_and_answer() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let store = ExerciseStore::new(data.join("exercises"));
    let mut draft = store.create_draft("Prepare a sample").unwrap();
    draft.checklist.criteria.push(Criterion {
        id: "00000000-0000-0000-0000-000000000001".parse().unwrap(),
        title: "Place the sample".into(),
        text: "Place the sample in the marked case.".into(),
    });
    let import = store
        .import_demonstration(draft.id, &fixture("default.mp4"))
        .unwrap();
    draft.demonstration = Some(Demonstration {
        video: import.video.clone(),
        clips: Vec::new(),
    });
    draft.references.push(ReferenceAsset {
        image: store
            .import_reference(draft.id, &fixture("reference.png"))
            .unwrap(),
        caption: "Sample case".into(),
    });
    store.save_with_import(&draft, Some(&import)).unwrap();
    drop(import);
    let mock = MockOpenAi::start();
    let settings = write_desktop_settings(
        root.path(),
        &data,
        [
            "127.0.0.1:1".parse().unwrap(),
            "127.0.0.1:2".parse().unwrap(),
        ],
        5,
        "local-authoring",
        "local-authoring",
        Some(&format!("http://{}/v1", mock.address)),
    );
    let mut config: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    config["cameras"] = json!([]);
    fs::write(&settings, serde_json::to_vec_pretty(&config).unwrap()).unwrap();
    let logs = root.path().join("logs");
    fs::create_dir(&logs).unwrap();
    let ready = root.path().join("driver-ready");
    let result = root.path().join("driver-result");
    let mut app = start_desktop_app(
        &settings,
        &ready,
        &result,
        "exercise-preparation",
        true,
        &logs,
    );
    let message = wait_for_desktop_result(&mut app, &ready, &result);
    assert!(message.starts_with("ok\n"), "{message}");
    let revisions = store.revisions(draft.id).unwrap();
    let [published] = revisions.as_slice() else {
        panic!("one explicit publication expected")
    };
    let requests = mock.requests.lock().unwrap();
    let [clarification] = requests.as_slice() else {
        panic!("one checklist check expected")
    };
    let allowed = clarification
        .pointer("/text/format/schema/properties/questions/items/properties/criterion_id/enum");
    let checkpoint_ids: Vec<_> = published
        .checklist
        .criteria
        .iter()
        .map(|item| item.id)
        .collect();
    assert_eq!(allowed, Some(&json!(checkpoint_ids)));
    assert_eq!(published.references[0].caption, "The yellow sample box.");
    assert_eq!(published.checklist.criteria[0], draft.checklist.criteria[0]);
    assert_eq!(published.checklist.criteria[1].text, "Close the case.");
    assert_eq!(
        published.preparation.questions[0].answer,
        "Yes, pauses are allowed."
    );
    let clip = &published.demonstration.as_ref().unwrap().clips[0];
    assert_eq!(clip.criterion_id, published.checklist.criteria[1].id);
    assert!(clip.start_ms.abs_diff(500) < 60 && clip.end_ms.abs_diff(1500) < 60);
    assert!(store.load_draft(draft.id).unwrap().demonstration.is_none());
    assert!(
        store
            .demonstration_path(draft.id, &published.demonstration.as_ref().unwrap().video)
            .is_ok()
    );
}
