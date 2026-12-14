use crate::{
    analysis::{AnalysisContext, PlaybackCommand},
    media::{timeline, timestamp},
};
use backend::analysis::EvidenceManifest;
use dioxus::prelude::*;
use std::ops::Range;
use uuid::Uuid;

/// Pad each cited moment by two seconds, then merge touching intervals across camera angles.
pub fn cited_clips(evidence: &EvidenceManifest, ids: &[String]) -> Vec<Range<u64>> {
    const PADDING_MS: u64 = 2_000;
    let mut times: Vec<_> = ids
        .iter()
        .filter_map(|id| evidence.frame(id))
        .map(|frame| frame.session_offset_ms)
        .collect();
    times.sort_unstable();
    let mut clips: Vec<Range<u64>> = Vec::new();
    for time in times {
        let start = time.saturating_sub(PADDING_MS);
        let end = time.saturating_add(PADDING_MS).min(evidence.duration_ms);
        if start >= end {
            continue;
        }
        if let Some(last) = clips.last_mut()
            && start <= last.end
        {
            last.end = end;
        } else {
            clips.push(start..end);
        }
    }
    clips
}

/// Play the cited intervals of a finding or historical correction on the shared recording clock.
#[component]
pub fn CitedClips(session_id: Uuid, run_id: Uuid, clips: Vec<Range<u64>>) -> Element {
    let context = use_context::<AnalysisContext>();
    if clips.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "flex flex-wrap items-center gap-2", role: "group", aria_label: "Cited clips",
            span { class: "text-sm font-medium", "Cited clips" }
            for Range { start, end } in clips {
                button {
                    key: "{start}-{end}",
                    class: "btn btn-outline btn-sm",
                    r#type: "button",
                    "data-clip-start-ms": "{start}",
                    "data-clip-end-ms": "{end}",
                    onclick: move |_| PlaybackCommand::PlayClip { start, end }.send(context, session_id, run_id),
                    "Play {clip_time(start)} to {clip_time(end)}"
                }
            }
        }
    }
}

fn clip_time(ms: u64) -> String {
    if ms.is_multiple_of(1_000) {
        timeline(ms)
    } else {
        timestamp(ms)
    }
}
