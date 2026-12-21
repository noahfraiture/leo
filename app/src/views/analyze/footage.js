// One clock owns navigation. Media elements play only the part of a camera segment that covers it.
const config = await dioxus.recv();
const root = document.getElementById(config.id);
if (!root || !root.querySelector("[data-transport=play]")) return;

const control = name => root.querySelector(`[data-transport=${name}]`);
const timeline = control("timeline"), clock = control("clock"), play = control("play");
const retry = control("retry");
const cameras = Array.from(root.querySelectorAll("[data-footage-camera]"), node => ({
    id: Number(node.dataset.footageCamera),
    surface: node.querySelector("[data-footage-surface]"),
    video: node.querySelector("video"),
    status: node.querySelector("[data-camera-state]"),
    clip: null, playError: "", starting: false,
}));
const windows = new Map();
const allCameras = cameras.map(camera => camera.id);
let failedCameras = [], activeWindow = 0;
let loading = null, time = config.startMs, playing = false, advancing = false;
let clipEnd = config.clipEndMs;
let last = performance.now(), timer = null, disposed = false;
const lifetime = new AbortController();
function listen(node, type, fn) {
    node.addEventListener(type, fn, {signal: lifetime.signal});
}
function timestamp(ms) {
    const s = Math.floor(ms / 1000);
    return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0") + "." + String(Math.floor(ms % 1000)).padStart(3, "0");
}
function wake() {
    if (!disposed && timer === null) timer = setTimeout(update, 0);
}
function requestWindow(start, retryCameras) {
    // Only one conversion at a time per player. Rapid scrubbing coalesces onto the latest position.
    if (loading === null && (retryCameras || !windows.has(start))) {
        loading = {startMs: start, cameras: retryCameras || allCameras};
        dioxus.send({window: loading});
    }
}
function status(camera, message) {
    if (camera.status.textContent !== message) camera.status.textContent = message;
    camera.status.hidden = !message;
}
function setClip(camera, clip) {
    if (camera.clip === clip) return;
    camera.clip = clip;
    camera.playError = "";
    const video = camera.video;
    video.pause();
    if (clip) {
        video.dataset.startMs = clip.startMs;
        video.src = clip.url;
    } else {
        delete video.dataset.startMs;
        video.removeAttribute("src");
    }
    video.load();
}
// Align this element to recording time. A gap or an unavailable angle does not stall other cameras.
function align(camera, window, position) {
    const track = window?.[camera.id];
    const clip = track?.clips?.find(item => item.startMs <= position && position < item.endMs) ?? null;
    setClip(camera, clip);
    const video = camera.video;
    if (!clip) {
        status(camera, track?.error || (window ? "No footage at this moment" : "Loading footage…"));
        return {waiting: !window, playable: false, failed: !!track?.error};
    }
    if (video.error || camera.playError) {
        status(camera, camera.playError || "This camera clip could not be decoded.");
        return {waiting: false, playable: false, failed: true};
    }
    const target = (position - clip.startMs) / 1000;
    if (Number.isFinite(video.duration) && target >= video.duration) {
        status(camera, "No footage at this moment");
        return {waiting: false, playable: false};
    }
    const tolerance = playing && advancing ? 0.12 : 0.005;
    if (video.readyState >= 1 && !video.seeking && Math.abs(video.currentTime - target) > tolerance) {
        video.currentTime = target;
    }
    const waiting = video.readyState < 2 || video.seeking;
    status(camera, waiting ? "Loading footage…" : "");
    return {waiting, playable: true};
}
// The clock stops at the exclusive end. The displayed frame and its pin stay inside the clip.
function displayedPosition() {
    const end = clipEnd ?? config.durationMs;
    return Math.min(time, Math.max(0, end - 1));
}
function update() {
    if (timer !== null) clearTimeout(timer);
    timer = null;
    if (disposed || !root.isConnected) return;
    const now = performance.now();
    const end = clipEnd ?? config.durationMs;
    if (advancing) time = Math.min(end, time + now - last);
    last = now;
    if (time >= end) playing = false;
    const position = displayedPosition();
    const start = Math.floor(position / config.windowMs) * config.windowMs;
    requestWindow(start);
    const window = windows.get(start);
    const states = cameras.map(camera => align(camera, window, position));
    activeWindow = start;
    failedCameras = allCameras.filter((id, i) => states[i].failed);
    advancing = playing && !states.some(state => state.waiting);
    cameras.forEach((camera, i) => {
        const video = camera.video;
        if (!advancing || !states[i].playable) {
            if (!video.paused) video.pause();
        } else if (video.paused && !camera.starting) {
            const clip = camera.clip;
            camera.starting = true;
            video.play().catch(error => {
                if (camera.clip === clip && error.name !== "AbortError") camera.playError = "Playback failed for this camera.";
            }).finally(() => { camera.starting = false; wake(); });
        }
    });
    if (advancing && start + config.windowMs < end && time > start + config.windowMs - 5000) {
        requestWindow(start + config.windowMs);
    }
    timeline.value = String(Math.round(time));
    clock.value = timestamp(time) + " / " + timestamp(config.durationMs);
    // Preserve native button presses between clock ticks.
    const label = playing ? "Pause" : time === clipEnd && time < config.durationMs ? "Continue watching" : "Play";
    if (play.value !== label) play.value = label;
    retry.hidden = failedCameras.length === 0;
    retry.disabled = loading !== null;
    if (playing) timer = setTimeout(update, 32);
}
function seek(ms, end = null) {
    clipEnd = end;
    playing = end !== null;
    advancing = false;
    time = Math.max(0, Math.min(config.durationMs, ms));
    update();
}
function toggle() {
    if (time === clipEnd) clipEnd = null;
    if (time >= config.durationMs) time = 0;
    playing = !playing;
    update();
}
listen(play, "click", toggle);
listen(retry, "click", () => {
    if (failedCameras.length) requestWindow(activeWindow, failedCameras);
    update();
});
listen(timeline, "input", () => seek(Number(timeline.value)));
listen(control("pin"), "click", event => {
    // The Rust handler may have re-rendered with a newer review by the time this arrives.
    const basis = event.currentTarget.dataset.reviewBasis;
    if (!basis) return;
    playing = false;
    update();
    dioxus.send({pin: {ms: Math.round(displayedPosition()), basis}});
});
for (const camera of cameras) {
    // A loading or unavailable-camera message can cover the video while the transport is running.
    listen(camera.surface, "click", toggle);
    for (const event of ["loadedmetadata", "loadeddata", "canplay", "seeked", "error"]) {
        listen(camera.video, event, wake);
    }
}
try {
    // The Rust view is mounted before its WebKit channel arrives. Expose working controls together.
    for (const input of [play, timeline, control("pin")]) input.disabled = false;
    update();
    while (root.isConnected) {
        const command = await dioxus.recv();
        if (!command) break;
        if (command.playClip) {
            seek(command.playClip.start, command.playClip.end);
        } else if (command.seek !== undefined) {
            seek(command.seek);
        } else if (command.startMs === loading?.startMs) {
            // A retry replaces only failed angles. The other videos keep their decoded frames.
            const angles = windows.get(command.startMs) || {};
            if (command.error) {
                for (const id of loading.cameras) angles[id] = {error: command.error};
            } else {
                Object.assign(angles, command.angles);
            }
            windows.set(command.startMs, angles);
            loading = null;
            update();
        }
    }
} finally {
    disposed = true;
    clearTimeout(timer);
    lifetime.abort();
    for (const camera of cameras) camera.video.pause();
}
