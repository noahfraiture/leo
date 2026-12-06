const [id, startMs, endMs] = await dioxus.recv();
const button = document.getElementById(id);
const video = button && document.getElementById(button.getAttribute("aria-controls"));
if (!video) return;

const previous = video.leoClipPreview;
if (previous?.button === button) {
    previous.toggle();
    return;
}
previous?.release();
video.scrollIntoView({block: "nearest"});

const action = button.querySelector("[data-clip-action]");
const start = startMs / 1000, end = endMs / 1000;
const listeners = new AbortController();
const options = {signal: listeners.signal};
let firstPlay = true, waitingForMetadata = false;

function release() {
    listeners.abort();
    delete video.leoClipPreview;
    action.textContent = "Play";
}
function play() {
    if (!button.isConnected || !video.isConnected) {
        release();
        return;
    }
    action.textContent = "Pause";
    waitingForMetadata = video.readyState < 1;
    if (waitingForMetadata) return;
    if (firstPlay || video.currentTime < start || video.currentTime >= end) {
        video.currentTime = start;
    }
    firstPlay = false;
    video.play().catch(error => {
        if (!listeners.signal.aborted && error.name !== "AbortError") release();
    });
}
function toggle() {
    if (video.paused && !waitingForMetadata) {
        play();
    } else {
        waitingForMetadata = false;
        video.pause();
        action.textContent = "Resume";
    }
}
video.leoClipPreview = {button, toggle, release};
video.addEventListener("loadedmetadata", () => { if (waitingForMetadata) play(); }, options);
// The native controls and the clip button share the same position and end boundary.
video.addEventListener("play", () => { if (!video.paused) action.textContent = "Pause"; }, options);
video.addEventListener("pause", () => { if (video.paused) action.textContent = "Resume"; }, options);
video.addEventListener("seeking", () => {
    if (video.currentTime < start || video.currentTime > end) release();
}, options);
video.addEventListener("timeupdate", () => {
    // The full demonstration remains mounted when the editor switches or removes a checkpoint.
    if (!button.isConnected) {
        release();
        return;
    }
    if (video.seeking || video.currentTime < end) return;
    release();
    video.pause();
    video.currentTime = end;
}, options);
video.addEventListener("ended", release, options);
play();
