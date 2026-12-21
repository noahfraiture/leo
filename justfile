prepare-camera-video INPUT OUTPUT:
    ffmpeg -i {{quote(INPUT)}} -map 0:v:0 -an \
      -vf "fps=15,scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:(ow-iw)/2:(oh-ih)/2" \
      -c:v libx264 -preset slow -crf 28 -profile:v baseline -level:v 3.1 \
      -pix_fmt yuv420p -bf 0 -g 15 -keyint_min 15 -sc_threshold 0 -flags +cgop \
      -movflags +faststart {{quote(OUTPUT)}}

camera-1:
    nix develop --command cargo run -p camera --bin camera -- --address 127.0.0.1:8080 --rtsp-address 127.0.0.1:8554 --video camera/fixtures/salon-1.mp4

camera-2:
    nix develop --command cargo run -p camera --bin camera -- --address 127.0.0.1:8081 --rtsp-address 127.0.0.1:8555 --video camera/fixtures/salon-2.mp4

vlc:
    nix develop --command vlc rtsp://127.0.0.1:8554/axis-media/media.amp

# First run opens Settings. Development uses the packaged inference runtime.
app: css runtime
    nix develop --command dx serve -p app --desktop

css:
    nix develop --command tailwindcss -i app/tailwind.css -o app/assets/tailwind.css

# Run all non-ignored tests, including feature-gated safety tests.
test-unit: css
    nix develop --command cargo test --workspace --all-targets --all-features --locked

# Run local media and mock desktop smoke checks.
test-e2e: css
    nix develop --command cargo test -p backend analysis::run::tests::references::frozen_demonstration_keeps_its_checkpoint_and_ordered_model_panels -- --ignored --exact
    nix develop --command cargo test -p backend analysis::run::tests::references::a_sheet_from_another_run_is_rejected_by_scans_and_rechecks -- --ignored --exact
    nix develop --command cargo test -p backend exercise::tests::demonstration_import_accepts_common_containers_and_rejects_a_playlist -- --ignored --exact
    nix develop --command cargo test -p backend analysis::video::extractor::tests::extracts_fixture_frame_as_jpeg -- --ignored --exact
    nix develop --command cargo test -p backend analysis::analyzer::engine::tests::full_local_ffmpeg_and_model_pipeline_uses_the_existing_fixture -- --ignored --exact
    nix develop --command cargo test -p backend analysis::analyzer::engine::tests::full_local_ffmpeg_pipeline_resumes_with_previous_response_and_next_frames -- --ignored --exact
    nix develop --command cargo test -p backend analysis::session::tests::full_local_ffmpeg_and_mock_model_analysis_uses_pre_and_post_gap_segments -- --ignored --exact --nocapture
    nix develop --command cargo test -p camera --test rtsp_stream zoom_changes_only_the_selected_recording -- --ignored --exact
    nix develop --command cargo test -p camera --test rtsp_stream fixture_streams_h264_to_two_readers_and_stops_cleanly -- --ignored --exact
    nix develop --command cargo test -p camera --test rtsp_stream host_recorder_records_playable_mkv -- --ignored --exact --nocapture
    nix develop --command cargo test -p camera --test rtsp_stream host_recorder_starts_with_low_bitrate_video -- --ignored --exact --nocapture
    nix develop --command cargo test -p camera --test rtsp_stream host_recorder_reconnects_into_a_second_segment -- --ignored --exact --nocapture
    nix develop --command cargo test -p app preview::bridge::tests::preview_authentication_rejects_missing_and_stale_passwords -- --ignored --exact --nocapture
    LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 nix develop --command cargo test -p camera --features desktop-e2e --test desktop_e2e desktop_operator_flow_records_two_cameras_and_analyzes -- --ignored --exact --nocapture --test-threads=1
    LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 nix develop --command cargo test -p camera --features desktop-e2e --test desktop_e2e desktop_analysis_resumes_after_transient_provider_failure -- --ignored --exact --nocapture --test-threads=1
    LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 nix develop --command cargo test -p camera --features desktop-e2e --test desktop_e2e desktop_recording_remains_usable_without_preview -- --ignored --exact --nocapture --test-threads=1
    LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 nix develop --command cargo test -p camera --features desktop-e2e --test desktop_e2e library::desktop_exercise_library_keeps_healthy_configurations_available -- --ignored --exact --nocapture --test-threads=1
    LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 nix develop --command cargo test -p camera --features desktop-e2e --test desktop_e2e editing::desktop_preparation_publishes_the_selected_clip_caption_and_answer -- --ignored --exact --nocapture --test-threads=1
    LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 nix develop --command cargo test -p camera --features desktop-e2e --test desktop_e2e settings::desktop_settings_typing_survives_delayed_render_and_camera_selection -- --ignored --exact --nocapture --test-threads=1
    LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 nix develop --command cargo test -p camera --features desktop-e2e --test desktop_e2e settings::desktop_camera_events_keep_the_other_camera_intact -- --ignored --exact --nocapture --test-threads=1
    LEO_E2E_REAL_OPENAI=0 LEO_RUN_PAID_OPENAI_TEST=0 nix develop --command cargo test -p camera --features desktop-e2e --test desktop_e2e settings::desktop_analysis_preset_applies_on_save_and_survives_restart -- --ignored --exact --nocapture --test-threads=1

# Run all three real-OpenAI checks only after explicit caller opt-in.
test-paid:
    @test -z "${OPENAI_BASE_URL+x}" || (echo "unset OPENAI_BASE_URL; desktop paid validation targets OpenAI directly" >&2; exit 1)
    @test "${LEO_RUN_PAID_OPENAI_TEST:-}" = 1 && test "${LEO_E2E_REAL_OPENAI:-}" = 1 && test -n "${OPENAI_API_KEY:-}" && test -n "${ANALYSIS_MODEL:-}" || (echo "set both paid flags, OPENAI_API_KEY, and ANALYSIS_MODEL to run paid tests" >&2; exit 1)
    nix develop --command cargo test -p app --features paid-openai-evaluations openai_evaluations::natural_fixture_exercises_application_checkpoint_flow -- --ignored --exact --nocapture
    nix develop --command cargo test -p app --features paid-openai-evaluations openai_evaluations::controlled_visual_cases -- --ignored --exact --nocapture
    nix develop --command cargo test -p camera --features desktop-e2e --test desktop_e2e desktop_operator_flow_records_two_cameras_and_analyzes -- --ignored --exact --nocapture --test-threads=1

# Stage the published native server for local development. Model weights install in Leo.
runtime:
    nix develop --command python3 scripts/package-runtime.py

# Package the native server and desktop assets together in target/Leo-<platform>-<arch>.tar.gz.
bundle:
    #!/bin/sh
    if [ "$(uname -s)" = Darwin ] && [ "$(uname -m)" = arm64 ]; then
      exec nix develop --command just bundle-native
    fi
    exec just bundle-native

# Also builds on Intel Macs, which have no development shell in the pinned Nixpkgs.
bundle-native:
    tailwindcss -i app/tailwind.css -o app/assets/tailwind.css
    dx build -p app --desktop --release
    python3 scripts/package-runtime.py --bundle
