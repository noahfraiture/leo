# Leo instructor workflow review

November 28, 2026

## Try the review

Open **Recordings → Review example · Line a mug** and select the original three-checkpoint analysis from **Previous analyses**. Start with **Choose a fluted liner** at **0:22–0:24**. The participant tears paper from a roll. The model marked it **Met**, although its own explanation identifies the wrong object. Expand **Instructor references** to compare it with the fluted liner in the demonstration and the captioned photo. Play or seek both student views using the shared timeline. Choose your judgment, optionally attach that time and a comment, then **Save and next**. The overall assessment becomes available after you review all three checkpoints.

To try authoring, open **Exercise editor**, select **Choose a fluted liner**, and find **Sequence clips** directly below its requirement. **Play example** shows the saved 0:15.800–0:20.600 instructor clip. To add another, use **Select a clip from the demonstration**, set the start and end, then **Attach clip**.

## Screen-by-screen comparison

The final interactive design supplied the baseline. Subsequent decisions moved captioned photos to the whole exercise, retained optional wording questions, moved automatic second looks into the backend and deferred PDF export. [Final prototype](exercise-preparation-and-review.html) · [Original alternatives](evaluation-design-review.html)

| Screen | Agreed experience | What the audit found and changed |
| --- | --- | --- |
| Analyze navigation | A compact header with preparation and recordings as the two work areas. | The app used two rows of controls and the general desktop theme. Analyze now uses one green header, the prototype's paper palette and serif headings. Monitor and Settings remain reachable. |
| Exercise preparation | One demonstration beside an ordered checklist. Select a checkpoint and attach a time range from the correct sequence. | The first implementation hid the clip action until a video loaded, listed attachments under the video, and stacked the panels on an ordinary laptop. Each checkpoint now offers a chooser or range-selection action and lists its own clips. The panels sit side by side from 851 px. Removed **Paste a checklist**. |
| Object references and wording | Shared captioned object images and optional questions for the instructor. | Both were present. Images now open at original resolution in the editor and review. The ambiguity check quotes the wording and saves instructor clarifications. |
| Recordings | **Session inbox.** Click a row to open the recording's latest run. | Rows previously relied on dates. They now show the latest exercise name when available, date, cameras, duration and status. Completing all checkpoints earns **Reviewed**, including after a restart. |
| Launch and history | **Quick launch.** Show the exercise, revision, model and example counts. Keep earlier runs accessible. | Launch omitted the revision and clip count. Both are now visible alongside the shared photo count. **Previous analyses** opens a saved run. **New analysis** starts another alongside it. |
| Progress and recovery | **Activity log.** Expose enough progress to diagnose a pause. | The progress bar, collapsed log and resume behavior were present. Log entries now describe the work in plain language. A completed run keeps processing details collapsed. |
| Checklist results | **Attention queue.** Each clickable row explains the checkpoint before opening it. | Rows show the requirement, judgment and review state. The attention filter was present. The list now stays beside the footage from 851 px, matching the prototype's laptop layout. |
| Evidence and corrections | **Footage first.** Synchronized cameras, followed by the model finding and the instructor's decision. | Playback, citations, comments and pins were present. Camera labels and citations now use the names saved with the recording. A paused citation shows the footage on first open. Instructor examples appear before the decision. |
| Student assessment | Keep the optional overall decision on the review screen. | The existing collapsible summary matches the design. Saving a checkpoint advances the review, and a final outcome is optional. |

## Differences retained intentionally

- A checkpoint can use its observable requirement as its title. Short requirements can be written once. Draft saving lets an instructor leave an unfinished exercise and return later.
- The launch screen uses actual configured models. Progress counts real requests, including any automatic closer look. The instructor can grade a finding directly.
- The instructor can play full-motion examples. The model receives up to four ordered frames per example clip. Its supporting evidence comes from student footage.

## Example material

The active library now contains one published exercise, one recording and one ready analysis. The six previous exercises and five previous recordings, including their analyses, are in the Mac Trash.

The student and demonstration come from two separate CaptainCook4D kitchen recordings, **26_136** and **26_19**. The two synchronized student views are the original GoPro frame and an explicitly labeled detail crop from the same camera. The object photo comes from the demonstration at 0:18.700. [Dataset and authors](https://captaincook4d.github.io/captain-cook/)

## What the run showed

Leo ran **WeMM Video (local vision)** over the 30-second student recording. It scanned three windows, consolidated its observations and automatically revisited two checkpoints. The saved results are the model's actual outputs.

| Checkpoint | Initial finding | After automatic review |
| --- | --- | --- |
| Set down the mug | Cannot verify | Met |
| Choose a fluted liner | Cannot verify | Met, despite the explanation identifying a paper towel |
| Press the paper into the mug | Met | Met, kept after the initial pass |

The **Needs attention only** filter follows the final judgment. An incorrect **Met** can escape that filter. All three checkpoints are available to the instructor. The saved recording, references and review work offline. Starting another analysis uses the model configured in Settings. The configured local server was offline during this audit, so the example used a separate local WeMM service with structured output and citation constraints.

## Verification

- In the desktop app, I opened the exercise's video chooser, played its bounded liner clip and opened the full-resolution photo. I reopened the installed model run, played both student views and jumped to **0:23.500**. Both showed the participant and the sheet of paper when paused.
- On a separate copy of the same recording, I saved and reopened all three instructor decisions, a comment pinned to **0:23.250**, and an overall **Needs practice** assessment. The installed copy starts at **0 of 3 reviewed**.
- All **421 workspace tests** and **19 local end-to-end scenarios** passed, including native two-camera playback and instructor review. Formatting and strict Clippy checks passed.
