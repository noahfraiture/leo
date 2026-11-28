//! Measure zoom in recorded pixels using a fixed white rectangle on a black field.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

pub fn create(directory: &Path) -> PathBuf {
    let fixture = directory.join("center.mp4");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=black:s=320x180:r=15,drawbox=x=80:y=45:w=160:h=90:c=white:t=fill",
                "-t",
                "1",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p"
            ])
            .arg(&fixture)
            .status()
            .unwrap()
            .success()
    );

    fixture
}

pub fn assert_framing(path: &Path, zoomed_in_then_out: bool) {
    let frames = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(path)
        .args([
            "-vf",
            "scale=1:1:flags=area",
            "-pix_fmt",
            "gray",
            "-f",
            "rawvideo",
            "-",
        ])
        .output()
        .unwrap();
    assert!(frames.status.success());
    let brightness = frames.stdout;
    assert!(brightness.len() >= 60);
    // Wide frames have a white center occupying 25% of the picture.
    // One fixture step enlarges it to about 44%. Require sustained runs.
    let runs: Vec<_> = brightness.chunk_by(|a, b| (*a > 90) == (*b > 90)).collect();
    let framing: Vec<_> = runs.iter().map(|run| run[0] > 90).collect();
    if zoomed_in_then_out {
        assert_eq!(framing, [false, true, false]);
    } else {
        assert_eq!(framing, [false]);
    }
    assert!(runs.iter().all(|run| run.len() >= 8));
}
