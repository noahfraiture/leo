//! Root-owned analysis runs, playback preparation, and operator correction tasks.

mod execution;
mod playback;
mod references;
mod review;
mod state;
mod storage;

pub use execution::{recheck, resume, start};
pub use playback::{PlaybackSource, seek_playback};
pub use references::load_references;
pub use review::{save_assessment, save_checkpoint};
pub use state::{AnalysisContext, AnalysisPageState, AnalysisTab, use_analysis_context};
pub use storage::load_session;

#[cfg(test)]
mod test_fixture;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub use references::load_images as load_reference_previews;
#[cfg(test)]
pub use test_fixture::snapshot as test_snapshot;
