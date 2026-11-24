//! Shared explicit profiles for local session and analyzer fixtures.

use crate::profiles::{AnalysisProfile, ImageDetailPolicy, ImageSizePolicy};

pub fn analysis_profile(max_images: usize, overlap: usize) -> AnalysisProfile {
    AnalysisProfile {
        id: 1,
        name: "Fixture".into(),
        model: "test-model".into(),
        max_images_per_prompt: max_images,
        max_prompt_span_ms: u64::MAX,
        overlap_frame_sets: overlap,
        image_size: ImageSizePolicy::Original,
        image_detail: ImageDetailPolicy::ProviderDefault,
        max_output_tokens: None,
    }
}
