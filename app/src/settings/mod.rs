//! Persistent application configuration and its validated runtime representation.
//!
//! A missing file starts first-run setup. Saving a new analysis preset affects subsequent work.
//! Camera, storage and other application settings take effect after restart.

mod error;
mod model;
mod store;

pub use error::{Error, ValidationError, ValidationErrors};
pub use model::{CameraSettings, LogLevel, Settings, WorkflowSettings};
pub use store::{ResolvedSettings, SettingsStore};
