//! Atomic local run persistence. Saved responses are the source of truth after interruption.
use super::{RunError, RunResult, legacy::ArchivedRun, model::*};
use crate::{
    FileLock,
    exercise::{DemonstrationVideo, ExerciseStore, ImageAsset, MAX_IMAGE_BYTES},
};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

const MAX_JSON_BYTES: u64 = 64 * 1024 * 1024;

/// History tolerates one damaged or older run without hiding other recordings' results.
#[derive(Debug, Clone, Default)]
pub struct RunHistory {
    pub runs: Vec<RunSnapshot>,
    pub archived: Vec<ArchivedRun>,
}

/// Blocking store under a single session's analyses directory. UI callers use a worker.
#[derive(Debug, Clone)]
pub struct RunStore {
    pub session_directory: PathBuf,
}
impl RunStore {
    pub fn new(session_directory: impl Into<PathBuf>) -> Self {
        Self {
            session_directory: session_directory.into(),
        }
    }

    /// Publish the run atomically and return the inputs with their generated sheet digests.
    pub fn create(
        &self,
        mut inputs: RunInputs,
        checkpoint: &RunCheckpoint,
        exercises: &ExerciseStore,
    ) -> RunResult<RunInputs> {
        if exercises.load_revision(inputs.exercise.exercise_id, inputs.exercise.id)?
            != inputs.exercise
        {
            return Err(RunError::Invalid(
                "Exercise is not a saved operator revision".into(),
            ));
        }
        let root = self.session_directory.join("analyses");
        ensure_directory(&root)?;
        let temporary = tempfile::Builder::new()
            .prefix(".preparing-")
            .tempdir_in(&root)?;
        for reference in &inputs.exercise.references {
            let bytes = exercises.read_reference(inputs.exercise.exercise_id, &reference.image)?;
            write_bytes(
                &temporary.path().join("references").join(format!(
                    "{}.{}",
                    reference.image.id,
                    reference.image.media_type.extension()
                )),
                &bytes,
                false,
            )?;
        }
        inputs.demonstration_sheet_hashes = if let Some(demo) = &inputs.exercise.demonstration {
            let directory = temporary.path().join("references");
            ensure_directory(&directory)?;
            let source = exercises.demonstration_path(inputs.exercise.exercise_id, &demo.video)?;
            let copy = directory.join(format!("{}.mp4", demo.video.id));
            fs::copy(source, &copy)?;
            File::open(&copy)?.sync_all()?;
            demo.video.verified_path(&directory)?;
            let hashes =
                super::examples::freeze_clips(&directory, demo, inputs.evidence_policy.image_size)?;
            File::open(&directory)?.sync_all()?;
            hashes
        } else {
            Default::default()
        };
        write_json(&temporary.path().join("inputs.json"), &inputs, false)?;
        write_json(&temporary.path().join("checkpoint.json"), checkpoint, false)?;
        ensure_directory(&temporary.path().join("responses"))?;
        ensure_directory(&temporary.path().join("cache"))?;
        fs::rename(temporary.path(), root.join(inputs.id.to_string()))?;
        File::open(root)?.sync_all()?;
        Ok(inputs)
    }

    /// List this recording's current runs and retain foreign, damaged or retired runs as unavailable.
    pub fn history(&self, session_id: Uuid) -> RunResult<RunHistory> {
        let root = self.session_directory.join("analyses");
        let mut history = RunHistory::default();
        if !root.try_exists()? {
            return Ok(history);
        }
        require_directory(&root)?;
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let Some(id) = entry
                .file_name()
                .to_str()
                .and_then(|name| Uuid::parse_str(name).ok())
            else {
                continue;
            };
            if entry.file_name() != id.to_string().as_str() || !entry.file_type()?.is_dir() {
                history.archived.push(ArchivedRun {
                    id,
                    directory: entry.path(),
                    name: "Unavailable run".into(),
                    message:
                        "Saved run folder name or type is invalid. Original files are preserved."
                            .into(),
                    ..Default::default()
                });
                continue;
            }
            match self.load(id) {
                Ok(run) if run.inputs.initial_evidence.session_id == session_id => {
                    history.runs.push(run)
                }
                Ok(_) => history.archived.push(super::legacy::read(
                    self,
                    id,
                    "Saved run belongs to another recording. Original files are preserved.".into(),
                )),
                Err(error) => {
                    history
                        .archived
                        .push(super::legacy::read(self, id, error.to_string()))
                }
            }
        }
        history
            .runs
            .sort_by_key(|run| std::cmp::Reverse((run.inputs.created_utc_ms, run.inputs.id)));
        Ok(history)
    }

    /// Recover complete requests from response files even when the last checkpoint was interrupted.
    /// Recording identity is rechecked even when retained sources and image caches still match.
    pub fn load(&self, id: Uuid) -> RunResult<RunSnapshot> {
        let directory = self.directory(id)?;
        let input_bytes = read_json_bytes(&directory.join("inputs.json"))?;
        let inputs: RunInputs = serde_json::from_slice(&input_bytes)?;
        let v1_bytes =
            (inputs.prompt_version == super::legacy::V1References::PROMPT).then_some(input_bytes);
        if let Some(demo) = &inputs.exercise.demonstration {
            demo.validate(&inputs.exercise.checklist)?;
        }
        let checkpoint: RunCheckpoint = read_json(&directory.join("checkpoint.json"))?;
        if inputs.schema_version != 2
            || inputs.id != id
            || checkpoint.evidence.session_id != inputs.initial_evidence.session_id
        {
            return Err(RunError::Invalid("Run identity or schema mismatch".into()));
        }
        let session = crate::session::Session::load(&self.session_directory.join("events.jsonl"))
            .map_err(|error| RunError::Invalid(error.to_string()))?;
        if session.id != inputs.initial_evidence.session_id {
            return Err(RunError::Invalid(
                "Saved run belongs to another recording. Original files are preserved.".into(),
            ));
        }
        let corrections = self.read_optional(id, "review.json")?;
        let operator_review = self.read_optional(id, "operator-review.json")?;
        let mut snapshot = RunSnapshot {
            inputs,
            checkpoint,
            responses: Vec::new(),
            corrections,
            operator_review,
        };
        let mut ids = std::collections::HashSet::new();
        let mut rechecks = std::collections::HashSet::new();
        for job in &mut snapshot.checkpoint.jobs {
            if !ids.insert(&job.id)
                || (job.kind == JobKind::Recheck && !rechecks.insert(job.criterion_id))
            {
                return Err(RunError::Invalid("Repeated analysis request".into()));
            }
            let path = self.response_path(id, &job.id)?;
            if path.try_exists()? {
                snapshot.responses.push(read_json(&path)?);
                job.state = JobState::Complete;
            } else if job.state == JobState::Complete {
                return Err(RunError::Invalid(
                    "Completed request is missing its response".into(),
                ));
            }
        }
        // Every saved response uses the policy from the same read of the immutable inputs.
        let v1 = v1_bytes
            .filter(|_| !snapshot.responses.is_empty())
            .as_deref()
            .map(serde_json::from_slice)
            .transpose()?;
        for response in &snapshot.responses {
            let job = snapshot
                .checkpoint
                .jobs
                .iter()
                .find(|job| job.id == response.job_id)
                .ok_or_else(|| RunError::Invalid("Unrecognized saved response".into()))?;
            super::results::validate_stored_response(&snapshot, job, response, v1.as_ref())?;
        }
        super::results::assess(&mut snapshot);
        Ok(snapshot)
    }

    pub fn save_checkpoint(&self, id: Uuid, checkpoint: &RunCheckpoint) -> RunResult<()> {
        write_json(
            &self.directory(id)?.join("checkpoint.json"),
            checkpoint,
            true,
        )
    }
    /// Recover a response whose publication preceded a crashed checkpoint update.
    pub fn saved_response(
        &self,
        snapshot: &RunSnapshot,
        job: &JobRecord,
    ) -> RunResult<Option<SavedResponse>> {
        let path = self.response_path(snapshot.inputs.id, &job.id)?;
        if !path.try_exists()? {
            return Ok(None);
        }
        let response = read_json(&path)?;
        self.validate_response(snapshot, job, &response)?;
        Ok(Some(response))
    }
    pub fn save_response(
        &self,
        snapshot: &RunSnapshot,
        job: &JobRecord,
        response: &SavedResponse,
    ) -> RunResult<()> {
        self.validate_response(snapshot, job, response)?;
        write_json(
            &self.response_path(snapshot.inputs.id, &job.id)?,
            response,
            false,
        )
    }
    fn validate_response(
        &self,
        snapshot: &RunSnapshot,
        job: &JobRecord,
        response: &SavedResponse,
    ) -> RunResult<()> {
        let v1 = (snapshot.inputs.prompt_version == super::legacy::V1References::PROMPT)
            .then(|| read_json(&self.directory(snapshot.inputs.id)?.join("inputs.json")))
            .transpose()?;
        super::results::validate_stored_response(snapshot, job, response, v1.as_ref())
    }
    /// Reserve this run's model execution until the returned guard is dropped.
    pub fn execution_lock(&self, id: Uuid) -> RunResult<FileLock> {
        lock_file(&self.directory(id)?.join(".execution-lock"))
    }
    /// Serialize operator review writes until the returned guard is dropped.
    pub fn review_lock(&self, id: Uuid) -> RunResult<FileLock> {
        lock_file(&self.directory(id)?.join(".review-lock"))
    }
    pub fn directory(&self, id: Uuid) -> RunResult<PathBuf> {
        require_directory(&self.session_directory)?;
        let root = self.session_directory.join("analyses");
        require_directory(&root)?;
        let directory = root.join(id.to_string());
        require_directory(&directory)?;
        Ok(directory)
    }
    /// Only a direct cache beneath this verified run may hold playback derivatives.
    pub fn playback_cache(&self, run_id: Uuid) -> RunResult<PathBuf> {
        let cache = self.directory(run_id)?.canonicalize()?.join("cache");
        require_directory(&cache)?;
        Ok(cache.join("playback"))
    }
    /// Verify the copy of the full demonstration frozen for this recording's analysis.
    pub fn demonstration_path(
        &self,
        run_id: Uuid,
        video: &DemonstrationVideo,
    ) -> RunResult<crate::MediaFile> {
        Ok(video.verified_path(&self.directory(run_id)?.join("references"))?)
    }
    /// Read one bounded, verified original copied into this run; links are not frozen originals.
    pub fn read_reference(&self, run_id: Uuid, asset: &ImageAsset) -> RunResult<Vec<u8>> {
        let path = self.directory(run_id)?.join("references").join(format!(
            "{}.{}",
            asset.id,
            asset.media_type.extension()
        ));
        let bytes = read_image(&path, &asset.sha256)?;
        if bytes.len() as u64 != asset.byte_length {
            return Err(RunError::Invalid("Reference image length changed".into()));
        }
        Ok(bytes)
    }
    fn response_path(&self, id: Uuid, job_id: &str) -> RunResult<PathBuf> {
        if job_id.len() != 64 || !job_id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(RunError::Invalid("Invalid request identity".into()));
        }
        Ok(self
            .directory(id)?
            .join("responses")
            .join(format!("{job_id}.json")))
    }
    fn read_optional<T: DeserializeOwned + Default>(&self, id: Uuid, name: &str) -> RunResult<T> {
        let path = self.directory(id)?.join(name);
        if path.try_exists()? {
            read_json(&path)
        } else {
            Ok(T::default())
        }
    }
}
/// Bound allocation and verify frozen instructor pixels before handing them to the model or review.
pub fn read_image(path: &Path, digest: &str) -> RunResult<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_IMAGE_BYTES {
        return Err(RunError::Invalid(
            "Invalid reference image file or size".into(),
        ));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES || hash(&bytes) != digest {
        return Err(RunError::Invalid("Reference image changed".into()));
    }
    Ok(bytes)
}

fn read_json_bytes(path: &Path) -> RunResult<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_JSON_BYTES {
        return Err(RunError::Invalid("Invalid analysis file".into()));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_JSON_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_JSON_BYTES {
        return Err(RunError::Invalid("Invalid analysis file".into()));
    }
    Ok(bytes)
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> RunResult<T> {
    Ok(serde_json::from_slice(&read_json_bytes(path)?)?)
}

pub fn write_json(path: &Path, value: &impl Serialize, replace: bool) -> RunResult<()> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    // Keep every published checkpoint and history within the reader's existing limit.
    if bytes.len() as u64 > MAX_JSON_BYTES {
        return Err(RunError::Invalid(
            "Analysis JSON exceeds the 64 MiB storage limit".into(),
        ));
    }
    write_bytes(path, &bytes, replace)
}

pub fn write_bytes(path: &Path, bytes: &[u8], replace: bool) -> RunResult<()> {
    let parent = path
        .parent()
        .ok_or_else(|| RunError::Invalid("Invalid analysis path".into()))?;
    ensure_directory(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(bytes)?;
    temporary.flush()?;
    temporary.as_file().sync_all()?;
    if replace {
        temporary.persist(path).map_err(|error| error.error)?;
    } else {
        temporary
            .persist_noclobber(path)
            .map_err(|error| error.error)?;
    }
    File::open(parent)?.sync_all()?;
    Ok(())
}

pub fn ensure_directory(path: &Path) -> RunResult<()> {
    fs::create_dir_all(path)?;
    require_directory(path)
}

fn require_directory(path: &Path) -> RunResult<()> {
    if !fs::symlink_metadata(path)?.file_type().is_dir() {
        return Err(RunError::Invalid(
            "Expected a direct analysis directory".into(),
        ));
    }
    Ok(())
}

fn lock_file(path: &Path) -> RunResult<FileLock> {
    if fs::symlink_metadata(path).is_ok_and(|metadata| !metadata.file_type().is_file()) {
        return Err(RunError::Invalid("Invalid analysis lock".into()));
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    FileLock::try_acquire(file).map_err(|error| match error {
        TryLockError::WouldBlock => RunError::Busy,
        TryLockError::Error(error) => RunError::Io(error),
    })
}

pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
