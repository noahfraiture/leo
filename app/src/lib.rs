//! Leo's desktop entry point and internal application composition.

#[cfg(target_os = "windows")]
compile_error!("Leo does not support Windows.");

mod analysis;
mod components;
mod desktop;
#[cfg(feature = "desktop-e2e")]
mod e2e;
mod exercises;
mod inference;
mod logging;
mod media;
#[cfg(all(test, feature = "paid-openai-evaluations"))]
#[path = "evaluations/openai.rs"]
mod openai_evaluations;
mod operator;
mod preview;
mod route;
mod settings;
#[cfg(all(test, unix))]
#[path = "tests/support.rs"]
mod test_support;
mod views;

use desktop::RuntimeAvailability;
pub use desktop::launch;
#[cfg(feature = "desktop-e2e")]
pub use e2e::launch as launch_desktop_e2e;
#[cfg(feature = "desktop-e2e")]
pub use media::{launch_clip_playback_probe, launch_playback_probe};
use route::Route;

#[cfg(all(test, feature = "paid-openai-evaluations"))]
fn test_analysis_profile(max_images: usize, overlap: usize) -> backend::profiles::AnalysisProfile {
    backend::profiles::AnalysisProfile {
        id: 1,
        name: "Fixture".into(),
        model: "test-model".into(),
        max_images_per_prompt: max_images,
        max_prompt_span_ms: u64::MAX,
        overlap_frame_sets: overlap,
        image_size: backend::profiles::ImageSizePolicy::Original,
        image_detail: backend::profiles::ImageDetailPolicy::ProviderDefault,
        max_output_tokens: None,
    }
}

#[cfg(test)]
fn test_settings(cameras: Vec<settings::CameraSettings>) -> settings::Settings {
    settings::Settings {
        next_camera_id: cameras.iter().map(|camera| camera.id).max().unwrap_or(0) + 1,
        cameras,
        ..Default::default()
    }
}
