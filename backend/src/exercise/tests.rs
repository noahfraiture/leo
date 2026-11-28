use std::{fs, io::Cursor, path::Path};

use ::image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use tempfile::TempDir;
use uuid::Uuid;

use super::*;

fn store() -> (TempDir, ExerciseStore) {
    let temporary = tempfile::tempdir().unwrap();
    let store = ExerciseStore::new(temporary.path().join("exercises"));
    (temporary, store)
}

fn criterion(text: &str) -> Criterion {
    Criterion {
        title: String::new(),
        id: Uuid::new_v4(),
        text: text.into(),
    }
}

fn ready_draft(store: &ExerciseStore) -> ExerciseDraft {
    let mut draft = store.create_draft("Storage exercise").unwrap();
    draft.checklist.criteria = vec![criterion("Place the unit in the case.")];
    store.save_draft(&draft).unwrap()
}

#[test]
fn source_based_publications_and_drafts_preserve_the_instructors_original_answers() {
    use serde_json::json;

    let (_temporary, store) = store();
    let draft = ready_draft(&store);
    let publication = store.publish_revision(&draft).unwrap();
    let directory = store.root.join(draft.id.to_string());
    let kept = draft.checklist.criteria[0].id;
    let removed = Uuid::new_v4();
    let preparation = json!({
        "sceneContext": "", "order": "unspecified", "proposal": null, "lastReview": null,
        "reviewedBasis": null,
        "source": {"formatVersion": "operator-text-v1", "criteria": [
            {"id": kept, "text": "Store the unit."}, {"id": removed, "text": "Label the case."}
        ]},
        "questions": [
            {"criterionId": kept, "sourceText": "Store the unit.", "question": "Where?", "answer": "In the case."},
            {"criterionId": removed, "sourceText": "Label the case.", "question": "Which label?", "answer": "The blue one."}
        ]
    });
    let old_json = |mut record: serde_json::Value| {
        record["checklist"]["criteria"][0]
            .as_object_mut()
            .unwrap()
            .remove("title");
        record["preparation"] = preparation.clone();
        serde_json::to_vec_pretty(&record).unwrap()
    };
    let original = old_json(json!(draft));
    fs::write(directory.join("draft.json"), &original).unwrap();
    let revision_path = directory
        .join("revisions")
        .join(format!("{}.json", publication.id));
    let published_bytes = old_json(json!(publication));
    fs::write(&revision_path, &published_bytes).unwrap();

    let mut editable = store.list().unwrap().drafts.pop().unwrap();
    assert_eq!(editable.preparation.questions.len(), 1);
    assert_eq!(
        editable.preparation.questions[0].source_text,
        "Store the unit."
    );
    assert_eq!(fs::read(directory.join("draft.json")).unwrap(), original);
    editable.name = "Renamed exercise".into();
    let mut saved = store.save_draft(&editable).unwrap();
    assert_eq!(store.load_draft(draft.id).unwrap(), saved);
    // The instructor confirms the rewritten step before publishing a current revision.
    saved.preparation.questions[0].source_text = saved.checklist.criteria[0].text.clone();
    let saved = store.save_draft(&saved).unwrap();
    let newer = store.publish_revision(&saved).unwrap();
    let revisions = store.revisions(draft.id).unwrap();
    assert_eq!(revisions[1], newer);
    let answers = &revisions[0].preparation.questions;
    assert_eq!(
        (answers[0].criterion_id, answers[0].answer.as_str()),
        (kept, "In the case.")
    );
    assert_eq!(
        (answers[1].criterion_id, answers[1].answer.as_str()),
        (removed, "The blue one.")
    );
    assert_eq!(fs::read(revision_path).unwrap(), published_bytes);
    let archives: Vec<_> = fs::read_dir(&directory)
        .unwrap()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("draft-original-")
        })
        .collect();
    assert_eq!(archives.len(), 1);
    assert_eq!(fs::read(archives[0].path()).unwrap(), original);
}

#[test]
fn discarding_a_staged_replacement_releases_only_its_temporary_video() {
    let (temporary, store) = store();
    let source = temporary.path().join("example.mp4");
    assert!(
        std::process::Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=blue:size=32x24:duration=0.2",
                "-c:v",
                "libx264"
            ])
            .arg(&source)
            .status()
            .unwrap()
            .success()
    );
    let mut draft = ready_draft(&store);
    let original = store.import_demonstration(draft.id, &source).unwrap();
    draft.demonstration = Some(Demonstration {
        video: original.video.clone(),
        clips: Vec::new(),
    });
    let mut saved = store.save_with_import(&draft, Some(&original)).unwrap();
    let published = store.publish_revision(&saved).unwrap();
    let original_temp = original.media.path.clone();
    assert!(
        original.media.open().is_ok(),
        "an open editor can continue previewing after saving"
    );
    drop(original);
    assert!(!original_temp.exists());

    let replacement = store.import_demonstration(saved.id, &source).unwrap();
    let replacement_temp = replacement.media.path.clone();
    let replacement_id = replacement.video.id;
    let assets = store.root.join(saved.id.to_string()).join("assets");
    let mut edited = saved.clone();
    edited.demonstration.as_mut().unwrap().video = replacement.video.clone();

    // An intervening save cannot promote the abandoned replacement or collect the original.
    saved.name = "Another edit".into();
    store.save_draft(&saved).unwrap();
    assert!(matches!(
        store.save_with_import(&edited, Some(&replacement)),
        Err(Error::StaleDraft)
    ));
    assert!(replacement_temp.is_file());
    drop(replacement);
    assert!(!replacement_temp.exists());
    assert!(!assets.join(format!("{replacement_id}.mp4")).exists());
    assert!(!assets.join(format!("{replacement_id}.json")).exists());
    assert!(
        store
            .demonstration_path(draft.id, &published.demonstration.unwrap().video)
            .is_ok()
    );
}

#[test]
fn oversized_json_cannot_replace_a_readable_exercise_draft() {
    let (_temporary, store) = store();
    let saved = ready_draft(&store);
    let path = store.root.join(saved.id.to_string()).join("draft.json");
    let original = fs::read(&path).unwrap();
    let mut edited = saved.clone();
    edited.checklist.criteria[0].text = "x".repeat(16 * 1024 * 1024);

    assert!(store.save_draft(&edited).is_err());
    assert_eq!(fs::read(path).unwrap(), original);
    assert_eq!(store.load_draft(saved.id).unwrap(), saved);
}

#[test]
fn corrupt_drafts_do_not_hide_other_saved_exercises() {
    let (_temporary, store) = store();
    let valid = ready_draft(&store);
    let broken = store.create_draft("Damaged configuration").unwrap();
    let path = store.root.join(broken.id.to_string()).join("draft.json");
    fs::write(&path, b"broken JSON").unwrap();

    let catalog = store.list().unwrap();
    assert_eq!(catalog.drafts, vec![valid.clone()]);
    assert_eq!(catalog.unavailable.len(), 1);
    assert_eq!(catalog.unavailable[0].exercise_id, broken.id);
    assert_eq!(catalog.unavailable[0].directory, path.parent().unwrap());
    assert!(matches!(catalog.unavailable[0].source, Error::Json(_)));
    assert_eq!(store.load_draft(valid.id).unwrap(), valid);
    assert_eq!(fs::read(path).unwrap(), b"broken JSON");
}

#[test]
fn noncanonical_folder_names_cannot_duplicate_a_configuration_identity() {
    let (_temporary, store) = store();
    let draft = ready_draft(&store);
    let alias = store.root.join(draft.id.simple().to_string());
    fs::create_dir(&alias).unwrap();
    fs::copy(
        store.root.join(draft.id.to_string()).join("draft.json"),
        alias.join("draft.json"),
    )
    .unwrap();

    let catalog = store.list().unwrap();

    assert_eq!(catalog.drafts, vec![draft]);
    assert_eq!(catalog.unavailable.len(), 1);
    assert_eq!(catalog.unavailable[0].directory, alias);
    assert!(matches!(
        catalog.unavailable[0].source,
        Error::InvalidStorageEntry
    ));
}

fn encoded_image(format: ImageFormat) -> Vec<u8> {
    let pixels = RgbImage::from_fn(2, 3, |x, y| Rgb([x as u8 * 100, y as u8 * 70, 90]));
    let mut output = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(pixels)
        .write_to(&mut output, format)
        .unwrap();
    output.into_inner()
}

fn attach_reference(store: &ExerciseStore, draft: &mut ExerciseDraft, source: &Path) -> ImageAsset {
    fs::write(source, encoded_image(ImageFormat::Png)).unwrap();
    let image = store.import_reference(draft.id, source).unwrap();
    draft.references.push(ReferenceAsset {
        image: image.clone(),
        caption: "The open storage case".into(),
    });
    image
}

#[test]
fn publishing_requires_the_saved_operator_text() {
    let (_temporary, store) = store();
    let mut draft = ready_draft(&store);
    draft.checklist.criteria[0].text = "Close the case.".into();
    assert!(matches!(
        store.publish_revision(&draft),
        Err(Error::StaleDraft)
    ));
    assert!(store.revisions(draft.id).unwrap().is_empty());
}

#[test]
fn later_edits_do_not_change_a_published_checklist() {
    let (_temporary, store) = store();
    let mut draft = ready_draft(&store);
    let revision = store.publish_revision(&draft).unwrap();
    draft.checklist.criteria[0].text = "Close the case.".into();
    let draft = store.save_draft(&draft).unwrap();
    let newer = store.publish_revision(&draft).unwrap();
    assert_ne!(revision.id, newer.id);
    assert_eq!(
        store.load_revision(draft.id, revision.id).unwrap(),
        revision
    );
}

#[test]
fn stale_writers_cannot_replace_newer_edits() {
    let (_temporary, store) = store();
    let original = ready_draft(&store);
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let writers = ["Left", "Right"].map(|name| {
        let store = store.clone();
        let barrier = barrier.clone();
        let mut edited = original.clone();
        edited.name = name.into();
        std::thread::spawn(move || {
            barrier.wait();
            store.save_draft(&edited)
        })
    });
    let results = writers.map(|writer| writer.join().unwrap());
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|result| matches!(result, Err(Error::StaleDraft)))
            .count(),
        1
    );
    let winner = results.into_iter().find_map(Result::ok).unwrap();
    assert_eq!(store.load_draft(original.id).unwrap(), winner);
}

#[test]
fn object_captions_apply_to_the_exercise_after_its_checkpoints_change() {
    let (temporary, store) = store();
    let mut draft = ready_draft(&store);
    attach_reference(&store, &mut draft, &temporary.path().join("case.png"));
    draft.checklist.criteria = vec![criterion("Close the case.")];
    let saved = store.save_draft(&draft).unwrap();
    let published = store.publish_revision(&saved).unwrap();
    assert_eq!(published.references[0].caption, "The open storage case");

    let mut unfinished = saved;
    unfinished.references[0].caption.clear();
    let saved = store.save_draft(&unfinished).unwrap();
    assert!(matches!(
        store.publish_revision(&saved),
        Err(Error::Invalid(_))
    ));
}

#[test]
#[ignore = "Requires local FFmpeg and FFprobe"]
fn demonstration_import_accepts_common_containers_and_rejects_a_playlist() {
    let (temporary, store) = store();
    let draft = ready_draft(&store);
    for extension in ["mp4", "mov", "mkv", "webm", "avi"] {
        let source = temporary.path().join(format!("example.{extension}"));
        assert!(
            std::process::Command::new("ffmpeg")
                .args([
                    "-nostdin",
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=blue:size=32x24:rate=5:duration=1",
                    "-threads",
                    "1"
                ])
                .arg(&source)
                .status()
                .unwrap()
                .success()
        );
        let staged = store.import_demonstration(draft.id, &source).unwrap();
        assert_eq!(staged.video.duration_ms, 1000, "{extension}");
    }

    let playlist = temporary.path().join("playlist.mp4");
    fs::write(&playlist, "ffconcat version 1.0\nfile 'example.mp4'\n").unwrap();
    assert!(matches!(
        store.import_demonstration(draft.id, &playlist),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn demonstration_ranges_must_fit_the_video_and_an_existing_checkpoint() {
    let (_temporary, store) = store();
    let mut draft = ready_draft(&store);
    let checkpoint = draft.checklist.criteria[0].id;
    draft.demonstration = Some(Demonstration {
        video: DemonstrationVideo {
            id: Uuid::new_v4(),
            name: "Packing.mp4".into(),
            byte_length: 1,
            sha256: "0".repeat(64),
            duration_ms: 4000,
        },
        clips: Vec::new(),
    });
    for (criterion_id, start_ms, end_ms, valid) in [
        (checkpoint, 0, 4000, true),
        (checkpoint, 0, 4001, false),
        (checkpoint, 500, 500, false),
        (checkpoint, 501, 500, false),
        (Uuid::new_v4(), 0, 100, false),
    ] {
        draft.demonstration.as_mut().unwrap().clips = vec![DemonstrationClip {
            criterion_id,
            start_ms,
            end_ms,
        }];
        assert_eq!(draft.validate().is_ok(), valid);
    }
}

#[test]
fn import_preserves_original_bytes_and_detects_format_from_content() {
    let (temporary, store) = store();
    let draft = ready_draft(&store);
    let source = temporary.path().join("misleading.jpg");
    let original = encoded_image(ImageFormat::Png);
    fs::write(&source, &original).unwrap();
    let image = store.import_reference(draft.id, &source).unwrap();
    assert_eq!(image.media_type, ImageMediaType::Png);
    assert_eq!(store.read_reference(draft.id, &image).unwrap(), original);
    assert!(store.load_draft(draft.id).unwrap().references.is_empty());
}

#[test]
fn corrupt_image_is_rejected_without_publishing_an_asset() {
    let (temporary, store) = store();
    let draft = ready_draft(&store);
    let source = temporary.path().join("broken.png");
    let mut bytes = encoded_image(ImageFormat::Png);
    bytes.truncate(bytes.len() / 2);
    fs::write(&source, bytes).unwrap();
    assert!(store.import_reference(draft.id, &source).is_err());
    assert!(
        !store
            .root
            .join(draft.id.to_string())
            .join("assets")
            .exists()
    );
}

#[test]
fn oversized_upload_is_rejected_before_decode() {
    let (temporary, store) = store();
    let draft = ready_draft(&store);
    let source = temporary.path().join("oversized.png");
    fs::File::create(&source)
        .unwrap()
        .set_len(MAX_IMAGE_BYTES + 1)
        .unwrap();
    assert!(matches!(
        store.import_reference(draft.id, &source),
        Err(Error::ImageTooLarge)
    ));
}

#[test]
fn changed_asset_bytes_block_publication() {
    let (temporary, store) = store();
    let mut draft = ready_draft(&store);
    let asset = attach_reference(&store, &mut draft, &temporary.path().join("case.png"));
    let draft = store.save_draft(&draft).unwrap();
    let path = store
        .root
        .join(draft.id.to_string())
        .join("assets")
        .join(format!("{}.png", asset.id));
    fs::write(path, b"altered after import").unwrap();
    assert!(matches!(
        store.publish_revision(&draft),
        Err(Error::ChangedAsset(_))
    ));
}

#[test]
fn removed_draft_references_remain_available_to_saved_revisions() {
    let (temporary, store) = store();
    let mut draft = ready_draft(&store);
    let asset = attach_reference(&store, &mut draft, &temporary.path().join("case.png"));
    let mut draft = store.save_draft(&draft).unwrap();
    let revision = store.publish_revision(&draft).unwrap();
    draft.references.clear();
    store.save_draft(&draft).unwrap();
    assert_eq!(
        store
            .load_revision(draft.id, revision.id)
            .unwrap()
            .references[0]
            .image,
        asset
    );
    assert!(store.read_reference(draft.id, &asset).is_ok());
}

#[test]
fn preview_applies_exif_orientation_without_modifying_original() {
    let (temporary, store) = store();
    let draft = ready_draft(&store);
    let jpeg = encoded_image(ImageFormat::Jpeg);
    // One little-endian EXIF entry: Orientation=6 (90 degrees clockwise).
    let exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    let mut original = vec![0xff, 0xd8, 0xff, 0xe1];
    original.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
    original.extend_from_slice(exif);
    original.extend_from_slice(&jpeg[2..]);
    let source = temporary.path().join("rotated.jpg");
    fs::write(&source, &original).unwrap();
    let asset = store.import_reference(draft.id, &source).unwrap();
    let preview = store.preview_reference(draft.id, &asset, 100).unwrap();
    assert_eq!((asset.width, asset.height, asset.orientation), (2, 3, 6));
    assert_eq!((preview.width, preview.height), (3, 2));
    assert_eq!(store.read_reference(draft.id, &asset).unwrap(), original);
}

#[cfg(unix)]
#[test]
fn symlink_uploads_are_rejected() {
    let (temporary, store) = store();
    let draft = ready_draft(&store);
    let original = temporary.path().join("original.png");
    fs::write(&original, encoded_image(ImageFormat::Png)).unwrap();
    let link = temporary.path().join("linked.png");
    std::os::unix::fs::symlink(original, &link).unwrap();
    assert!(matches!(
        store.import_reference(draft.id, &link),
        Err(Error::InvalidStorageEntry)
    ));
}
