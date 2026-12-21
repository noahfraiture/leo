use std::{
    fs,
    path::{Path, PathBuf},
};

use uuid::Uuid;

use super::{
    Checklist, Error, ExerciseDraft, ExerciseRevision, ImageAsset, ReferencePreview, Result,
    UnavailableExercise,
    image::{self, MAX_IMAGE_BYTES},
    legacy::ExerciseFile,
    model::SCHEMA_VERSION,
    persistence,
};

/// Readable configurations and per-folder failures, preserving access to the healthy library.
#[derive(Debug, Default)]
pub struct ExerciseCatalog {
    pub drafts: Vec<ExerciseDraft>,
    pub unavailable: Vec<UnavailableExercise>,
}

/// Blocking local persistence for exercise drafts, immutable publications, and image originals.
/// Call from a worker when used by the desktop UI. The root is the `data/exercises` directory.
#[derive(Clone, Debug)]
pub struct ExerciseStore {
    pub root: PathBuf,
}

impl ExerciseRevision {
    fn as_draft(&self) -> ExerciseDraft {
        ExerciseDraft {
            schema_version: self.schema_version,
            id: self.exercise_id,
            name: self.name.clone(),
            edit_version: self.edit_version,
            checklist: self.checklist.clone(),
            references: self.references.clone(),
            demonstration: self.demonstration.clone(),
            preparation: self.preparation.clone(),
        }
    }
}

impl ExerciseStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Create an editable configuration without an accepted checklist or model calls.
    pub fn create_draft(&self, name: impl Into<String>) -> Result<ExerciseDraft> {
        persistence::ensure_directory(&self.root)?;
        let draft = ExerciseDraft {
            schema_version: SCHEMA_VERSION,
            id: Uuid::new_v4(),
            name: name.into(),
            edit_version: 0,
            checklist: Checklist {
                format_version: "operator-text-v1".into(),
                criteria: Vec::new(),
            },
            references: Vec::new(),
            demonstration: None,
            preparation: Default::default(),
        };
        let directory = self.root.join(draft.id.to_string());
        fs::create_dir(&directory)?;
        persistence::write_json(&directory.join("draft.json"), &draft, false)?;
        fs::File::open(&self.root)?.sync_all()?;
        Ok(draft)
    }

    /// Enumerate saved drafts and report individual damaged folders without hiding healthy ones.
    pub fn list(&self) -> Result<ExerciseCatalog> {
        if !self.root.try_exists()? {
            return Ok(ExerciseCatalog::default());
        }
        persistence::ensure_directory(&self.root)?;
        let mut catalog = ExerciseCatalog::default();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let Some(id) = entry
                .file_name()
                .to_str()
                .and_then(|name| Uuid::parse_str(name).ok())
            else {
                continue;
            };
            let directory = entry.path();
            let loaded = (|| {
                if !entry.file_type()?.is_dir() || entry.file_name() != id.to_string().as_str() {
                    return Err(Error::InvalidStorageEntry);
                }
                // An interrupted initial publication has no saved configuration to enumerate.
                if directory.join("draft.json").try_exists()? {
                    self.load_draft(id).map(Some)
                } else {
                    Ok(None)
                }
            })();
            match loaded {
                Ok(Some(draft)) => catalog.drafts.push(draft),
                Ok(None) => {}
                Err(source) => catalog.unavailable.push(UnavailableExercise {
                    exercise_id: id,
                    directory,
                    source,
                }),
            }
        }
        catalog
            .drafts
            .sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
        catalog
            .unavailable
            .sort_by(|left, right| left.directory.cmp(&right.directory));
        Ok(catalog)
    }

    pub fn load_draft(&self, exercise_id: Uuid) -> Result<ExerciseDraft> {
        let directory = self.directory(exercise_id)?;
        let bytes = persistence::read_json_bytes(&directory.join("draft.json"))?;
        let mut draft: ExerciseDraft = serde_json::from_slice(&bytes)?;
        if ExerciseFile::Draft.validate_source_questions(&bytes, &draft.preparation)? {
            // The editable copy can address only surviving checkpoints. The archive keeps every answer.
            draft.preparation.questions.retain(|question| {
                draft
                    .checklist
                    .criteria
                    .iter()
                    .any(|item| item.id == question.criterion_id)
            });
        }
        draft.validate()?;
        if draft.id != exercise_id {
            return Err(Error::Invalid("exercise identity mismatch".into()));
        }
        Ok(draft)
    }

    /// Save edits only if edit_version still matches disk. Return the new version to the editor.
    pub fn save_draft(&self, draft: &ExerciseDraft) -> Result<ExerciseDraft> {
        self.save_with_import(draft, None)
    }

    /// Promote the selected temporary demonstration as part of saving its owning draft.
    pub fn save_with_import(
        &self,
        draft: &ExerciseDraft,
        staged: Option<&super::StagedDemonstration>,
    ) -> Result<ExerciseDraft> {
        draft.validate()?;
        let directory = self.directory(draft.id)?;
        let _lock = persistence::lock(&directory)?;
        let current = self.load_draft(draft.id)?;
        if current.edit_version != draft.edit_version {
            return Err(Error::StaleDraft);
        }
        let mut saved = draft.clone();
        saved.edit_version = current
            .edit_version
            .checked_add(1)
            .ok_or(Error::RevisionOverflow)?;
        let assets = directory.join("assets");
        let mut installed = None;
        if let Some(import) = staged {
            if import.exercise_id != draft.id
                || draft.demonstration.as_ref().map(|d| &d.video) != Some(&import.video)
            {
                return Err(Error::Invalid(
                    "The imported video belongs to another draft".into(),
                ));
            }
            if super::demonstration::install(import, &assets)? {
                installed = Some(import.video.id);
            }
        }
        let path = directory.join("draft.json");
        let result = (|| {
            self.verify_references(draft)?;
            super::legacy::archive_before_edit(&path)?;
            persistence::write_json(&path, &saved, true)
        })();
        if result.is_err()
            && let Some(id) = installed
        {
            // A directory sync can fail after the draft rename. Never remove an asset it now owns.
            if self
                .load_draft(draft.id)
                .is_ok_and(|disk| disk.demonstration.is_none_or(|d| d.video.id != id))
            {
                let _ = fs::remove_file(assets.join(format!("{id}.json")));
                let _ = fs::remove_file(assets.join(format!("{id}.mp4")));
            }
        }
        result?;
        Ok(saved)
    }

    /// Publish exactly the saved operator draft. An unsaved or stale snapshot cannot be published.
    pub fn publish_revision(&self, draft: &ExerciseDraft) -> Result<ExerciseRevision> {
        draft.validate_for_publication()?;
        let directory = self.directory(draft.id)?;
        let _lock = persistence::lock(&directory)?;
        if self.load_draft(draft.id)? != *draft {
            return Err(Error::StaleDraft);
        }
        self.verify_references(draft)?;
        let revision = ExerciseRevision {
            schema_version: SCHEMA_VERSION,
            id: Uuid::new_v4(),
            exercise_id: draft.id,
            edit_version: draft.edit_version,
            name: draft.name.clone(),
            checklist: draft.checklist.clone(),
            references: draft.references.clone(),
            demonstration: draft.demonstration.clone(),
            preparation: draft.preparation.clone(),
        };
        persistence::write_json(
            &directory
                .join("revisions")
                .join(format!("{}.json", revision.id)),
            &revision,
            false,
        )?;
        Ok(revision)
    }

    /// Load the operator snapshot used by a run, independently of subsequent draft changes.
    pub fn load_revision(&self, exercise_id: Uuid, revision_id: Uuid) -> Result<ExerciseRevision> {
        let directory = self.directory(exercise_id)?.join("revisions");
        persistence::require_directory(&directory)?;
        let bytes = persistence::read_json_bytes(&directory.join(format!("{revision_id}.json")))?;
        let revision: ExerciseRevision = serde_json::from_slice(&bytes)?;
        if revision.schema_version != SCHEMA_VERSION
            || revision.exercise_id != exercise_id
            || revision.id != revision_id
        {
            return Err(Error::Invalid(
                "exercise revision identity or schema mismatch".into(),
            ));
        }
        let mut publication = revision.as_draft();
        if ExerciseFile::Publication.validate_source_questions(&bytes, &publication.preparation)? {
            // The remaining publication rules apply to the final checklist. Keep the returned revision intact.
            publication.preparation.questions.clear();
        }
        publication.validate_for_publication()?;
        Ok(revision)
    }

    /// Enumerate immutable publications by edit version, leaving the current draft untouched.
    pub fn revisions(&self, exercise_id: Uuid) -> Result<Vec<ExerciseRevision>> {
        let mut revisions = Vec::new();
        for id in self.revision_ids(exercise_id)? {
            revisions.push(self.load_revision(exercise_id, id)?);
        }
        revisions.sort_by_key(|revision| (revision.edit_version, revision.id));
        Ok(revisions)
    }

    /// With damaged history, an older publication may be obsolete. Only an exact match
    /// for the saved draft proves the current checklist has been published.
    pub fn recover_publication(&self, draft: &ExerciseDraft) -> Result<Option<ExerciseRevision>> {
        let mut ids = self.revision_ids(draft.id)?;
        ids.sort_unstable();
        for id in ids.into_iter().rev() {
            if let Ok(revision) = self.load_revision(draft.id, id)
                && revision.edit_version == draft.edit_version
                && revision.as_draft() == *draft
            {
                return Ok(Some(revision));
            }
        }
        Ok(None)
    }

    fn revision_ids(&self, exercise_id: Uuid) -> Result<Vec<Uuid>> {
        let directory = self.directory(exercise_id)?.join("revisions");
        if !directory.try_exists()? {
            return Ok(Vec::new());
        }
        if !fs::symlink_metadata(&directory)?.file_type().is_dir() {
            return Err(Error::InvalidStorageEntry);
        }
        let mut ids = Vec::new();
        for entry in fs::read_dir(directory)? {
            let path = entry?.path();
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|name| name.to_str())
                .and_then(|name| Uuid::parse_str(name).ok())
            else {
                continue;
            };
            ids.push(id);
        }
        Ok(ids)
    }

    /// Copy and validate an object image. Its caption can be supplied while editing the draft.
    /// Asset files are complete before this returns; failed imports cannot create a draft reference.
    pub fn import_reference(&self, exercise_id: Uuid, source: &Path) -> Result<ImageAsset> {
        self.load_draft(exercise_id)?;
        let bytes = persistence::read_bytes(source, MAX_IMAGE_BYTES)?;
        let asset = image::inspect(&bytes)?;
        let directory = self.directory(exercise_id)?.join("assets");
        persistence::ensure_directory(&directory)?;
        persistence::write_bytes(
            &directory.join(format!("{}.{}", asset.id, asset.media_type.extension())),
            &bytes,
            false,
        )?;
        persistence::write_json(&directory.join(format!("{}.json", asset.id)), &asset, false)?;
        Ok(asset)
    }

    /// Stage a seekable MP4 for editing. The first save installs it in permanent exercise storage.
    pub fn import_demonstration(
        &self,
        exercise_id: Uuid,
        source: &Path,
    ) -> Result<super::StagedDemonstration> {
        self.load_draft(exercise_id)?;
        super::demonstration::import(exercise_id, source)
    }

    /// Locate the verified demonstration used by the editor or a saved exercise revision.
    pub fn demonstration_path(
        &self,
        exercise_id: Uuid,
        video: &super::DemonstrationVideo,
    ) -> Result<crate::MediaFile> {
        let assets = self.directory(exercise_id)?.join("assets");
        persistence::require_directory(&assets)?;
        let stored: super::DemonstrationVideo =
            persistence::read_json(&assets.join(format!("{}.json", video.id)))?;
        if stored != *video {
            return Err(Error::ChangedAsset(video.id));
        }
        video.verified_path(&assets)
    }

    /// Return verified original bytes for a run snapshot. Missing or altered originals are errors.
    pub fn read_reference(&self, exercise_id: Uuid, asset: &ImageAsset) -> Result<Vec<u8>> {
        let directory = self.directory(exercise_id)?.join("assets");
        persistence::require_directory(&directory)?;
        let stored: ImageAsset =
            persistence::read_json(&directory.join(format!("{}.json", asset.id)))?;
        if stored != *asset {
            return Err(Error::ChangedAsset(asset.id));
        }
        let bytes = persistence::read_bytes(
            &directory.join(format!("{}.{}", asset.id, asset.media_type.extension())),
            MAX_IMAGE_BYTES,
        )?;
        if bytes.len() as u64 != asset.byte_length || image::hash(&bytes) != asset.sha256 {
            return Err(Error::ChangedAsset(asset.id));
        }
        Ok(bytes)
    }

    /// Create a correctly oriented, bounded derivative while preserving the imported original.
    pub fn preview_reference(
        &self,
        exercise_id: Uuid,
        asset: &ImageAsset,
        maximum_long_edge: u32,
    ) -> Result<ReferencePreview> {
        image::preview_reference_bytes(&self.read_reference(exercise_id, asset)?, maximum_long_edge)
    }

    fn verify_references(&self, draft: &ExerciseDraft) -> Result<()> {
        if let Some(demo) = &draft.demonstration {
            self.demonstration_path(draft.id, &demo.video)?;
        }
        for reference in &draft.references {
            self.read_reference(draft.id, &reference.image)?;
        }
        Ok(())
    }

    fn directory(&self, exercise_id: Uuid) -> Result<PathBuf> {
        if self.root.try_exists()? {
            persistence::require_directory(&self.root)?;
        }
        let directory = self.root.join(exercise_id.to_string());
        match fs::symlink_metadata(&directory) {
            Ok(metadata) if metadata.file_type().is_dir() => Ok(directory),
            Ok(_) => Err(Error::InvalidStorageEntry),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Err(Error::NotFound(exercise_id))
            }
            Err(error) => Err(error.into()),
        }
    }
}
