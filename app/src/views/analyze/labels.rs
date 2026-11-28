pub use crate::media::{timeline, timestamp};
use backend::analysis::{Judgment, RunStage};
use backend::session::SessionCamera;

pub fn count_label(count: usize, noun: &str) -> String {
    let suffix = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{suffix}")
}

/// Names frozen in the selected recording, shared by its player and evidence links.
#[derive(Clone)]
pub struct RecordedCameras(pub Vec<SessionCamera>);

impl RecordedCameras {
    pub fn name(&self, id: u32) -> String {
        let Some(name) = self
            .0
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.name.trim())
            .filter(|name| !name.is_empty())
        else {
            return format!("Camera {id}");
        };
        if self.0.iter().any(|c| c.id != id && c.name.trim() == name) {
            return format!("{name} (Camera {id})");
        }
        name.to_owned()
    }
}

pub fn judgment_label(judgment: Judgment) -> &'static str {
    match judgment {
        Judgment::Met => "Met",
        Judgment::NotMet => "Not met",
        Judgment::CannotVerify => "Cannot verify",
    }
}

pub fn judgment_class(judgment: Judgment) -> &'static str {
    match judgment {
        Judgment::Met => "badge badge-success",
        Judgment::NotMet => "badge badge-error",
        Judgment::CannotVerify => "badge badge-warning",
    }
}

pub fn stage_label(stage: RunStage) -> &'static str {
    match stage {
        RunStage::Preparing => "Preparing evidence",
        RunStage::Scanning => "Scanning the complete checklist",
        RunStage::Consolidating => "Assembling checklist results",
        RunStage::Rechecking => "Checking uncertain findings",
        RunStage::Ready => "Ready for review",
        RunStage::Paused => "Processing paused",
    }
}

pub fn recorded_at(milliseconds: i64) -> String {
    chrono::DateTime::from_timestamp_millis(milliseconds)
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%d %b %Y, %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "Unknown recording date".into())
}
