// Exercise the production controls and both decoded video elements in the same WKWebView.
async function checkSynchronizedFootage() {
    const slider = await waitFor(() => document.querySelector("[data-transport=timeline]:enabled"), "recording clock");
    const videos = Array.from(document.querySelectorAll("[data-footage-camera] video"));
    if (videos.length !== 2) throw new Error(`Expected two student cameras, found ${videos.length}`);
    const master = document.querySelector("[data-transport=play]");
    const clock = document.querySelector("[data-transport=clock]");
    const action = () => master.value || master.textContent;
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
    master.scrollIntoView({block: "center"});
    master.click();
    await waitFor(() => videos.every(video => !video.paused && inSession(video) > middle + 100), "both angles playing");
    const atPress = slider.valueAsNumber;
    let clicked = !hasNativeMouse;
    if (hasNativeMouse) {
        // A DOM click skips the real press and release on a label that is updating during playback.
        master.addEventListener("click", event => { clicked = event.isTrusted; }, {once: true});
        const bounds = master.getBoundingClientRect();
        dioxus.send("click-playback-control");
        dioxus.send([bounds.left + bounds.width / 2, bounds.top + bounds.height / 2]);
    } else {
        master.click();
    }
    await waitFor(() => clicked && action() === "Play" && videos.every(video => video.paused)
        && aligned(slider.valueAsNumber, 120), "both angles paused by the shared button", 2500);
    const heldTime = slider.valueAsNumber, heldClock = clock.value;
    if (heldTime >= Number(slider.max) || heldTime - atPress > 1500) throw new Error("Pause missed the requested moment");
    const frozen = videos.map(video => video.currentTime);
    await sleep(250);
    if (slider.valueAsNumber !== heldTime || clock.value !== heldClock || !videos.every((v, i) => v.currentTime === frozen[i])) {
        throw new Error("The shared clock or a camera advanced while paused");
    }
    // A missing asset must be recoverable at the same playhead without reloading a healthy angle.
    let healthyReloaded = false;
    videos[0].addEventListener("emptied", () => { healthyReloaded = true; }, {once: true});
    videos[1].src = "/leo-media/fixture-unavailable";
    videos[1].load();
    const retry = await waitFor(() => document.querySelector("[data-transport=retry]:enabled:not([hidden])"), "retry unavailable camera");
    // The failed angle's status covers its video. Tapping that surface must still pause the healthy view.
    master.click();
    await waitFor(() => !videos[0].paused, "healthy angle playing");
    const cover = videos[1].closest("[data-footage-camera]").querySelector("[data-camera-state]");
    if (cover.hidden) throw new Error("Missing failed-camera message");
    cover.click();
    await waitFor(() => action() === "Play" && videos.every(v => v.paused), "pause through the covered camera surface");
    retry.click();
    await waitFor(() => retry.hidden && aligned(slider.valueAsNumber, 120), "recovered camera rejoins the shared clock");
    if (healthyReloaded) throw new Error("Retry reloaded a healthy camera");
    await checkPictures();
}
