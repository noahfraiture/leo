//! Sequential, resumable analysis. Each frame window is scanned once for the whole checklist.
use super::{RunError, RunResult, RunStore, jobs, model::*, recheck, results, review};
use crate::{
    analysis::{build_evidence, evidence::verify_sources_while, plan_windows},
    exercise::{ExerciseRevision, ExerciseStore},
    model::{ExecutionPolicy, ModelSnapshot, ProviderConnection},
    recording::list_segments,
    session::Session,
};
use std::{fs, path::PathBuf};
use tokio_util::sync::CancellationToken;

/// A published exercise, model and evidence policy used to create one recording analysis.
pub struct CreateRun {
    pub session_directory: PathBuf,
    /// Session identity selected by the operator, rechecked when its directory is read.
    pub expected_session_id: uuid::Uuid,
    pub exercise_store: ExerciseStore,
    pub revision: ExerciseRevision,
    pub model: ModelSnapshot,
    pub execution: ExecutionPolicy,
    pub evidence_policy: EvidencePolicy,
}
/// Current credentials are provided for execution, never written into saved run inputs.
pub struct ExecuteRun {
    pub session_directory: PathBuf,
    pub run_id: uuid::Uuid,
    pub providers: Vec<ProviderConnection>,
}

/// Prepare an immutable run for the selected recording identity on a filesystem worker.
pub async fn create_run(request: CreateRun) -> RunResult<RunSnapshot> {
    tokio::task::spawn_blocking(move || {
        if !fs::symlink_metadata(&request.session_directory)
            .is_ok_and(|metadata| metadata.file_type().is_dir())
            || !fs::symlink_metadata(request.session_directory.join("recording-complete"))
                .is_ok_and(|metadata| metadata.file_type().is_file() && metadata.len() == 0)
        {
            return Err(RunError::Invalid("Select a completed recording".into()));
        }
        request.execution.validate_model(&request.model)?;
        let session = Session::load(&request.session_directory.join("events.jsonl"))
            .map_err(|error| RunError::Invalid(error.to_string()))?;
        if session.id != request.expected_session_id {
            return Err(RunError::Invalid(
                "The selected recording changed on disk. Refresh sessions and select it again."
                    .into(),
            ));
        }
        let cameras = session
            .cameras
            .iter()
            .map(|camera| camera.id)
            .collect::<Vec<_>>();
        let segments = list_segments(&request.session_directory.join("recordings"), &cameras)
            .map_err(|error| RunError::Invalid(error.to_string()))?;
        let evidence = build_evidence(&request.session_directory, &session, &segments)?;
        let references = super::examples::for_checkpoint(&request.revision, None).count();
        let windows = plan_windows(
            &evidence,
            request.model.profile.image_limit,
            references,
            request.evidence_policy.max_window_span_ms,
            request.evidence_policy.overlap_frame_sets,
        )?;
        if windows.is_empty() {
            return Err(RunError::Invalid(
                "This recording has no eligible candidate frames".into(),
            ));
        }
        let inputs = RunInputs {
            schema_version: 2,
            id: uuid::Uuid::new_v4(),
            created_utc_ms: review::now()?,
            prompt_version: RunInputs::PROMPT_VERSION.into(),
            exercise: request.revision,
            demonstration_sheet_hashes: Default::default(),
            model: request.model,
            execution: request.execution,
            evidence_policy: request.evidence_policy,
            initial_evidence: evidence.clone(),
            windows,
        };
        let jobs = inputs
            .windows
            .iter()
            .map(|window| jobs::record(&inputs, JobKind::Scan, None, window.frame_ids.clone()))
            .collect::<RunResult<Vec<_>>>()?;
        let checkpoint = RunCheckpoint {
            stage: RunStage::Preparing,
            jobs,
            evidence,
            assessments: Vec::new(),
            error: None,
        };
        let inputs = RunStore::new(request.session_directory).create(
            inputs,
            &checkpoint,
            &request.exercise_store,
        )?;
        Ok(RunSnapshot {
            inputs,
            checkpoint,
            responses: Vec::new(),
            corrections: Vec::new(),
            operator_review: OperatorReview::default(),
        })
    })
    .await?
}

/// Explicitly start or resume. No provider failure is retried within this invocation.
pub async fn execute_run(
    request: ExecuteRun,
    on_checkpoint: impl FnMut(RunSnapshot),
) -> RunResult<RunSnapshot> {
    execute_run_with_model(
        request.session_directory,
        request.run_id,
        async |model| {
            let mut matching = request
                .providers
                .iter()
                .filter(|p| p.id == model.provider.id);
            match (matching.next(), matching.next()) {
                (Some(provider), None) => Ok(provider.clone()),
                _ => Err(RunError::Invalid(
                    "Selected provider is missing or duplicated".into(),
                )),
            }
        },
        on_checkpoint,
    )
    .await
}

/// Resolve the frozen model only for requests without a saved response. Startup failures pause the run.
pub async fn execute_run_with_model(
    session_directory: PathBuf,
    id: uuid::Uuid,
    connect: impl AsyncFn(&ModelSnapshot) -> RunResult<ProviderConnection>,
    on_checkpoint: impl FnMut(RunSnapshot),
) -> RunResult<RunSnapshot> {
    execute_pausable_run(
        session_directory,
        id,
        connect,
        &CancellationToken::new(),
        on_checkpoint,
    )
    .await
}

/// Pause the current model request on demand and persist completed work before releasing the run.
pub async fn execute_pausable_run(
    session_directory: PathBuf,
    id: uuid::Uuid,
    connect: impl AsyncFn(&ModelSnapshot) -> RunResult<ProviderConnection>,
    pause: &CancellationToken,
    mut on_checkpoint: impl FnMut(RunSnapshot),
) -> RunResult<RunSnapshot> {
    let store = RunStore::new(session_directory);
    let startup = store.clone();
    let (_lock, mut snapshot) = tokio::task::spawn_blocking(move || {
        let lock = startup.write_lock(id)?;
        Ok::<_, RunError>((lock, startup.load(id)?))
    })
    .await??;
    if snapshot.checkpoint.stage == RunStage::Ready {
        on_checkpoint(snapshot.clone());
        return Ok(snapshot);
    }
    snapshot.inputs.check_execution_version()?;
    for job in &mut snapshot.checkpoint.jobs {
        if job.state != JobState::Complete {
            job.state = JobState::Pending;
        }
    }
    snapshot.checkpoint.error = None;
    if let Err(error) = stages(&store, &connect, pause, &mut snapshot, &mut on_checkpoint).await {
        snapshot.checkpoint.stage = RunStage::Paused;
        let requested = matches!(error, RunError::PauseRequested);
        if !requested {
            snapshot.checkpoint.error = Some(error.to_string());
        }
        publish(&store, &snapshot, &mut on_checkpoint).await?;
        if !requested {
            return Err(error);
        }
    }
    Ok(snapshot)
}

async fn stages(
    store: &RunStore,
    connect: &impl AsyncFn(&ModelSnapshot) -> RunResult<ProviderConnection>,
    pause: &CancellationToken,
    snapshot: &mut RunSnapshot,
    callback: &mut impl FnMut(RunSnapshot),
) -> RunResult<()> {
    let directory = store.session_directory.clone();
    let evidence = snapshot.checkpoint.evidence.clone();
    let checking = pause.clone();
    let verified = tokio::task::spawn_blocking(move || {
        verify_sources_while(&directory, &evidence, || {
            if checking.is_cancelled() {
                Err(std::io::ErrorKind::Interrupted.into())
            } else {
                Ok(())
            }
        })
    })
    .await?;
    if pause.is_cancelled() {
        return Err(RunError::PauseRequested);
    }
    verified?;
    run_pending(store, connect, pause, snapshot, JobKind::Scan, callback).await?;
    if !snapshot
        .checkpoint
        .jobs
        .iter()
        .any(|job| job.kind == JobKind::Consolidate)
    {
        let mut frames = jobs::observations(snapshot)
            .iter()
            .flat_map(|observation| observation.evidence_ids.clone())
            .collect::<Vec<_>>();
        frames.sort();
        frames.dedup();
        snapshot.checkpoint.jobs.push(jobs::record(
            &snapshot.inputs,
            JobKind::Consolidate,
            None,
            frames,
        )?);
        publish(store, snapshot, callback).await?;
    }
    run_pending(
        store,
        connect,
        pause,
        snapshot,
        JobKind::Consolidate,
        callback,
    )
    .await?;
    results::assess(snapshot);
    recheck::queue_automatic(snapshot);
    publish(store, snapshot, callback).await?;
    run_pending(store, connect, pause, snapshot, JobKind::Recheck, callback).await?;
    results::assess(snapshot);
    snapshot.checkpoint.stage = RunStage::Ready;
    publish(store, snapshot, callback).await
}

async fn run_pending(
    store: &RunStore,
    connect: &impl AsyncFn(&ModelSnapshot) -> RunResult<ProviderConnection>,
    pause: &CancellationToken,
    snapshot: &mut RunSnapshot,
    kind: JobKind,
    callback: &mut impl FnMut(RunSnapshot),
) -> RunResult<()> {
    let pending = snapshot
        .checkpoint
        .jobs
        .iter()
        .enumerate()
        .filter(|(_, job)| job.kind == kind && job.state == JobState::Pending)
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    for index in pending {
        if pause.is_cancelled() {
            return Err(RunError::PauseRequested);
        }
        snapshot.checkpoint.stage = match kind {
            JobKind::Scan => RunStage::Scanning,
            JobKind::Consolidate => RunStage::Consolidating,
            JobKind::Recheck => RunStage::Rechecking,
        };
        snapshot.checkpoint.jobs[index].state = JobState::Running;
        publish(store, snapshot, callback).await?;
        let job = snapshot.checkpoint.jobs[index].clone();
        let result = execute_job(store, connect, pause, snapshot, &job).await;
        match result {
            Ok(response) => {
                snapshot.responses.push(response);
                snapshot.checkpoint.jobs[index].state = JobState::Complete;
            }
            Err(RunError::PauseRequested) => {
                snapshot.checkpoint.jobs[index].state = JobState::Pending;
                return Err(RunError::PauseRequested);
            }
            Err(error) => {
                let message = error.to_string();
                snapshot.checkpoint.jobs[index].state = JobState::Failed {
                    message: message.clone(),
                };
                snapshot.checkpoint.jobs[index].failures.push(message);
                return Err(error);
            }
        }
        publish(store, snapshot, callback).await?;
    }
    Ok(())
}
async fn execute_job(
    store: &RunStore,
    connect: &impl AsyncFn(&ModelSnapshot) -> RunResult<ProviderConnection>,
    pause: &CancellationToken,
    snapshot: &RunSnapshot,
    job: &JobRecord,
) -> RunResult<SavedResponse> {
    let recovery = store.clone();
    let state = snapshot.clone();
    let request = job.clone();
    if let Some(response) =
        tokio::task::spawn_blocking(move || recovery.saved_response(&state, &request)).await??
    {
        return Ok(response);
    }
    let preparation_store = store.clone();
    let state = snapshot.clone();
    let request = job.clone();
    let preparation_pause = pause.clone();
    let prepared = tokio::task::spawn_blocking(move || {
        jobs::prepare(&preparation_store, &state, &request, &preparation_pause)
    })
    .await??;
    // Drop the HTTP request immediately on pause. Once a response is accepted, finish its
    // durable write under the execution lock so a resumed run can reuse it.
    let response = pause
        .run_until_cancelled(async {
            let provider = connect(&snapshot.inputs.model).await?;
            jobs::complete(snapshot, job, &provider, prepared).await
        })
        .await
        .ok_or(RunError::PauseRequested)??;
    let storage = store.clone();
    let state = snapshot.clone();
    let request = job.clone();
    tokio::task::spawn_blocking(move || {
        storage.save_response(&state, &request, &response)?;
        Ok(response)
    })
    .await?
}
async fn publish(
    store: &RunStore,
    snapshot: &RunSnapshot,
    callback: &mut impl FnMut(RunSnapshot),
) -> RunResult<()> {
    let storage = store.clone();
    let id = snapshot.inputs.id;
    let checkpoint = snapshot.checkpoint.clone();
    tokio::task::spawn_blocking(move || storage.save_checkpoint(id, &checkpoint)).await??;
    callback(snapshot.clone());
    Ok(())
}
