//! Discover run folders once for the recording list and full analysis history.
use super::{ArchivedRun, RunResult, RunSnapshot, RunStore, legacy, store::require_directory};
use std::{fs, path::PathBuf};
use uuid::Uuid;

/// History tolerates one damaged or older run without hiding other recordings' results.
#[derive(Debug, Clone, Default)]
pub struct RunHistory {
    pub runs: Vec<RunSnapshot>,
    pub archived: Vec<ArchivedRun>,
}

/// Keep the actual path of an invalid entry so an alias cannot reopen a different folder.
pub enum RunFolder {
    Canonical { id: Uuid, path: PathBuf },
    Invalid { id: Uuid, path: PathBuf },
}

pub fn discover(store: &RunStore) -> RunResult<Vec<RunFolder>> {
    let root = store.session_directory.join("analyses");
    if !root.try_exists()? {
        return Ok(Vec::new());
    }
    require_directory(&root)?;
    let mut folders = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|name| Uuid::parse_str(name).ok()) else {
            continue;
        };
        let path = entry.path();
        folders.push(
            if name == id.to_string().as_str() && entry.file_type()?.is_dir() {
                RunFolder::Canonical { id, path }
            } else {
                RunFolder::Invalid { id, path }
            },
        );
    }
    Ok(folders)
}

impl RunStore {
    /// List this recording's current runs and retain foreign, damaged or retired runs as unavailable.
    pub fn history(&self, session_id: Uuid) -> RunResult<RunHistory> {
        let mut history = RunHistory::default();
        for folder in discover(self)? {
            let id = match folder {
                RunFolder::Canonical { id, .. } => id,
                RunFolder::Invalid { id, path } => {
                    history.archived.push(ArchivedRun {
                        id,
                        directory: path,
                        name: "Unavailable run".into(),
                        message: "Saved run folder name or type is invalid. Original files are preserved.".into(),
                        ..Default::default()
                    });
                    continue;
                }
            };
            match self.load(id) {
                Ok(run) if run.inputs.initial_evidence.session_id == session_id => {
                    history.runs.push(run)
                }
                Ok(_) => history.archived.push(legacy::read(
                    self,
                    id,
                    "Saved run belongs to another recording. Original files are preserved.".into(),
                )),
                Err(error) => history
                    .archived
                    .push(legacy::read(self, id, error.to_string())),
            }
        }
        history
            .runs
            .sort_by_key(|run| std::cmp::Reverse((run.inputs.created_utc_ms, run.inputs.id)));
        Ok(history)
    }
}
