//! Controls shared by the exercise author and instructor when previewing an example.
use crate::media::timestamp;
use dioxus::prelude::*;

/// Play, pause or resume this range in the shared demonstration video.
#[component]
pub fn ReferenceClipButton(video_id: String, start_ms: u64, end_ms: u64) -> Element {
    let id = format!("{video_id}-clip-{start_ms}-{end_ms}");
    rsx! {
        button {
            id: "{id}",
            r#type: "button",
            class: "btn btn-outline btn-sm",
            aria_controls: "{video_id}",
            onclick: move |_| {
                let player = document::eval(include_str!("reference_clip.js"));
                let _ = player.send((&id, start_ms, end_ms));
                async move { let _ = player.await; }
            },
            span { "data-clip-action": "", "Play" }
            " {timestamp(start_ms)} – {timestamp(end_ms)}"
        }
    }
}
