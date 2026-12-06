# Leo

Leo is a local desktop app for recording and analyzing a student's exercise from zero or more RTSP cameras. It records every configured stream directly to local storage, keeps session metadata beside the media, and analyzes completed sessions on demand.

## Workspace

| Crate | Responsibility |
| --- | --- |
| [`app`](app/) | Dioxus desktop UI and runtime orchestration. |
| [`backend`](backend/) | Recording, sessions, local media processing, and analysis. |
| [`camera`](camera/) | Fixture-backed virtual Axis camera for development and tests. |

The [exercise and recording guide](docs/analysis-workflow.md) covers preparing checkpoints, starting an analysis and reviewing camera footage. See [the architecture](docs/architecture.md) for system design and [validation checks](docs/validation.md) for local, provider and physical-hardware coverage.

## Compare vision models

Run `python3 -m benchmarks list` from this checkout to see the reusable video benchmarks. The [benchmark guide](benchmarks/README.md) covers running models, comparing scores, and locating the original experiments.

## Run Locally

The Leo desktop app supports macOS and Linux. Windows is not supported.

The development environment targets Apple Silicon macOS. The two fixture-camera recipes below are one development example, not a deployment camera-count requirement. Run `nix develop` in each of three terminals, then start one process per terminal:

```bash
just camera-1
just camera-2
just app
```

On first launch, `just app` opens Settings. Add the fixture cameras with RTSP URLs `rtsp://127.0.0.1:8554/axis-media/media.amp` and `rtsp://127.0.0.1:8555/axis-media/media.amp`, save, and restart Leo to activate them. If recording settings cannot load, Leo opens Settings with recovery guidance. Invalid monitoring or analysis settings leave recording available.

For recording zoom with these fixtures, set the first camera's `controlUrl` to `http://127.0.0.1:8080` and the second's to `http://127.0.0.1:8081` in `settings.json`, then restart Leo. During recording, select a camera in Monitor and click **Zoom out** or **Zoom in** under its name. Each click moves that camera one step.

### Find physical Axis cameras

Run the standalone discovery script with Python 3. It detects the Wi-Fi subnet on macOS or the default network interface on Linux, checks the [Axis device information API](https://developer.axis.com/vapix/network-video/basic-device-information/) over HTTP/HTTPS without logging in, and prints web links and default RTSP URLs:

```bash
python3 scripts/find-axis.py
python3 scripts/find-axis.py --network 192.168.1.0/24
```

Use `--interface en0` to select an interface, or `--timeout 3` for slower devices. No packages or administrator privileges are required. HTTPS discovery accepts self-signed device certificates and sends no credentials. Cameras must be reachable from this network; Wi-Fi client isolation or disabled anonymous identification can prevent discovery. Printed RTSP URLs use the default path and port and may need camera credentials in Leo.

## Application Settings

Leo owns production configuration in Settings and one platform settings file:

| Setting | Purpose |
| --- | --- |
| Cameras | Generated immutable ID, name, RTSP URL, and initial analysis inclusion for each camera. |
| Data root | Optional parent for `sessions/` and `logs/`; blank uses the platform default. |
| Recorder timeout | Initial all-camera readiness and bounded RTSP I/O timeout in seconds. |
| Analysis preset | Standard for everyday reviews or Fast preview for demos and smaller computers. Both run the full workflow locally. |
| Log level | `error`, `warn`, `info`, `debug`, or `trace` for stderr and JSON logs. |

| Platform | Settings file | Default data root |
| --- | --- | --- |
| macOS | `~/Library/Application Support/Leo/settings.json` | `~/Library/Application Support/Leo/data/` |
| Linux | `${XDG_CONFIG_HOME:-$HOME/.config}/leo/settings.json` | `${XDG_DATA_HOME:-$HOME/.local/share}/leo/` |

Saving a preset applies it to the next checklist check or new analysis. A paused run resumes with its original model. Restart Leo to activate changes to cameras, storage, logging or recorder settings.

The first model request downloads the selected weights and vision encoder. Standard uses Qwen3.8-27B (17.5 GB) and Fast preview uses Qwen3.5-4B (3.4 GB). Leo verifies both files and reuses them offline. To equip an offline machine, copy the selected preset directory from `models/` under the platform's **default data root** to the same location on the destination. Opening completed reviews requires only the recording and its saved analysis.

The initial scan samples each included camera every 1,000 ms. Including a camera starts a new sampling period immediately. Each recording stores the interval chosen by the application.

Analysis runs save their model and evidence settings. Resume uses the saved run inputs.

If participation metadata cannot be saved, camera recording continues, controls show the last saved selections, and Stop still works. After Stop, retained recordings with incomplete metadata appear in Recordings with an option to open their folder. A new recording session is allowed when media finalization succeeded. Actual recorder failures still require recovery.

Leo reads settings schema 6 and session event schema 3. Opening schema 5 retains camera and storage settings and selects Standard. The next Save writes the new settings format.

## Development

```bash
just test-unit
just test-e2e
just css
```

The normal checks are free and use local fixtures and a mock provider. Real-provider checks are paid, separately gated test processes documented in [`docs/validation.md`](docs/validation.md).

### Desktop release with local inference

Run `just bundle` on the target architecture. Apple Silicon uses the Nix shell. Intel Macs and Linux use the native Rust toolchain, Dioxus CLI 0.7.9, Tailwind CLI 4 and Python 3.12 or later. Build Linux releases on the target distribution with `patchelf` available. The recipe checks for unavailable libraries and dependencies on the build machine's Nix store.

Extract the complete `target/Leo-<platform>-<architecture>.tar.gz` on the destination machine. The macOS bundle is ad-hoc signed. On Linux, the GUI uses WebKitGTK 4.1. The pinned Linux server needs glibc, libstdc++, OpenSSL 3 and OpenMP. GPU offload additionally needs a Vulkan loader and working graphics driver. Upstream built the x86-64 binaries on Ubuntu 22.04 and ARM64 on Ubuntu 24.04.

With Nix, `just app` stages the runtime and launches the desktop app. For a plain Cargo debug build, `just runtime` stages the server on its own. To develop with the native toolchain, including on Intel Macs, run these commands from the repository root.

```sh
python3 scripts/package-runtime.py
tailwindcss -i app/tailwind.css -o app/assets/tailwind.css
dx serve -p app --desktop
```

The packaging recipe verifies the SHA-256 of the upstream archive. Apple Silicon and Intel Macs use the macOS build. Linux x86-64 and ARM64 use the Vulkan build with CPU backends. The app installs the selected model weights separately on first use. Quitting Leo stops its local server. If Leo is force-killed, the OS can leave its `llama-server` process running. [Upstream binaries for llama.cpp v1.1.0](https://github.com/ggml-org/llama.cpp/releases/tag/b12774)
