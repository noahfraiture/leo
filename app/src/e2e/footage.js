// Exercise the production controls and both decoded video elements in the same WKWebView.
async function checkSynchronizedFootage() {
    const slider = await waitFor(() => document.querySelector("[data-transport=timeline]:enabled"), "recording clock");
    const videos = Array.from(document.querySelectorAll("[data-footage-camera] video"));
    if (videos.length !== 2) throw new Error(`Expected two student cameras, found ${videos.length}`);
    const master = document.querySelector("[data-transport=play]");
    const inSession = video => Number(video.dataset.startMs) + video.currentTime * 1000;
    const aligned = (at, tolerance) => videos.every(video =>
        !video.error && video.readyState >= 2 && !video.seeking && Math.abs(inSession(video) - at) < tolerance);
    // Both fixture cameras contain test patterns. A flat placeholder can be nonblack.
    async function checkPictures() {
        for (const video of videos) {
            const cover = video.closest("[data-footage-camera]").querySelector("[data-camera-state]");
            globalThis.leoPlaybackDiagnostics = await waitFor(() => {
                if (!cover.hidden || getComputedStyle(video).visibility !== "visible") return false;
                const decoded = inspectVideoPixels(video);
                const {width, height} = decoded.state.elementRect;
                return width && height && decoded.pixels?.lumaRange > 32 && decoded;
            }, "a visible test pattern on " + video.getAttribute("aria-label"), 6000);
        }
    }
    const middle = Math.floor(Number(slider.max) / 2);
    await input(slider, String(middle));
    try {
        await waitFor(() => aligned(middle, 120), "both angles seek to the same recording timestamp");
    } catch (error) {
        const media = videos.map(v => ({start: v.dataset.startMs, t:v.currentTime, ready:v.readyState, seek:v.seeking, error:v.error?.message}));
        throw new Error(`${error.message} · wanted ${middle}, clock ${slider.value}, angles ${JSON.stringify(media)}`);
    }
    await checkPictures();
    master.click();
    await waitFor(() => videos.every(video => !video.paused && inSession(video) > middle + 100), "both angles playing");
    master.click();
    await waitFor(() => videos.every(video => video.paused) && aligned(slider.valueAsNumber, 120), "both angles paused at the shared playhead");
    const frozen = videos.map(video => video.currentTime);
    await sleep(250);
    if (!videos.every((video, i) => video.currentTime === frozen[i])) throw new Error("One camera advanced while paused");
    // A missing asset must be recoverable at the same playhead without reloading a healthy angle.
    let healthyReloaded = false;
    videos[0].addEventListener("emptied", () => { healthyReloaded = true; }, {once: true});
    videos[1].src = "/leo-media/fixture-unavailable";
    videos[1].load();
    const retry = await waitFor(() => document.querySelector("[data-transport=retry]:enabled:not([hidden])"), "retry unavailable camera");
    retry.click();
    await waitFor(() => retry.hidden && aligned(slider.valueAsNumber, 120), "recovered camera rejoins the shared clock");
    if (healthyReloaded) throw new Error("Retry reloaded a healthy camera");
    await checkPictures();
}
