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
    }
    clickCenter(master);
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

// The local provider cites the start of the second checkpoint. Real findings may have no such clip.
async function checkCitedClip(review) {
    const slider = await waitFor(() => review.querySelector("[data-transport=timeline]:enabled"), "checkpoint player");
    const clip = review.querySelector("[data-clip-end-ms]");
    if (!clip || Number(clip.dataset.clipEndMs) >= Number(slider.max)) return false;
    const start = Number(clip.dataset.clipStartMs), end = Number(clip.dataset.clipEndMs);
    const play = review.querySelector("[data-transport=play]");
    const videos = Array.from(review.querySelectorAll("[data-footage-camera] video"));
    if (videos.length !== 2) throw new Error("Expected both recorded cameras in the cited clip");
    const recordingTime = video => Number(video.dataset.startMs) + video.currentTime * 1000;
    clip.click();
    await waitFor(() => play.value === "Pause" && videos.every(v => !v.paused), "cited clip playing on both cameras");
    await waitFor(() => slider.valueAsNumber === end && play.value === "Continue watching"
        && videos.every(v => v.paused && !v.seeking && Math.abs(recordingTime(v) - end) < 120),
        "both cameras paused at the cited clip end");
    review.querySelector("[data-transport=pin]").click();
    const pinned = await waitFor(() => enabled("review-moment"), "pin on the last moment of the clip");
    play.click();
    await waitFor(() => slider.valueAsNumber > end && videos.every(v => !v.paused), "continued playback beyond the clip");
    pinned.click();
    await waitFor(() => slider.valueAsNumber === end - 1 && videos.every(v => v.paused),
        "return to the displayed moment inside the clip");
    button("Remove timestamp").click();
    await waitFor(() => !document.getElementById("review-moment"), "clear the test pin");
    clip.click();
    await waitFor(() => slider.valueAsNumber < end && videos.every(v => !v.paused && recordingTime(v) >= start && recordingTime(v) < end),
        "both cameras replay the same cited clip");
    play.click();
    return true;
}
