//! Explicit sampling and model settings shared by recording metadata and analysis.

mod error;
mod model;

pub use error::Error;
pub use model::{AnalysisProfile, ImageDetailPolicy, ImageSizePolicy, validate_analysis_profiles};

#[cfg(test)]
mod tests;
