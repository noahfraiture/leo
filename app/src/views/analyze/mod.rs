#[allow(clippy::module_inception)]
mod analyze;
mod assessment;
mod checkpoints;
mod citations;
mod configuration;
mod evaluation;
mod evidence;
#[cfg(test)]
#[path = "tests/findings.rs"]
mod findings_tests;
mod footage;
mod history;
mod judgment;
mod labels;
mod progress;
mod recordings;
mod references;
#[cfg(all(test, unix))]
#[path = "tests/render.rs"]
mod render_tests;
mod review_history;
mod run_settings;
mod setup;

pub use analyze::Analyze;
