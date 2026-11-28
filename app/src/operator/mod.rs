//! Operator-facing recording and completed-session state and orchestration.

mod catalog;
mod error;
mod files;
mod recording;
mod state;

pub use catalog::spawn_session_refresh;
pub use error::Error;
pub use files::spawn_open_folder;
pub use recording::{
    handle_recorder_event, handle_recorder_event_channel_closed, set_participation,
    spawn_fault_cleanup, spawn_start_session, spawn_stop_session, spawn_zoom_camera,
};
pub use state::{
    FaultSessionRequest, OperatorState, SessionRunState, StartSessionRequest, StopSessionRequest,
    ZoomState,
};
