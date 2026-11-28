#[allow(clippy::module_inception)]
mod analyze;
mod assessment;
mod citations;
mod configuration;
mod judgment;
mod review_history;
mod evaluation;
mod evidence;
mod footage;
mod references;
#[cfg(test)]
#[path = "tests/findings.rs"]
mod findings_tests;
mod labels;
mod progress;
mod recordings;
mod history;
#[cfg(all(test, unix))]
#[path = "tests/render.rs"]
mod render_tests;
mod run_settings;
mod setup;
mod sidebar;

pub use analyze::Analyze;
pub use sidebar::Sidebar;
