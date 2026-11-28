//! Controls shared by the exercise author and instructor when previewing an example.
use dioxus::prelude::*;

/// Play a range in an already mounted native video, stopping at the end of the example.
pub fn play_reference_clip(video_id: String, start_ms: u64, end_ms: u64) {
    spawn(async move {
        let player = document::eval(include_str!("reference_clip.js"));
        let _ = player.send((video_id, start_ms, end_ms));
        let _ = player.await;
    });
}
