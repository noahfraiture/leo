//! Shared local media conversion and original-file verification.

mod file;
mod hash;
mod process;

pub use file::{MediaFile, canonical_entry};
pub use hash::file_hash;
pub use process::{run, run_with_input, stop_media_processes};
