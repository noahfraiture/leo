use dioxus::prelude::*;

use crate::preview::PreviewFeed;

const READER_PROGRAM: &str = include_str!("reader.js");

/// Owns one mounted camera's live reader and its preview error state.
#[component]
pub fn CameraFeed(feed: PreviewFeed) -> Element {
    let mut error = use_signal(|| None::<String>);
    let mut player_channel = use_signal(|| None::<document::Eval>);
    // A delayed script/configuration delivery must not claim a later mount with the same DOM ID.
    let mount_id = use_hook(|| uuid::Uuid::new_v4().to_string());
    let config = serde_json::json!({
        "video_id": feed.video_id.clone(),
        "whep_url": feed.whep_url.clone(),
        "access_password": feed.access_password.clone(),
        "mount_id": mount_id.clone(),
    });

    use_effect(move || {
        let mut reader = document::eval(READER_PROGRAM);
        if let Err(send_error) = reader.send(&config) {
            error.set(Some(format!("Failed to start live preview: {send_error}")));
            return;
        }
        player_channel.set(Some(reader));
        spawn(async move {
            while let Ok(status) = reader.recv::<Option<String>>().await {
                error.set(status);
            }
        });
    });

    use_drop(move || {
        if let Some(eval) = player_channel.peek().as_ref() {
            let _ = eval.send(());
        }
    });

    rsx! {
        figure { class: "relative aspect-video overflow-hidden bg-neutral text-neutral-content",
            video {
                id: feed.video_id.clone(),
                "data-preview-owner": mount_id,
                class: "absolute inset-0 h-full w-full object-contain",
                aria_label: "Live preview of {feed.name}",
                autoplay: true,
                muted: true,
                playsinline: true,
            }
            if let Some(message) = error() {
                p {
                    class: "absolute inset-0 grid place-items-center bg-neutral p-3 text-center text-sm",
                    role: "alert",
                    aria_live: "assertive",
                    "{message}"
                }
            }
        }
    }
}
