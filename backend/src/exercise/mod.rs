//! Operator-owned checklists and manually labeled reference images.
//! Blocking store operations publish immutable revisions; model proposals never publish them.

mod ambiguity;
mod demonstration;
mod error;
mod image;
mod legacy;
mod model;
mod persistence;
mod preparation;
mod store;

pub use ambiguity::check_for_ambiguity;
pub use demonstration::{
    Demonstration, DemonstrationClip, DemonstrationVideo, StagedDemonstration,
};
pub use error::{Error, Result, UnavailableExercise};
pub use image::{
    ImageAsset, ImageMediaType, MAX_IMAGE_BYTES, MAX_IMAGE_PIXELS, ReferenceAsset,
    ReferencePreview, preview_reference_bytes,
};
pub use model::{Checklist, Criterion, ExerciseDraft, ExerciseRevision};
pub use preparation::{ChecklistOrder, Clarification, Preparation};
pub use store::{ExerciseCatalog, ExerciseStore};

#[cfg(test)]
mod tests;
