const [id, startMs, endMs] = await dioxus.recv();
const video = document.getElementById(id);
if (!video) return;

// Only the latest preview owns the shared video. Manual playback immediately takes it back.
video.leoClipPreview?.abort();
const preview = new AbortController();
video.leoClipPreview = preview;
const options = { signal: preview.signal };
const start = startMs / 1000;
const end = endMs / 1000;

function play() {
    if (!video.isConnected) return;
    video.currentTime = start;
    video.play().catch(() => preview.abort());
}
video.addEventListener("pause", () => {
    if (video.paused) preview.abort();
}, options);
video.addEventListener("seeking", () => {
    if (video.currentTime < start || video.currentTime > end) preview.abort();
}, options);
video.addEventListener("timeupdate", () => {
    if (video.paused || video.seeking || video.currentTime < end) return;
    preview.abort();
    video.pause();
    video.currentTime = end;
}, options);
if (video.readyState >= 1) play();
else video.addEventListener("loadedmetadata", play, { ...options, once: true });
