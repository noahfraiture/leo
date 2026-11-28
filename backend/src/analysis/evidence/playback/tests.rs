use super::*;
use crate::analysis::{CandidateFrame, RecordingSource};

#[test]
fn source_verification_is_reused_until_the_recording_changes() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("segment.mkv");
    fs::write(&path, b"original").unwrap();
    let source = RecordingSource {
        relative_path: "segment.mkv".into(),
        camera_id: 1,
        start_utc_ms: 0,
        end_utc_ms: 60_000,
        size_bytes: 8,
        sha256: crate::media::file_hash(&path).unwrap(),
    };
    let recordings = PlaybackRecordings::default();
    let first = recordings.verify(&path, &source).unwrap();
    assert!(Arc::ptr_eq(
        &first,
        &recordings.verify(&path, &source).unwrap()
    ));
    fs::write(&path, b"modified").unwrap();
    assert!(recordings.verify(&path, &source).is_err());

    let restored = directory.path().join("restored.mkv");
    fs::write(&restored, b"original").unwrap();
    fs::rename(restored, &path).unwrap();
    assert!(!Arc::ptr_eq(
        &first,
        &recordings.verify(&path, &source).unwrap()
    ));
}

#[test]
fn linked_cache_entries_cannot_become_playback_assets() {
    let directory = tempfile::tempdir().unwrap();
    let cache = directory.path().canonicalize().unwrap().join("playback");
    fs::create_dir(&cache).unwrap();
    let source = directory.path().join("outside.mp4");
    fs::write(&source, b"private media").unwrap();
    let source = MediaFile::inspect(&source).unwrap();
    let digest = source.sha256().unwrap();
    let name = format!(
        "{:x}.mp4",
        Sha256::digest(format!("playback-v1:{digest}:0:1000"))
    );
    std::os::unix::fs::symlink(&source.path, cache.join(name)).unwrap();
    assert!(cached_clip(&cache, &source, &digest, 0, 1000).is_err());
}
#[test]
fn playback_uses_the_same_recording_clock_across_preroll_late_starts_and_gaps() {
    let source = |start_utc_ms, end_utc_ms| RecordingSource {
        relative_path: "recording.mkv".into(),
        camera_id: 1,
        start_utc_ms,
        end_utc_ms,
        size_bytes: 1,
        sha256: "hash".into(),
    };
    // Session starts at UTC 10s. The first camera already ran for 1s, the other joins at 2s.
    let window = |start, end| segment_interval(10_000, &source(start, end), 500, 4_000);
    assert_eq!(window(9_000, 15_000), Some((500, 1_500, 3_500)));
    assert_eq!(window(12_000, 13_000), Some((2_000, 0, 1_000)));
    assert_eq!(window(13_500, 15_000), Some((3_500, 0, 500)));
    assert_eq!(window(14_000, 15_000), None);
    assert_eq!(window(9_000, 10_500), None);
}

#[test]
fn inconsistent_citation_timelines_fail_before_opening_media() {
    let source = RecordingSource {
        relative_path: "missing.mkv".into(),
        camera_id: 1,
        start_utc_ms: 1000,
        end_utc_ms: 6000,
        size_bytes: 1,
        sha256: "hash".into(),
    };
    let mut manifest = EvidenceManifest {
        session_id: uuid::Uuid::new_v4(),
        session_start_utc_ms: 2000,
        duration_ms: 4000,
        sources: vec![source],
        frames: vec![],
        frame_sets: vec![],
        warnings: vec![],
        eligible_periods: vec![],
    };
    for (camera, recording, session) in [
        (1, 0, 0),
        (2, 2000, 1000),
        (1, 2000, u64::MAX),
        (1, 9000, 8000),
    ] {
        manifest.frames = vec![CandidateFrame {
            id: "frame".into(),
            camera_id: camera,
            source_index: 0,
            session_offset_ms: session,
            recording_offset_ms: recording,
        }];
        let error = prepare_playback(
            Path::new("/missing"),
            &manifest,
            "frame",
            3000,
            3000,
            Path::new("/missing/cache"),
        )
        .unwrap_err();
        assert!(matches!(error, EvidenceError::Invalid(_)), "{error}");
    }
}
