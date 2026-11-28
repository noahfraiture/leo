//! Pinned vision model assets and the local inference process owned by Leo.

mod assets;
mod catalog;
mod error;
mod server;

pub use assets::{ModelFiles, ensure_model};
pub use catalog::ModelPreset;
pub use error::{AssetError, ServerError};
pub use server::{ManagedRuntime, RuntimeStatus};
