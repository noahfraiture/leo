use backend::analysis::{CreateRun, RunError, RunSnapshot, create_run, execute_pausable_run};
use dioxus::prelude::*;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    exercises::ExerciseContext,
    inference::{DesktopModels, InferenceGate, InferenceLease},
    operator::{OperatorState, SessionRunState},
};

use super::{AnalysisContext, state::ActiveRun};

/// Freeze the published exercise and saved preset before starting the run.
pub fn start(
    mut context: AnalysisContext,
    operator: Signal<OperatorState>,
    exercises: ExerciseContext,
    models: DesktopModels,
    gate: InferenceGate,
    session_id: Uuid,
    preset: backend::runtime::ModelPreset,
) {
    let prepared = (|| {
        let directory =
            selected_directory(context, operator, &router().current(), session_id, None)?;
        let page = context.state.read();
        let revision = exercises
            .state
            .read()
            .publication_for_analysis(page.exercise_id)
            .cloned()
            .ok_or("Select a published exercise before starting an analysis.")?;
        let configuration = models.configuration(preset);
        Ok::<_, String>(CreateRun {
            session_directory: directory,
            expected_session_id: session_id,
            exercise_store: exercises.store,
            revision,
            model: configuration.model,
            execution: configuration.execution,
            evidence_policy: configuration.evidence,
        })
    })();
    let request = match prepared {
        Ok(request) => request,
        Err(error) => {
            show_error(context, session_id, error);
            return;
        }
    };
    let lease = match gate.acquire("recording analysis") {
        Ok(lease) => lease,
        Err(error) => {
            show_error(context, session_id, error);
            return;
        }
    };
    let directory = request.session_directory.clone();
    let selected_before = {
        let mut page = context.state.write();
        let session = page.sessions.entry(session_id).or_default();
        session.directory = directory.clone();
        session.error = None;
        session.selected_run_id
    };
    let mut activity = RunActivity::begin(context, operator, session_id, None);
    dioxus::dioxus_core::spawn_forever(async move {
        let result = async {
            let created = create_run(request)
                .await
                .map_err(|error| error.to_string())?;
            let run_id = created.inputs.id;
            activity.set_run(run_id);
            {
                let mut page = context.state.write();
                page.apply_snapshot(created);
                let session = page
                    .sessions
                    .get_mut(&session_id)
                    .expect("active recording history exists");
                if session.selected_run_id == selected_before {
                    session.selected_run_id = Some(run_id);
                }
            }
            execute(context, directory, run_id, &models, &lease, &activity.pause).await
        }
        .await;
        if let Err(error) = result {
            show_error(context, session_id, error);
        }
        drop(activity);
    });
}

/// Resume with the original model identity and request policy.
pub fn resume(
    mut context: AnalysisContext,
    operator: Signal<OperatorState>,
    models: DesktopModels,
    gate: InferenceGate,
    session_id: Uuid,
    run_id: Uuid,
) {
    let directory = match selected_directory(
        context,
        operator,
        &router().current(),
        session_id,
        Some(run_id),
    ) {
        Ok(directory) => directory,
        Err(error) => {
            show_error(context, session_id, error);
            return;
        }
    };
    let lease = match gate.acquire("recording analysis") {
        Ok(lease) => lease,
        Err(error) => {
            show_error(context, session_id, error);
            return;
        }
    };
    if let Some(session) = context.state.write().sessions.get_mut(&session_id) {
        session.error = None;
    }
    let activity = RunActivity::begin(context, operator, session_id, Some(run_id));
    dioxus::dioxus_core::spawn_forever(async move {
        let result = execute(context, directory, run_id, &models, &lease, &activity.pause).await;
        if let Err(error) = result {
            show_error(context, session_id, error);
        }
        drop(activity);
    });
}

async fn execute(
    mut context: AnalysisContext,
    directory: std::path::PathBuf,
    run_id: Uuid,
    models: &DesktopModels,
    lease: &InferenceLease,
    pause: &CancellationToken,
) -> Result<(), String> {
    execute_pausable_run(
        directory,
        run_id,
        async |model| {
            models
                .connect(model, lease)
                .await
                .map_err(RunError::Invalid)
        },
        pause,
        move |snapshot: RunSnapshot| {
            if snapshot.inputs.id == run_id {
                context.state.write().apply_snapshot(snapshot);
            }
        },
    )
    .await
    .map(|_| ())
    .map_err(|error| error.to_string())
}

/// Reject queued actions before they can bind old cached results to another recording folder.
fn selected_directory(
    context: AnalysisContext,
    operator: Signal<OperatorState>,
    route: &crate::Route,
    expected: Uuid,
    run_id: Option<Uuid>,
) -> Result<std::path::PathBuf, String> {
    let operator = operator.read();
    if !matches!(operator.session, SessionRunState::Idle) {
        return Err("Analysis is unavailable while recording is active.".into());
    }
    if operator.running_analysis_id.is_some() {
        return Err("Another analysis is already running.".into());
    }
    if !matches!(route, crate::Route::Recording { session_id } if *session_id == expected) {
        return Err(
            "The selected recording changed. Start again from its current selection.".into(),
        );
    }
    let directory = operator
        .catalogue
        .sessions
        .iter()
        .find(|row| row.session.id == expected)
        .map(|row| row.directory.clone())
        .ok_or("Select a completed recording.")?;
    let page = context.state.read();
    let session = page.sessions.get(&expected);
    if session.is_some_and(|session| session.directory != directory) {
        return Err(
            "The recording folder changed. Wait for its saved history to load, then try again."
                .into(),
        );
    }
    if session.is_some_and(|session| session.is_loading()) {
        return Err("Wait for this recording's saved history to finish loading.".into());
    }
    if session.and_then(|session| session.selected_run_id) != run_id {
        return Err(
            "The analysis selection changed. Use the controls for the current recording and run."
                .into(),
        );
    }
    if let Some(id) = run_id {
        let entry = session
            .and_then(|session| session.runs.get(&id))
            .filter(|entry| entry.available)
            .ok_or("Refresh this recording's history and select an available run.")?;
        entry
            .snapshot
            .inputs
            .check_execution_version()
            .map_err(|e| e.to_string())?;
        if entry.saving_review {
            return Err("Wait for this run's review decision to finish saving.".into());
        }
    }
    Ok(directory)
}

fn show_error(mut context: AnalysisContext, session_id: Uuid, error: String) {
    context
        .state
        .write()
        .sessions
        .entry(session_id)
        .or_default()
        .error = Some(error);
}

/// Keeps recording admission and run progress ownership aligned, including failed preparation.
struct RunActivity {
    context: AnalysisContext,
    operator: Signal<OperatorState>,
    token: Uuid,
    pause: CancellationToken,
}
impl RunActivity {
    fn begin(
        mut context: AnalysisContext,
        mut operator: Signal<OperatorState>,
        session_id: Uuid,
        run_id: Option<Uuid>,
    ) -> Self {
        let token = Uuid::new_v4();
        let pause = CancellationToken::new();
        context.state.write().active = Some(ActiveRun {
            token,
            session_id,
            run_id,
            pause: pause.clone(),
        });
        operator.write().running_analysis_id = Some(token);
        Self {
            context,
            operator,
            token,
            pause,
        }
    }
    fn set_run(&mut self, run_id: Uuid) {
        if let Some(active) = self
            .context
            .state
            .write()
            .active
            .as_mut()
            .filter(|a| a.token == self.token)
        {
            active.run_id = Some(run_id);
        }
    }
}
impl Drop for RunActivity {
    fn drop(&mut self) {
        let context = self.context;
        let operator = self.operator;
        let token = self.token;
        if !release_activity(context, operator, token) {
            // Root tasks outlive route callbacks. Retry after any current UI borrow is released.
            dioxus::dioxus_core::spawn_forever(async move {
                while !release_activity(context, operator, token) {
                    tokio::task::yield_now().await;
                }
            });
        }
    }
}

fn release_activity(
    mut context: AnalysisContext,
    mut operator: Signal<OperatorState>,
    token: Uuid,
) -> bool {
    let page_released = if let Ok(mut page) = context.state.try_write() {
        if page
            .active
            .as_ref()
            .is_some_and(|active| active.token == token)
        {
            page.active = None;
        }
        true
    } else {
        false
    };
    let recording_released = if let Ok(mut operator) = operator.try_write() {
        if operator.running_analysis_id == Some(token) {
            operator.running_analysis_id = None;
        }
        true
    } else {
        false
    };
    page_released && recording_released
}

#[cfg(test)]
#[path = "tests/execution.rs"]
mod tests;
