use super::*;
use crate::{
    analysis::run::{jobs, store},
    exercise::{Demonstration, DemonstrationClip, ImageAsset, ImageMediaType, ReferenceAsset},
    model::ImageRole,
};
use std::{fs, io::Cursor, path::Path, process::Command};
use uuid::Uuid;

/// Real encoded pixels exercise reference delivery, independent of the scripted model.
fn attach_references(fixture: &Fixture, snapshot: &mut RunSnapshot) {
    let directory = fixture
        .store
        .directory(fixture.run_id)
        .unwrap()
        .join("references");
    fs::create_dir_all(&directory).unwrap();
    for index in 0..2 {
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            3,
            2,
            image::Rgb([40 + index as u8, 80, 120]),
        ))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
        let bytes = bytes.into_inner();
        let id = Uuid::new_v4();
        fs::write(directory.join(format!("{id}.png")), &bytes).unwrap();
        snapshot.inputs.exercise.references.push(ReferenceAsset {
            image: ImageAsset {
                id,
                sha256: store::hash(&bytes),
                byte_length: bytes.len() as u64,
                media_type: ImageMediaType::Png,
                width: 3,
                height: 2,
                orientation: 1,
            },
            caption: format!("Object {index}"),
        });
    }
}

#[test]
fn global_object_photos_and_captions_reach_whole_and_focused_requests() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    attach_references(&fixture, &mut snapshot);
    let scan = &snapshot.checkpoint.jobs[0];
    let enabled = jobs::prepare(&fixture.store, &snapshot, scan, &Default::default()).unwrap();
    assert_eq!(enabled.reference_hashes.len(), 2);
    let criterion = snapshot.inputs.exercise.checklist.criteria[0].id;
    let recheck = jobs::record(
        &snapshot.inputs,
        JobKind::Recheck,
        Some(criterion),
        scan.frame_ids.clone(),
    )
    .unwrap();
    let focused = jobs::prepare(&fixture.store, &snapshot, &recheck, &Default::default()).unwrap();
    assert_eq!(focused.reference_hashes, enabled.reference_hashes);
    assert_eq!(
        focused.sent_images, enabled.sent_images,
        "references are separate from candidate provenance"
    );
    let reference = &focused.request.images[0];
    assert_eq!(reference.role, ImageRole::Reference);
    assert_eq!(reference.description, "Object 0");
    assert_eq!(
        image::load_from_memory(&reference.bytes).unwrap().width(),
        3
    );
}

#[test]
fn modified_reference_originals_are_rejected_before_a_model_request() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    attach_references(&fixture, &mut snapshot);
    let id = snapshot.inputs.exercise.references[0].image.id;
    let path = fixture
        .store
        .directory(fixture.run_id)
        .unwrap()
        .join("references")
        .join(format!("{id}.png"));
    fs::write(path, b"changed pixels").unwrap();
    assert!(
        jobs::prepare(
            &fixture.store,
            &snapshot,
            &snapshot.checkpoint.jobs[0],
            &Default::default()
        )
        .is_err()
    );
}

#[cfg(unix)]
#[test]
fn frozen_reference_symlinks_are_rejected_by_model_preparation() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    attach_references(&fixture, &mut snapshot);
    let asset = &snapshot.inputs.exercise.references[0].image;
    let directory = fixture.store.directory(fixture.run_id).unwrap();
    let original = directory
        .join("references")
        .join(format!("{}.png", asset.id));
    let moved = directory.join("moved-original.png");
    fs::rename(&original, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &original).unwrap();

    assert!(fixture.store.read_reference(fixture.run_id, asset).is_err());
    assert!(
        jobs::prepare(
            &fixture.store,
            &snapshot,
            &snapshot.checkpoint.jobs[0],
            &Default::default()
        )
        .is_err()
    );
}

#[test]
fn frozen_reference_reads_enforce_the_import_size_limit() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut snapshot = fixture.snapshot();
    attach_references(&fixture, &mut snapshot);
    let asset = &mut snapshot.inputs.exercise.references[0].image;
    let path = fixture
        .store
        .directory(fixture.run_id)
        .unwrap()
        .join("references")
        .join(format!("{}.png", asset.id));
    let bytes = vec![0; crate::exercise::MAX_IMAGE_BYTES as usize + 1];
    fs::write(path, &bytes).unwrap();
    asset.byte_length = bytes.len() as u64;
    asset.sha256 = store::hash(&bytes);
    drop(bytes);

    assert!(fixture.store.read_reference(fixture.run_id, asset).is_err());
}

#[tokio::test]
async fn saved_scan_history_respects_the_sheet_digest_available_for_its_run() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let mut run = fixture.snapshot();
    let criterion = run.inputs.exercise.checklist.criteria[0].id;
    let sheet_id = format!("D-{criterion}-0-1000");
    run.inputs.exercise.demonstration = Some(Demonstration {
        video: crate::exercise::DemonstrationVideo {
            id: Uuid::new_v4(),
            name: "Example.mp4".into(),
            duration_ms: 1000,
            byte_length: 5,
            sha256: store::hash(b"video"),
        },
        clips: vec![DemonstrationClip {
            criterion_id: criterion,
            start_ms: 0,
            end_ms: 1000,
        }],
    });
    let scan = jobs::record(&run.inputs, JobKind::Scan, None, vec![]).unwrap();
    run.checkpoint.jobs = vec![scan.clone()];
    let digest = store::hash(b"first sheet");
    let response = SavedResponse {
        job_id: scan.id.clone(),
        frame_ids: vec![],
        sent_images: vec![],
        reference_hashes: vec![(sheet_id.clone(), digest.clone())],
        output: JobOutput::Scan(crate::model::Completion {
            value: ScanFinding {
                observations: vec![],
            },
            usage: None,
            elapsed_ms: 1,
        }),
    };

    // This is the original inputs.json shape, with only the response recording a sheet digest.
    let path = fixture
        .store
        .directory(fixture.run_id)
        .unwrap()
        .join("inputs.json");
    store::write_json(&path, &run.inputs, true).unwrap();
    fixture
        .store
        .save_checkpoint(fixture.run_id, &run.checkpoint)
        .unwrap();
    fixture.store.save_response(&run, &scan, &response).unwrap();
    assert_eq!(
        fixture.snapshot().responses.as_slice(),
        std::slice::from_ref(&response)
    );
    let error = execute_run(fixture.request(), |_| panic!("unbound run changed"))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("no frozen digest"));

    run.inputs
        .demonstration_sheet_hashes
        .insert(sheet_id.clone(), digest);
    store::write_json(&path, &run.inputs, true).unwrap();
    assert_eq!(fixture.snapshot().responses, [response]);
    run.inputs
        .demonstration_sheet_hashes
        .insert(sheet_id, store::hash(b"other sheet"));
    store::write_json(&path, &run.inputs, true).unwrap();
    assert!(
        matches!(fixture.store.load(fixture.run_id), Err(RunError::Invalid(message))
        if message.contains("digest differs from the frozen run inputs"))
    );
}

fn write_demo(source: &Path, colors: &[[u8; 3]]) {
    let frames = tempfile::tempdir().unwrap();
    for (i, color) in colors.iter().enumerate() {
        image::RgbImage::from_pixel(32, 24, image::Rgb(*color))
            .save(frames.path().join(format!("{i}.png")))
            .unwrap();
    }
    assert!(
        Command::new("ffmpeg")
            .args(["-loglevel", "error", "-framerate", "1", "-i"])
            .arg(frames.path().join("%d.png"))
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(source)
            .status()
            .unwrap()
            .success()
    );
}

fn publish_demo_run(fixture: &Fixture, source: &Path) -> RunInputs {
    let RunSnapshot {
        mut inputs,
        mut checkpoint,
        ..
    } = fixture.snapshot();
    let exercises = &fixture.exercises;
    let mut draft = exercises.load_draft(inputs.exercise.exercise_id).unwrap();
    let import = exercises.import_demonstration(draft.id, source).unwrap();
    draft.demonstration = Some(Demonstration {
        video: import.video.clone(),
        clips: vec![DemonstrationClip {
            criterion_id: draft.checklist.criteria[0].id,
            start_ms: 0,
            end_ms: import.video.duration_ms,
        }],
    });
    let saved = exercises.save_with_import(&draft, Some(&import)).unwrap();
    inputs.id = Uuid::new_v4();
    inputs.exercise = exercises.publish_revision(&saved).unwrap();
    checkpoint.jobs = inputs
        .windows
        .iter()
        .map(|window| jobs::record(&inputs, JobKind::Scan, None, window.frame_ids.clone()).unwrap())
        .collect();
    fixture
        .store
        .create(inputs, &checkpoint, exercises)
        .unwrap()
}

#[test]
#[ignore = "Requires local FFmpeg and FFprobe"]
fn frozen_demonstration_keeps_its_checkpoint_and_ordered_model_panels() {
    let fixture = Fixture::new("http://127.0.0.1:1/v1");
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("instruction.mp4");
    let colors = [[240, 0, 0], [0, 240, 0], [0, 0, 240], [240, 200, 0]];
    write_demo(&source, &colors);
    let inputs = publish_demo_run(&fixture, &source);

    // A historical review and its inference must work after the library and upload are gone.
    fs::remove_file(source).unwrap();
    fs::remove_dir_all(&fixture.exercises.root).unwrap();
    let frozen = fixture.store.load(inputs.id).unwrap();
    assert_eq!(frozen.inputs, inputs);
    let video = &inputs.exercise.demonstration.as_ref().unwrap().video;
    assert_eq!(video.duration_ms, 4000);
    let criterion = inputs.exercise.checklist.criteria[0].id;
    let other = inputs.exercise.checklist.criteria[1].id;
    let frozen_path = fixture.store.demonstration_path(inputs.id, video).unwrap();
    assert_eq!(crate::media::file_hash(&frozen_path).unwrap(), video.sha256);

    let make_job = |criterion_id| {
        jobs::record(&frozen.inputs, JobKind::Recheck, Some(criterion_id), vec![]).unwrap()
    };
    let result = jobs::prepare(
        &fixture.store,
        &frozen,
        &make_job(criterion),
        &Default::default(),
    )
    .unwrap();
    assert!(result.sent_images.is_empty());
    assert_eq!(result.reference_hashes.len(), 1);
    let sheet = &result.request.images[0];
    assert_eq!(sheet.role, ImageRole::Reference);
    assert!(sheet.description.contains(&criterion.to_string()));
    assert!(sheet.description.contains("[0, 1333, 2666, 3999]"));
    assert!(
        jobs::prepare(
            &fixture.store,
            &frozen,
            &make_job(other),
            &Default::default()
        )
        .unwrap()
        .request
        .images
        .is_empty()
    );
    let pixels = image::load_from_memory(&sheet.bytes).unwrap().into_rgb8();
    for (i, expected) in colors.iter().enumerate() {
        let x = [1, 3][i % 2] * pixels.width() / 4;
        let y = [1, 3][i / 2] * pixels.height() / 4;
        assert!(
            pixels
                .get_pixel(x, y)
                .0
                .iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(*b) < 16),
            "unexpected panel {i}"
        );
    }

    // Changing the video invalidates playback even if the run metadata is intact.
    fs::write(&frozen_path, b"changed video").unwrap();
    assert!(fixture.store.demonstration_path(inputs.id, video).is_err());
}

#[tokio::test]
#[ignore = "Requires local FFmpeg and FFprobe"]
async fn a_sheet_from_another_run_is_rejected_by_scans_and_rechecks() {
    let server = ModelServer::new(false);
    let fixture = Fixture::new(&server.base_url);
    let dir = tempfile::tempdir().unwrap();
    let [original, other] = [[200, 0, 0], [0, 0, 200]].map(|color| {
        let source = dir.path().join(format!("{}.mp4", Uuid::new_v4()));
        write_demo(&source, &[color]);
        let inputs = publish_demo_run(&fixture, &source);
        fixture.store.load(inputs.id).unwrap()
    });
    let scan = jobs::record(&original.inputs, JobKind::Scan, None, vec![]).unwrap();
    let prepared = jobs::prepare(&fixture.store, &original, &scan, &Default::default()).unwrap();
    let sheet = &prepared.request.images[0];
    let digest = store::hash(&sheet.bytes);
    assert_eq!(
        original.inputs.demonstration_sheet_hashes[&sheet.id],
        digest
    );
    let other_digest = &other.inputs.demonstration_sheet_hashes[&sheet.id];
    assert_ne!(other_digest, &digest);

    let path = |id| {
        fixture
            .store
            .directory(id)
            .unwrap()
            .join("references")
            .join(format!("{}.jpg", sheet.id))
    };
    let other_sheet = fs::read(path(other.inputs.id)).unwrap();
    assert_eq!(&store::hash(&other_sheet), other_digest);
    let restored = path(original.inputs.id);
    fs::write(&restored, other_sheet).unwrap();
    // Older backups can also restore a matching checksum beside the foreign JPEG.
    store::write_json(&restored.with_extension("json"), other_digest, false).unwrap();

    let mut paused = fixture.store.load(original.inputs.id).unwrap();
    paused.checkpoint.stage = RunStage::Paused;
    fixture
        .store
        .save_checkpoint(paused.inputs.id, &paused.checkpoint)
        .unwrap();
    let request = ExecuteRun {
        run_id: paused.inputs.id,
        ..fixture.request()
    };
    assert!(matches!(execute_run(request, |_| {}).await,
        Err(RunError::Invalid(message)) if message == "Reference image changed"));
    assert!(server.requests.lock().unwrap().is_empty());

    let criterion = paused.inputs.exercise.checklist.criteria[0].id;
    let recheck = jobs::record(&paused.inputs, JobKind::Recheck, Some(criterion), vec![]).unwrap();
    assert!(
        matches!(jobs::prepare(&fixture.store, &paused, &recheck, &Default::default()),
        Err(RunError::Invalid(message)) if message == "Reference image changed")
    );
}
