use super::citations::cited_clips;
use crate::analysis::test_snapshot;
use backend::analysis::RunStage;
use uuid::Uuid;

#[test]
fn cited_clips_merge_touching_padding_across_angles_and_keep_real_gaps() {
    let mut snapshot = test_snapshot(Uuid::new_v4(), Uuid::new_v4(), RunStage::Ready);
    let evidence = &mut snapshot.checkpoint.evidence;
    evidence.duration_ms = 11_000;
    let template = &evidence.frames[0];
    evidence.frames = [
        (1, 4_500),
        (2, 10_300),
        (2, 500),
        (2, 4_500),
        (1, 4_900),
        (1, 8_901),
        (1, 6_900),
    ]
    .into_iter()
    .map(|(camera_id, session_offset_ms)| {
        let mut frame = template.clone();
        frame.id = format!("C{camera_id}-T{session_offset_ms}");
        frame.camera_id = camera_id;
        frame.session_offset_ms = session_offset_ms;
        frame
    })
    .collect();
    // The uncited frame at 6.9 s would bridge the gap.
    let ids = [
        "C1-T4500",
        "C2-T10300",
        "C2-T500",
        "C2-T4500",
        "C1-T4900",
        "C1-T8901",
        "C2-T500",
        "unknown",
    ]
    .map(String::from);
    assert_eq!(cited_clips(evidence, &ids), [0..6_900, 6_901..11_000]);
}

#[test]
fn cameras_with_the_same_recorded_name_remain_distinguishable() {
    let cameras = super::labels::RecordedCameras(
        [1, 2]
            .into_iter()
            .map(|id| backend::session::SessionCamera {
                id,
                name: "Overhead".into(),
                enabled: true,
            })
            .collect(),
    );
    assert_eq!(cameras.name(1), "Overhead (Camera 1)");
    assert_eq!(cameras.name(2), "Overhead (Camera 2)");
}
