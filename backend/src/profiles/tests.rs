use super::{AnalysisProfile, ImageSizePolicy, validate_analysis_profiles};

#[test]
fn validates_analysis_profile_limits_and_identity() {
    let base = crate::tests::analysis_profile(8, 2);
    validate_analysis_profiles(std::slice::from_ref(&base)).unwrap();
    for invalid in [
        AnalysisProfile {
            model: " ".into(),
            ..base.clone()
        },
        AnalysisProfile {
            max_images_per_prompt: 0,
            ..base.clone()
        },
        AnalysisProfile {
            max_prompt_span_ms: 0,
            ..base.clone()
        },
        AnalysisProfile {
            overlap_frame_sets: 8,
            ..base.clone()
        },
        AnalysisProfile {
            max_output_tokens: Some(0),
            ..base.clone()
        },
        AnalysisProfile {
            image_size: ImageSizePolicy::MaximumLongEdge(0),
            ..base.clone()
        },
    ] {
        assert!(invalid.validate().is_err());
    }
    assert!(
        validate_analysis_profiles(&[base.clone(), AnalysisProfile { id: 2, ..base }]).is_err()
    );
}
