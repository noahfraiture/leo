//! Whole-checklist scanning, one consolidation and at most one independent closer look per criterion.
mod engine;
mod error;
mod examples;
mod history;
mod inbox;
mod jobs;
mod legacy;
mod media;
mod model;
mod recheck;
mod results;
mod review;
mod schema;
mod store;
#[cfg(test)]
mod tests;

pub use engine::{
    CreateRun, ExecuteRun, create_run, execute_pausable_run, execute_run, execute_run_with_model,
};
pub use error::{RunError, RunResult};
pub use history::RunHistory;
pub use inbox::InboxRun;
pub use legacy::ArchivedRun;
pub use model::{
    CheckpointDecision, Consolidation, CriterionAssessment, EvidencePolicy, Finding,
    HumanCorrection, JobKind, JobOutput, JobRecord, JobState, Judgment, OperatorReview, ReviewMark,
    RunCheckpoint, RunInputs, RunSnapshot, RunStage, SavedResponse, ScanFinding, ScanObservation,
    StudentAssessment, StudentOutcome,
};
pub use store::RunStore;
