//! Persistent exercise editing and manual reference preparation, independent of recording selection.

mod ambiguity;
mod asset_picker;
mod checklist;
mod clips;
mod demonstration;
mod editor;
mod preparation;
mod references;
mod state;
mod tasks;

pub use editor::ExerciseEditor;
pub use state::{ExerciseContext, use_exercise_context};
#[cfg(test)]
pub use state::{ExerciseEditorState, ExercisePageState};

#[cfg(test)]
mod tests;
