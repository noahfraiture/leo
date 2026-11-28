//! Instructor material occupies its own image slots and can never be cited as student evidence.
use crate::{
    exercise::{
        Demonstration, DemonstrationClip, ExerciseRevision, ReferenceAsset, preview_reference_bytes,
    },
    model::{ImageFormat, ImageRole, StructuredImage},
    profiles::ImageSizePolicy,
};
use image::{ImageFormat as Encoding, RgbImage};
use std::{collections::BTreeMap, io::Cursor, path::Path, time::Duration};
use uuid::Uuid;

use super::{RunError, RunResult, RunSnapshot, RunStore, store};

pub enum Example<'a> {
    Object(&'a ReferenceAsset),
    Sequence(&'a DemonstrationClip),
}

/// A whole-checklist scan sees all examples; a focused request sees global objects and its own clips.
pub fn for_checkpoint(
    exercise: &ExerciseRevision,
    criterion_id: Option<Uuid>,
) -> impl Iterator<Item = Example<'_>> {
    exercise.references.iter().map(Example::Object).chain(
        exercise
            .demonstration
            .iter()
            .flat_map(|demo| &demo.clips)
            .filter(move |clip| criterion_id.is_none_or(|id| id == clip.criterion_id))
            .map(Example::Sequence),
    )
}

impl Example<'_> {
    pub fn id(&self) -> String {
        match self {
            Self::Object(reference) => format!("R-{}", reference.image.id),
            Self::Sequence(clip) => {
                format!("D-{}-{}-{}", clip.criterion_id, clip.start_ms, clip.end_ms)
            }
        }
    }

    /// Build a model image from the reference bytes verified against this run's inputs.
    pub fn prepare(&self, run: &RunStore, snapshot: &RunSnapshot) -> RunResult<StructuredImage> {
        let id = self.id();
        let (description, bytes, format) = match self {
            Self::Object(reference) => {
                let image = &reference.image;
                let original = run.read_reference(snapshot.inputs.id, image)?;
                let edge = match snapshot.inputs.evidence_policy.image_size {
                    ImageSizePolicy::Original => image.width.max(image.height),
                    ImageSizePolicy::MaximumLongEdge(edge) => edge,
                };
                let preview = preview_reference_bytes(&original, edge)?;
                (reference.caption.clone(), preview.png, ImageFormat::Png)
            }
            Self::Sequence(clip) => {
                let directory = run.directory(snapshot.inputs.id)?.join("references");
                let digest = snapshot.inputs.demonstration_sheet_hash(&id)?;
                let bytes = store::read_image(&directory.join(format!("{id}.jpg")), digest)?;
                let description = format!(
                    "Instructor example for checkpoint {} ({} to {} ms). Panels in reading order show samples at {:?} ms on the demonstration timeline.",
                    clip.criterion_id,
                    clip.start_ms,
                    clip.end_ms,
                    sample_times(clip),
                );
                (description, bytes, ImageFormat::Jpeg)
            }
        };
        Ok(StructuredImage {
            id,
            role: ImageRole::Reference,
            description,
            bytes,
            format,
            detail: snapshot.inputs.evidence_policy.image_detail,
        })
    }
}

/// Freeze one chronological sheet per selected clip and return its encoded SHA-256 for the run inputs.
pub fn freeze_clips(
    directory: &Path,
    demo: &Demonstration,
    size: ImageSizePolicy,
) -> RunResult<BTreeMap<String, String>> {
    let video = directory.join(format!("{}.mp4", demo.video.id));
    let mut hashes = BTreeMap::new();
    for clip in &demo.clips {
        let id = Example::Sequence(clip).id();
        let sheet = contact_sheet(&video, clip, size)?;
        store::write_bytes(&directory.join(format!("{id}.jpg")), &sheet, false)?;
        hashes.insert(id, store::hash(&sheet));
    }
    Ok(hashes)
}

fn sample_times(clip: &DemonstrationClip) -> Vec<u64> {
    // Use the final millisecond inside the half-open interval; extremely short clips need fewer panels.
    let span = clip.end_ms - 1 - clip.start_ms;
    let mut times = (0..4)
        .map(|i| clip.start_ms + (u128::from(span) * i / 3) as u64)
        .collect::<Vec<_>>();
    times.dedup();
    times
}

fn contact_sheet(
    path: &Path,
    clip: &DemonstrationClip,
    size: ImageSizePolicy,
) -> RunResult<Vec<u8>> {
    let times = sample_times(clip);
    let columns = times.len().min(2) as u32;
    let rows = times.len().div_ceil(2) as u32;
    // The native-detail policy still bounds this multi-image derivative to 32 megapixels.
    let edge = match size {
        ImageSizePolicy::Original => 5600,
        ImageSizePolicy::MaximumLongEdge(edge) => edge.min(5600),
    };
    let cell_edge = edge / columns.max(rows);
    if cell_edge == 0 {
        return Err(RunError::Invalid(
            "The model's image size is too small for demonstration panels".into(),
        ));
    }
    let mut sheet = None;
    for (i, time) in times.into_iter().enumerate() {
        let bytes = crate::analysis::video::extract_jpeg(
            path,
            Duration::from_millis(time),
            ImageSizePolicy::MaximumLongEdge(cell_edge),
        )
        .map_err(|err| {
            RunError::Invalid(format!(
                "Could not sample the instructor demonstration: {err}"
            ))
        })?;
        let panel = image::load_from_memory_with_format(&bytes, Encoding::Jpeg)
            .map_err(|err| {
                RunError::Invalid(format!("Could not decode the demonstration frame: {err}"))
            })?
            .into_rgb8();
        let sheet = sheet
            .get_or_insert_with(|| RgbImage::new(columns * panel.width(), rows * panel.height()));
        image::imageops::replace(
            sheet,
            &panel,
            i64::from(i as u32 % columns * panel.width()),
            i64::from(i as u32 / columns * panel.height()),
        );
    }
    let sheet = sheet.ok_or_else(|| RunError::Invalid("Empty instructor clip".into()))?;
    let mut output = Cursor::new(Vec::new());
    sheet.write_to(&mut output, Encoding::Jpeg).map_err(|err| {
        RunError::Invalid(format!("Could not encode the demonstration panels: {err}"))
    })?;
    Ok(output.into_inner())
}
