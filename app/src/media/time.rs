/// Elapsed media time in minutes and seconds, with hours for longer recordings.
pub fn timeline(milliseconds: u64) -> String {
    let seconds = milliseconds / 1000;
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

/// A precise video timestamp for a citation, playback position or marked clip boundary.
pub fn timestamp(milliseconds: u64) -> String {
    format!("{}.{:03}", timeline(milliseconds), milliseconds % 1000)
}
