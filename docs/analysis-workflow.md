# Exercise preparation and recording evaluation

## Prepare an exercise

An instructor edits one draft on one screen. Publishing creates an immutable revision that can be used in multiple recording analyses.

| In the editor | Used by the instructor and model |
| --- | --- |
| Name the exercise and describe the scene. Choose whether the listed order matters. | The same context and ordering rule apply to every checkpoint. |
| Add, edit or reorder checkpoints. Give each a short title and an observable requirement. | The title identifies it in the results list. The requirement defines what to evaluate. |
| Import object images and caption them, for example “the yellow parts box”. | The images and captions are available throughout the exercise. |
| Open a checkpoint's **Sequence clips** section. Choose a demonstration video, or select a clip from the current demonstration. Mark **Set start here** and **Set end here**, then **Attach clip**. | Each checkpoint lists its own playable examples. Several checkpoints can use the same video. |
| Optionally select **Check for ambiguity**. Read the quoted wording and answer or dismiss the question in place. | The instructor controls the wording. Only current, answered questions are supplied as clarifications during analysis. |
| Save the draft or publish. | An analysis uses the exact published revision selected at launch. |

Saving **Standard** or **Fast preview** in Settings applies to the next checklist check and new analysis. Both presets use the same evidence and review flow.

## Evaluate a recording

1. Open **Recordings**, then click a recording. Choose a published exercise for a new analysis, or open a previous run for that recording.
2. During analysis, the activity log shows progress and any failure. **Pause analysis** stops the current model request and keeps completed replies. If you pause during the initial recording preparation, Leo finishes saving the new run, then pauses before sending footage to the model. **Resume analysis** continues the same run from the first unfinished request.
3. Review the checkpoint list. Each row shows its requirement, judgment and review status. **Needs attention only** filters to unmet and uncertain decisions.
4. Select a checkpoint and play a cited clip. Each cited frame contributes two seconds of footage on either side. Overlapping or touching intervals play as one clip across all cameras. Playback pauses at the clip end. **Continue watching** plays beyond it, and the timeline lets you seek anywhere in the recording. A camera gap is shown at its actual position. Retry can restore an unavailable angle while the others stay on screen. Instructor examples open separately.
5. Save a judgment of **Met**, **Not met** or **Cannot verify**. A comment and pinned recording time are optional. Saving also marks the checkpoint reviewed and advances to the next outstanding item.
6. Once all checkpoints are reviewed, the instructor can save an overall outcome and note on the same screen. Later changes to a checkpoint make the old overall decision historical.

## Automatic analysis

Each chronological window contains student frames from the recorded sampling periods and the full checklist. A single model scans each window. A text consolidation then combines the observations into one finding per checkpoint. The backend validates the checkpoint identities and accepts only cited student frames observed for that checkpoint.

For an initial **Cannot verify**, Leo can make one independent request when the original citations identify a bounded interval, additional frames exist, and the uncertainty is visual. It includes all the original citations, fresh frames from the same episode and the instructor's policy and examples. It withholds the first verdict and explanation. Planning allows two seconds of surrounding footage on each side and up to one minute in total. An unspecified exercise rule, distant citations or insufficient image capacity leave the finding for the instructor.

Both machine readings and their evidence are saved. The review screen presents the combined judgment, reason and citations. A conflict stays uncertain. When an older run contains conflicting readings of a decisive finding, its observations and camera citations can be expanded separately. Missing images do not establish that a student omitted a step.

## Instructor media in a run

Object photos and their captions apply to the whole exercise. Leo imports a demonstration once as a seekable H.264 MP4. Checkpoint clips use start-inclusive, end-exclusive ranges on that video. Publishing fixes the ranges and media identities. Starting a run copies the verified video and object photos into the recording, so re-opening the run does not depend on the current exercise library.

For model requests, each clip contributes one image with four frames in chronological reading order (fewer for sub-four-millisecond ranges). The saved input labels identify the checkpoint and sample times. The instructor can play the full-motion clip. A scan includes all examples. A focused recheck includes the global objects and clips for the selected checkpoint. Planning reserves one image slot per photo or clip sheet ahead of student frames. If the model cannot accommodate the examples and camera windows, the run reports the capacity problem before inference. Only student frames can be cited as evidence.

## Storage and recovery

```text
exercises/<exercise-id>/
  draft.json
  draft-original-<sha256>.json  original source-based draft, retained on first edit
  revisions/<revision-id>.json
  assets/                 imported photos, normalized demonstration and metadata
sessions/<recording>/analyses/<run-id>/
  inputs.json             frozen exercise, model, settings, windows and recording identities
  checkpoint.json         job progress, available evidence and combined findings
  responses/              accepted replies and the identities of images sent
  references/             verified instructor photos, demonstration and clip samples
  operator-review.json    checkpoint decisions, comments, pins and overall assessments
  cache/                  student images and seekable playback segments
```

Starting a run verifies the recording and the published exercise. Each accepted reply is saved before advancing its checkpoint. A provider failure pauses the run. Resume checks the saved connection, prompt version and media identities and reuses accepted work. A call interrupted before its reply reached disk can be sent again. Credentials stay outside run inputs.

Cached student frames are keyed by the source video digest, frame and requested size. If an older cache lacks that identity, Leo regenerates the requested image from the original recording. Already accepted responses stay on disk.

Checkpoint saves check the finding and previous decision version under a run-local lock. A review mark, judgment, comment and timestamp are written together. An overall assessment is tied to the versions of every reviewed checkpoint. Selecting another recording, run or checkpoint preserves its own unsaved edits during the desktop session.

Completed runs retain their frozen inputs and original decisions. Earlier schema-2 runs can supply corrections from `review.json`. The old prompt version requires starting a new run for further model work. Run-format 1 appears in the read-only archive. A damaged or missing run is reported separately from other saved runs.

If an exercise has an unreadable publication, Leo shows a warning. A publication that exactly matches the current saved draft can still be used. Otherwise the instructor must repair the history or publish the intended checklist again.

Earlier exercise revisions keep the instructor's answers and the original wording of each question, including questions about removed steps. The first save of a source-based draft archives the complete original beside its editable copy. When reopening a run from the first whole-checklist prompt, Leo checks each response against that run's saved reference setting, photo order and checkpoint links.

## Validation

The workspace tests cover publication, reference provenance, image capacity, finding and citation validation, independent rechecks, resume and review versioning. The local desktop scenarios exercise native WKWebView controls, FFmpeg and a loopback model service. Those tests validate software behavior. Measuring model accuracy on student recordings requires a labeled evaluation set.
