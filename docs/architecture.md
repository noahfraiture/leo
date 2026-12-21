# Leo Architecture

Leo is a local, session-scoped recording and analysis application for zero or more configured RTSP cameras. The desktop process owns preview, direct host recording, operator metadata, completed-session discovery, and explicit model analysis. A session is portable under one configured data root.

The [analysis workflow](analysis-workflow.md) details exercise preparation, whole-checklist scanning, evidence review and storage. The earlier [capture architecture map](architecture-map.html) remains useful for recording ownership; use the workflow document for current analysis.

## Workspace

The Cargo workspace contains exactly three crates:

| Crate | Type | Responsibility |
| --- | --- | --- |
| `app` | Library plus desktop binary | Dioxus routes and views, startup configuration, preview bridge, shared operator state, logging, and root-scoped tasks. |
| `backend` | Library | Durable session events, FFmpeg recorder supervision, finalized segment discovery, sampling plans, gap warnings, frame extraction, provider transport, and checkpoints. |
| `camera` | Binary | One fixture-backed Axis-shaped virtual camera per process for local development and acceptance. |

The desktop crate depends on `backend`. The virtual camera is a separate local process and communicates only through HTTP and RTSP sockets.

## End-To-End Flow

```text
each configured camera RTSP (0..N)
                                +--> app MediaMTX --> WHEP/WebRTC --> keyed preview
                                |
                                `--> FFmpeg supervisor --> camera-<id>/*.mkv

events.jsonl + finalized MKVs + recording-complete
                                |
                                `--> confirmed exercise + optional references + one model
                                      --> overlapping image windows, whole-checklist scan
                                      --> one consolidation of cited observations
                                      --> automatic independent look at eligible uncertain findings
                                      --> synchronized evidence review + instructor decisions
```

Preview and recording make independent RTSP/TCP connections. Preview availability does not establish recording health, and a failed preview does not stop a recorder. Camera participation controls analysis sampling. Excluded cameras remain visible and record for the complete active session.

### Backend Responsibility Boundaries

| Module | Responsibility |
| --- | --- |
| `recording::recorder` | Owns the command actor, per-camera supervisors, FFmpeg attempts, reconnects, and complete child-process cleanup. |
| `recording::segment` | Discovers only finalized direct MKV files and uses bounded FFprobe calls to validate their media timing and reject overlaps. It neither starts recording nor repairs partial files. |
| `session::controller` | Creates an active event log and durably appends validated operator actions. |
| `session::event_log` | Defines and strictly replays the private versioned JSONL schema into a completed `Session`. |
| `session::catalog` | Lists only ended, marker-gated sessions and durably creates the completion marker. |
| `exercise` | Owns editable checklists, ambiguity questions, captioned object photos, demonstration clip ranges and published revisions. |
| `model`, `runtime` | Structured model requests, pinned model files and one desktop-owned local inference process. |
| `analysis::evidence` | Reuses recorded sampling schedules, resolves source identities, extracts student images and prepares camera playback segments on a shared recording clock. |
| `media::process` | Bounds file-producing media conversions and owns child cleanup on completion, timeout, polling errors, and normal desktop shutdown. |
| `analysis::run` | Freezes inputs, scans each window once for all criteria, consolidates observations, optionally rechecks one episode, and saves separate operator review history. |
| `analysis::session` / `analyzer` | Historical single-model evaluator retained for reproducible prior experiments; separate from desktop recording review. |

`recording::recorder` remains one module despite its size. Its command actor, camera supervisors, FFmpeg attempt pump, and cleanup paths share stop and fault ownership. Splitting them would require a wider process-lifecycle API without removing state-machine complexity. About three fifths of the file is colocated concurrency and cleanup coverage.

## Application Settings

Leo owns production configuration in one strict, versioned `settings.json`. The desktop app supports macOS and Linux; Windows is not supported. Production startup reads that platform file and standard platform directories, not legacy application environment variables or the process current working directory.

| Platform | Settings file | Default data root |
| --- | --- | --- |
| macOS | `~/Library/Application Support/Leo/settings.json` | `~/Library/Application Support/Leo/data/` |
| Linux | `${XDG_CONFIG_HOME:-$HOME/.config}/leo/settings.json` | `${XDG_DATA_HOME:-$HOME/.local/share}/leo/` |

Settings schema 6 stores cameras, storage, recorder timeout, logging and one `workflow.preset`. Its values are `standard` and `fastPreview`. Loading schema 5 keeps recording settings and initializes Standard. An explicit Save persists the upgrade. Camera IDs are nonzero, immutable and unique. The initial scan samples participating cameras every second.

The desktop owns a single `llama-server` process and starts it on the first request. The model catalog pins a weight file and vision encoder by revision, size and SHA-256. Downloads publish each verified file atomically. An installation can be copied between compatible machines. The model cache lives under `models/` in the platform default data root, independent of a recording disk. The local server uses an OS-assigned loopback port and a fresh private token. An analysis saves the model build and a logical local provider identity. Resuming resolves that same build to the current process. The instructor can open finished runs without loading either model.

A saved preset applies to subsequent checklist checks and new recordings' analyses. It also determines the model for consolidation and automatic rechecks. The packaged presets use 30-second windows with two overlapping frame sets and a 32-image budget including instructor references. A local request can run for as long as it makes progress within its token budget. Leo pauses after 900 seconds without progress processing the prompt or generating tokens. The saved failure identifies the stage, the most recent progress and the counters reported by the runtime. Model download, verification and startup run outside the UI thread. Recording and review remain available if the runtime or model files are unavailable.

Fast preview uses Qwen's recommended non-thinking sampling parameters. In a native test, the server's generic sampling defaults let a single scan hit the 12,000-token output limit on a 30-second recording. [Qwen3.5-4B model card](https://huggingface.co/Qwen/Qwen3.5-4B#best-practices)

Standard allows up to 4,096 thinking tokens per request within its 12,000-token total, leaving room for the structured response.

Settings text inputs retain native typing while input events update the root-owned draft. The selected camera editor is keyed by stable camera ID, so switching cameras replaces its native fields with that camera's own values. Saves preserve later edits, and returning from another route restores the current draft.

`dataRoot: null` selects the platform default. Save validates recording fields and atomically publishes owner-only settings while navigation remains available. Changes to cameras, storage, logging and recording activate after restart. Changing the data root leaves existing recordings in their original location.

## Desktop Ownership

`app::launch` resolves the platform store and follows this ownership flow:

```text
platform settings.json
    |-- missing -> Dioxus shell + first-run Settings
    |-- invalid -> startup error
    `-- valid -> logging + recorder + catalogue + preview -> Dioxus shell
```

The desktop crate keeps these responsibilities in explicit modules: `desktop::bootstrap` loads
settings and prepares runtime dependencies, `desktop::launch` binds process owners to the native
event loop, `desktop::shell` installs Dioxus contexts and root-scoped tasks, and `route` defines the
route table. The `operator` module owns recording and session selection. `exercises` owns configuration editor state; `analysis` owns run histories, execution, playback and corrections. `inference` shares the model and its progress between checklist checks and analysis; `media` serves registered playback assets. Route views remain under `views`; Settings groups capture and model configuration.

A missing file opens Settings with a zero-camera draft. An unreadable file, unsupported schema, invalid recording fields, or unavailable required storage opens a recovery shell with Settings accessible. Optional metadata errors do not prevent recorder startup. Valid recording settings spawn `RecorderRuntime` after its FFmpeg/FFprobe preflight. Logging falls back to stderr and catalogue failure produces a warning while capture remains available. Preview startup remains independent.

Every shell branch receives `RuntimeAvailability` and `SettingsContext`. Concrete `ResolvedSettings`, `PreviewState`, `RecorderBootstrap`, and initial operator-state contexts exist only in the ready branch; `ReadyApp` alone takes the recorder event receiver and provides `Signal<OperatorState>`. Setup, failed, and ready Settings routes therefore never require operational contexts. Missing settings initially select Settings. A runtime failure after valid settings initially selects Monitor, where the failure and a Settings link remain visible.

Zero cameras is a ready runtime: Leo skips MediaMTX, retains the recording catalogue and exercise editor, omits Start from Monitor, and independently rejects an attempted empty start before creating session storage. Preview startup failure is warning-only: it produces ready operator state with recovery guidance, and recording remains available.

The desktop event-loop owner retains the local inference runtime, `RecorderRuntime`, the preview `Bridge`, and `LogGuard`. On normal loop destruction it stops the model server, then closes analysis conversion admission and stops and reaps registered converter children, including conversions running on blocking workers. It then requests recorder shutdown, interrupts in-progress readiness or finalization, stops or kills and reaps children, joins the management thread, stops and reaps MediaMTX, and drops the log guard so queued JSON events flush.

`ReadyApp` owns the single recorder event receiver and allocates one `Signal<OperatorState>` in Dioxus's root scope above the router. Root-scoped session and analysis futures own work across awaits, so capture finalization and model analysis continue when the instructor changes pages. Recorder threads communicate with UI state only through the event channel. The navigation bar always exposes Monitor, Recordings, Exercises and Settings. A recording review has its own route, `/recordings/:session_id`, so Back and the Recordings link return to the catalogue while preserving drafts.

Start reserves its transition synchronously, then a worker creates exclusive staging directories before the recorder starts. The initial metadata write and failed-start directory cleanup also run on workers. Every continuation rechecks ownership before proceeding or publishing, so a late startup failure cannot delete a fault-owned folder or replace its warning.

If the recorder event channel closes, recorder availability stays failed until restart. This blocks another Start even if the app was idle or a successful Stop was still publishing its completed recording.

## Preview

The app supervises MediaMTX `v1.18.2` as a loopback-only protocol adapter:

```text
configured camera RTSP URL
    -> on-demand RTSP/TCP pull
    -> private MediaMTX camera index path
    -> 127.0.0.1:8889 WHEP
    -> WebRTC media on 127.0.0.1:8189/UDP
    -> native webview video element
```

The generated configuration disables recording and unrelated protocols and grants read access only from loopback to generated paths. Each bridge startup generates a fresh preview password, held in its private temporary configuration and passed to Leo's mounted WHEP readers. Other browser pages cannot read the preview without that password. Credential-bearing RTSP URLs remain in the private configuration and are never sent to the webview. Preview access is separate from camera and provider credentials and is never persisted in settings or analysis inputs.

The MediaMTX version check has a five-second deadline and accepts at most 128 bytes of output. A stalled check is stopped and reaped, then reported as a preview warning while the recording interface remains available.

Monitor keeps one keyed feed mounted per configured camera. Each reader verifies a per-mount owner token and retains its own video element, so delayed configuration delivery, script loading and cleanup cannot claim a newer view's stream after navigation. An unmounted feed does not start a reader when loading finishes. Monitor displays preview failure, analysis inclusion, and recorder status separately. Recorder states are Idle, Starting, Recording, or Reconnecting.

## Session Lifecycle

Only one recording session may run at a time.

### Start

Start creates an exclusive timestamped staging directory and one camera directory per configured ID. Every camera is sent to `RecorderRuntime`, including cameras initially excluded from analysis. One supervisor per camera starts direct FFmpeg recording equivalent to:

```text
ffmpeg -hide_banner -loglevel info
  -rtsp_transport tcp
  -timeout <persisted recorder timeout in microseconds>
  -i <configured camera URL>
  -map 0:v:0 -an -c:v copy
  -avoid_negative_ts make_zero
  -f matroska
  <camera directory>/.attempt-<uuid>.partial.mkv
```

There is no video transcoding and no audio output. Matroska accepts H.264 or H.265 stream copy and allows useful finalization after interruptions. FFmpeg progress must report at least one output frame and the partial file must be nonempty before that camera is ready. The session becomes Active after every configured camera is ready. `SessionController` then attempts to create the start event; a metadata failure produces a warning while capture continues.

If any initial recorder fails or times out, startup interrupts every attempt, stops or kills and reaps all children, removes the staging directory when cleanup is sound, and returns to Idle with one shared error. It creates neither a completed event log nor a completion marker.

### Operator Actions

Participation changes affect the later sampling schedule only. Before Start they prepare initial selections. During recording, the app appends one durable event before changing visible state. Metadata write uncertainty leaves capture active, retains the last saved selections, disables further metadata changes, and keeps Stop usable. It does not trigger recorder cleanup.

Event schema 3 includes a contiguous sequence number, session UUID, UTC audit time, deterministic monotonic session offset, and action. The start event snapshots the fixed sampling interval and each camera's initial participation. Analysis replays this snapshot and the timestamped participation changes.

| Operator intent | Durable event | Effect on recording | Effect on later analysis |
| --- | --- | --- | --- |
| Start | `SessionController::create` writes `session_started` after every recorder is ready. | All configured cameras are already recording. | Snapshots the application's sampling interval and initial camera participation. |
| Include or exclude a camera | `SetCameraParticipation` writes `camera_participation_changed`. | None; the camera keeps recording. | Starts or ends that camera's sampling period at the event offset. |
| Stop | `EndSession` writes `session_ended` before the app separately stops the recorder. | The action itself does not control FFmpeg. | Establishes the exclusive end of the sampling timeline. |

Browsing recordings, editing exercises and reviewing analysis results do not append operator events. `SessionController::apply` flushes and synchronizes each JSONL line before returning. For participation changes, the workflow updates corresponding UI state only after that call succeeds.

### Disconnect And Reconnect

After initial readiness, an unexpected camera exit or bounded RTSP timeout is a recording gap rather than an immediate session fault:

1. Finalize any valid media from that attempt.
2. Set only that camera to Reconnecting.
3. Wait one second.
4. Start a new unique partial MKV.
5. Return to Recording when new media arrives.

Other camera supervisors continue independently, and retries continue until Stop. A failed host storage probe, child spawn, interruption, kill, reap, or finalization is fatal. A fatal event is claimed once by the root workflow, sets the canonical shared alert, attempts the end event and recorder cleanup, preserves the faulted directory, and never writes a completion marker.

### Stop

Operator Stop first attempts the durable end event and always commands recorder Stop, even if the event append failed. End-event writes, completion-marker synchronization and catalogue reads run in filesystem workers; the root-owned task awaits them in order without blocking UI navigation. Fatal cleanup also writes its end event on a worker. Each camera receives FFmpeg's graceful `q`; a child still alive after five seconds is killed and reaped. Every nonempty attempt is probed before promotion:

- exactly one video stream is required;
- container start must be finite and nonnegative;
- duration must be finite and positive;
- the segment start is estimated from first media progress and clamped after the previous segment end;
- valid media is atomically renamed to `<segment-start-UTC-ms>.mkv` without overwrite;
- empty attempts are removed and invalid nonempty attempts remain for diagnosis.

At least one camera must produce a valid segment. Gaps on individual cameras are allowed. If all attempts are empty or invalid, Stop reports a recording fault and preserves the incomplete directory without a completion marker.

After recorder Stop, probing, and promotion succeed, the workflow returns to Idle even if the end event or completion marker failed. Such failures produce a metadata warning and keep the incomplete folder discoverable, allowing the next session. Discovery failure retains existing rows, and its error remains visible alongside any metadata warning. Stop admission invalidates older catalogue reads and reserves discovery until finalization applies its own result. Only a valid ended log plus a durable completion marker makes a session eligible for analysis. Recorder cleanup or media-finalization failures still leave the session Faulted.

## Portable Session Storage

All files needed to move and resume a completed session remain below one directory:

```text
<data-root>/
|-- logs/
|   `-- leo.jsonl.<date>
|-- exercises/<exercise-id>/
|   |-- draft.json
|   |-- revisions/<revision-id>.json
|   `-- assets/<asset-id>.<jpg|png|mp4> and media metadata
`-- sessions/
    `-- <start-request-UTC-ms>/
        |-- events.jsonl
        |-- recording-complete
        |-- analyses/<run-id>/
        |   |-- inputs.json
        |   |-- checkpoint.json
        |   |-- responses/
        |   |-- references/
        |   |-- operator-review.json
        |   `-- cache/
        `-- recordings/
            `-- camera-<id>/
                |-- <segment-start-UTC-ms>.mkv
                |-- <later-segment-start-UTC-ms>.mkv
                `-- .attempt-<uuid>.partial.mkv
```

The `camera-<id>/` directory repeats for every camera recorded in the session.

The directory timestamp is a collision-resistant creation key; the UUID in `events.jsonl` is the durable session identity. After Stop finalization, `recording-complete` is installed without overwrite as a synchronized one-byte sentinel, the parent directory is synchronized, and the marker is truncated and synchronized to its accepted zero-byte state. A complete run directory is atomically published after analysis planning. An active or crashed recording can lack the completion marker.

Exercise writers and analysis execution/review hold exclusive file-lock guards. A guard explicitly unlocks before closing its descriptor, so a descriptor duplicated during child process creation cannot extend the writer's ownership. A competing run reports busy; lock I/O failures remain storage errors.

In practice, the files form a small commit protocol:

| Path | Created or changed when | Meaning |
| --- | --- | --- |
| `events.jsonl` | Created after all cameras report ready; one synchronized line is appended per action. | Authoritative session timeline. The first line must be `session_started`, sequence numbers and offsets cannot decrease, and the last action must be `session_ended`. |
| `recordings/camera-<id>/.attempt-*.partial.mkv` | Written during one FFmpeg connection attempt. | In-progress or diagnostically retained media; never consumed by analysis. |
| `recordings/camera-<id>/<UTC-ms>.mkv` | Atomically promoted after a nonempty attempt passes FFprobe validation. | Finalized media whose filename estimates its first frame's UTC time. |
| `recording-complete` | After the end event and every recorder cleanup and promotion succeed, installs a synced one-byte sentinel, syncs the directory, then truncates and syncs it to zero. | Only the final zero-byte state makes the directory visible to the session catalogue. |
| `analyses/<run-id>/` | Complete frozen inputs are published before execution; accepted responses precede atomic checkpoint updates. | Independent saved runs, durable job progress and separate human review history. |

`Session::load` reconstructs state by replaying `events.jsonl`; there is no separate mutable session snapshot. The catalogue requires both a valid ended log and the completion marker. Analysis then combines that replayed timeline with the finalized segments, so moving the whole completed directory does not change the plan identity.

The catalogue also returns direct recording folders with missing or invalid metadata as incomplete. Copied folders sharing a session ID are all unavailable until only one remains in the catalogue, so selection and cached analysis cannot target the wrong folder. A saved run copied under a different recording is listed as unavailable and cannot update that recording's history or another recording's cached corrections. Original files remain in place. Recordings offers folder access for incomplete sessions. Manual refresh runs in a root-owned background task, preserving later selection changes and rejecting results superseded by newer discovery. No automatic repair or crash-continuity subsystem is provided.

Discovery scans direct children only and rejects symbolic links. A completed session requires both a valid ended event log and the marker. Finalized segment discovery accepts only direct regular files whose names are numeric UTC milliseconds with exact `.mkv` extension. It ignores partial and unrelated files, probes duration, rejects duplicate starts and same-camera overlap, and sorts by stable camera ID and start time.

Absolute paths are excluded from checkpoint plan identity, so a completed directory can move intact to another local filesystem path. Leo does not perform that move.

## Exercise preparation and recording review

The exercise editor owns one instructor-authored checklist. The exercise store publishes immutable revisions containing stable checkpoint identities, scene and order policy, instructor answers, exercise-wide captioned images and checkpoint ranges on a demonstration. The optional ambiguity checker returns a quote and a question about a checkpoint. A response applies only to the draft that generated it.

A recording can have several independent runs. The backend freezes the selected revision, instructor assets, model, recording identities and evidence windows at launch. Each window is scanned once for the complete checklist. Consolidation validates student citations. Eligible uncertain findings get one automatic independent look at the original interval and additional student frames. A stated gap in exercise policy sends the finding to the instructor. Standalone "no", "false" and "none" responses leave it eligible for a closer look. The combined finding and both underlying responses remain in the run.

The review workspace places clickable checkpoints beside synchronized camera footage. Every camera maps the shared session clock to its recorded segments, including gaps. The media registry serves bounded byte ranges for seekable student playback and the frozen instructor demonstration. Saving a checkpoint writes the instructor judgment, comment, optional pinned moment and review mark atomically. An optional overall assessment belongs to that exact set of reviewed findings. [Exercise preparation and recording evaluation](analysis-workflow.md)

## End-To-End Coverage

The recording scenarios drive the production desktop entry point and two fixture cameras through Start, Stop, analysis and recovery. The review scenario saves and reopens instructor judgments. On macOS it uses the production stylesheet and sends a native mouse press and release to Pause, then checks that the timeline and both cameras hold their position. Additional desktop scenarios cover editing and publishing a checkpoint with a clip, shared caption and clarification, exercise library recovery, and application settings.

| Coverage | What is real | What is substituted or absent |
| --- | --- | --- |
| Workspace and operator tests | Session persistence, state transitions, catalogue rules, sampling plans, checkpoints, and failure handling. | External processes are isolated where the test does not need media. |
| Dioxus SSR render tests | Monitor, exercise preparation, recording review and their navigation with prepared operator state. | No DOM-event dispatch, native webview, browser media stack, or mouse automation; operator actions are covered separately by state and task tests. |
| Virtual-camera and recorder checks | MediaMTX, RTSP/TCP, two simultaneous readers, FFmpeg stream copy, playable MKV output, reconnect, and process cleanup. | Fixture video replaces physical cameras. |
| Local analysis check | Completed session directory, real FFprobe/FFmpeg extraction, gap-aware planning, durable callbacks, and checkpoint output. | A deterministic Rig mock replaces the model provider. |
| Desktop E2E scenarios | Two fixture-camera processes, WKWebView and Dioxus event handlers, FFmpeg recording, Stop finalization, session discovery, local extraction, production OpenAI HTTP transport, checkpoint recovery, degraded preview handling, results UI, and shutdown. | The fixed pair is a test setup; fixture video and a loopback OpenAI-compatible server are the default, and DOM events are programmatic rather than OS pointer events. |
| Paid evaluation compile check | The historical evaluator type-checks through the backend checkpoint API. | It does not run or contact OpenAI without separate approval. |

The desktop E2E creates a private temporary settings file and a separate test-only model fixture. The feature-gated test launcher checks the destination and proxy settings before starting the app. A loopback server handles ordinary tests. Direct OpenAI access requires both paid gates and explicit credentials.

Before driving a scenario, the native driver also runs the production preview-reader program against controlled video elements and a reader double. This checks delayed unmount/remount ownership and normal attachment/cleanup without opening an extra connection; it is separate from the scenario's real WebRTC preview checks.

Packaged-app pointer automation and physical-camera acceptance remain separate work. External-storage loss has an optional manual drill in the [validation checklist](validation.md); hot recovery is not implemented. The complete desktop scenario has a doubly gated real-OpenAI mode for manual output judgment.

## Virtual Cameras

One `camera` process represents one local fixture-backed source and supervises an RTSP-only MediaMTX server and an FFmpeg fixture publisher. The checked-in recipes start two independent fixture examples:

| Recipe | HTTP | RTSP | Fixture |
| --- | --- | --- | --- |
| `just camera-1` | `127.0.0.1:8080` | `127.0.0.1:8554` | `camera/fixtures/salon-1.mp4` |
| `just camera-2` | `127.0.0.1:8081` | `127.0.0.1:8555` | `camera/fixtures/salon-2.mp4` |

Each RTSP stream is available at `/axis-media/media.amp`. The fixture publisher loops the video and scales a live center crop back to the source dimensions. A relative zoom command changes that crop for every reader of this camera. Pan and tilt remain validation-only. HTTP health becomes available after FFmpeg publishes its first frame. Ctrl-C or a child exit shuts down both children.

Monitor offers Zoom out and Zoom in for the selected camera while idle or recording. `operator::spawn_zoom_camera` binds each click to that camera. `OperatorState` tracks pending requests and errors per camera across Start. Other cameras and session controls remain available. Stop or a recorder fault cancels pending zoom requests and clears errors.

The backend checks the channel's VAPIX command list and sends one relative movement of +1000 or -1000 device units. The RTSP URL's `camera` query parameter selects the Axis channel (default 1). An optional per-camera `controlUrl` in settings.json specifies a separate HTTP(S) origin and owns its credentials. The default uses the RTSP host and credentials over HTTPS on port 443.

For default endpoints on private IPv4 addresses, Leo also verifies [Axis factory Device IDs](https://help.axis.com/en-us/axis-os-knowledge-base) with the [Axis ECC and RSA bundles](https://www.axis.com/support/public-key-infrastructure-repository) in `backend/src/zoom/`. This assumes a trusted LAN where each configured IP leads to the intended camera. Explicit `controlUrl` values and other hosts retain standard HTTPS verification.

## Development Recipes

Enter `nix develop` in each of three terminals, then start the two-fixture local example:

```bash
just camera-1
just camera-2
just app
```

On first run, `just app` opens Settings. Add the two fixture RTSP URLs shown in the README, save, and restart to activate the example. `just vlc` inspects camera 1 independently. `just css` regenerates the app's local Tailwind CSS and daisyUI output.

Run the named local checks using `just test-e2e`. Individual media checks can also be selected by exact name as shown below. The [test recipes](../justfile) list every scenario.

```bash
nix develop --command cargo test -p backend analysis::run::tests::references::frozen_demonstration_keeps_its_checkpoint_and_ordered_model_panels -- --ignored --exact
nix develop --command cargo test -p backend analysis::video::extractor::tests::extracts_fixture_frame_as_jpeg -- --ignored --exact
nix develop --command cargo test -p backend analysis::session::tests::full_local_ffmpeg_and_mock_model_analysis_uses_pre_and_post_gap_segments -- --ignored --exact --nocapture
nix develop --command cargo test -p camera --test rtsp_stream zoom_changes_only_the_selected_recording -- --ignored --exact
nix develop --command cargo test -p camera --test rtsp_stream fixture_streams_h264_to_two_readers_and_stops_cleanly -- --ignored --exact
nix develop --command cargo test -p camera --test rtsp_stream host_recorder_records_playable_mkv -- --ignored --exact --nocapture
nix develop --command cargo test -p camera --test rtsp_stream host_recorder_starts_with_low_bitrate_video -- --ignored --exact --nocapture
nix develop --command cargo test -p camera --test rtsp_stream host_recorder_reconnects_into_a_second_segment -- --ignored --exact --nocapture
```

The local desktop scenarios are also exact ignored Cargo tests:

```bash
LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 cargo test -p camera --features desktop-e2e --test desktop_e2e desktop_operator_flow_records_two_cameras_and_analyzes -- --ignored --exact --nocapture --test-threads=1
LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 cargo test -p camera --features desktop-e2e --test desktop_e2e desktop_analysis_resumes_after_transient_provider_failure -- --ignored --exact --nocapture --test-threads=1
LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 cargo test -p camera --features desktop-e2e --test desktop_e2e desktop_recording_remains_usable_without_preview -- --ignored --exact --nocapture --test-threads=1
LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 cargo test -p camera --features desktop-e2e --test desktop_e2e library::desktop_exercise_library_keeps_healthy_configurations_available -- --ignored --exact --nocapture --test-threads=1
LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 cargo test -p camera --features desktop-e2e --test desktop_e2e editing::desktop_preparation_publishes_the_selected_clip_caption_and_answer -- --ignored --exact --nocapture --test-threads=1
```

## Paid Evaluation Gates

The paid application evaluations are absent unless Cargo feature `paid-openai-evaluations` is enabled, remain ignored with explicit cost warnings, and assert `LEO_RUN_PAID_OPENAI_TEST=1` before constructing temporary storage, session, or provider. `OPENAI_API_KEY` and `ANALYSIS_MODEL` are evaluation-process inputs only; the production desktop uses the local preset catalog. The documented paid recipe rejects `OPENAI_BASE_URL` because desktop paid validation targets OpenAI directly. The historical checkpoint evaluation uses one short local MKV and calls the preserved backend evaluator directly. The current desktop workflow is covered by the run coordinator and desktop scenarios.

The safe verification is compile-only:

```bash
cargo test -p app --features paid-openai-evaluations openai_evaluations::natural_fixture_exercises_application_checkpoint_flow --no-run
```

The complete desktop scenario uses a loopback mock unless both `LEO_E2E_REAL_OPENAI=1` and `LEO_RUN_PAID_OPENAI_TEST=1` are set; the recovery scenario always uses a loopback failure, and the preview-degraded scenario makes no provider request. These variables are test gates, not app configuration. Mock mode disables inherited HTTP proxies so fixture images remain on loopback. The mounted driver independently permits only a numeric loopback base URL or real mode with both gates, no base override, and nonblank credentials. Real mode preserves its session for inspection under `target/desktop-e2e-real/` or `LEO_E2E_OUTPUT_DIR`. Every successful scenario proves the app and fixture-camera process groups have no surviving children. The preview-enabled scenarios also prove clean preview shutdown; the degraded scenario proves recording completes without a preview bridge.

Do not set `LEO_RUN_PAID_OPENAI_TEST=1`, execute either paid path, or send an external provider request without separate explicit approval. Normal suites, the mock desktop E2E, and the exact local media checks do not perform paid work.

## Logging And Sensitive Data

The app emits compact human-readable logs to stderr and daily JSON lines to `<data-root>/logs/leo.jsonl.<date>`. The persisted `LogLevel` controls both. Before valid settings are available, and whenever file logging initialization fails, Leo attempts an `info`-level or configured-level stderr fallback so the shell can still report startup failure. The retained nonblocking writer guard flushes during normal desktop shutdown.

Structured events cover settings state, preview startup, recorder attempts and cleanup, operator-state transitions, discovery skips, gap planning, checkpoint saves, and analysis completion or failure. Logs must not contain API keys, RTSP credentials or full URLs, checklists, prompts, image bytes, or model request bodies. The provider-payload and Dioxus VNode tracing targets are permanently disabled even at `trace`.

## Current Limits

- The app process owns recording. A hard crash, force quit, laptop sleep, or power loss can leave FFmpeg children or partial MKVs; orphan cleanup, a recorder daemon, active-session recovery, and recorder reattachment are not implemented.
- Normal shutdown is supervised, but recording does not survive desktop-process loss.
- A selected data root may be on an external SSD that is already mounted. Device discovery, identity checks, mounting, capacity monitoring, eject handling, and physical-SSD acceptance are not implemented.
- Parsed and filterable in-app log viewing is not implemented; see [issue #50](https://github.com/noahfraiture/leo/issues/50). Automatic log retention is not implemented; see [issue #51](https://github.com/noahfraiture/leo/issues/51). Automatic deletion, export and storage forecasting are absent. Candidate evidence playback is available through bounded derived clips.
- Physical camera acceptance and timeout calibration remain separate hardware work. Current acceptance uses local virtual cameras and fixtures only.
- Camera and recorder settings take effect on restart. Camera discovery, keychain storage for camera credentials, automatic restart and moving or aggregating old sessions are not implemented.
- A bounded request is buffered in memory. Each eligible temporal window is scanned once for the entire checklist. Long recordings can still create large consolidations; provider context failures pause explicitly without truncation or fallback. The preset memory allowance estimates working memory, including the context and vision encoder.
- Packaged media executables, multiple concurrent sessions or analyses, and recording cancellation are not implemented.
