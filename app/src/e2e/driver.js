const [scenario, stylesheet, hasNativeMouse] = await dioxus.recv();
const style = document.createElement("style");
style.textContent = stylesheet;
document.head.append(style);
const sleep = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds));

const waitFor = async (predicate, description, timeout = 30000) => {
    const started = performance.now();
    while (performance.now() - started < timeout) {
        const value = predicate();
        if (value) return value;
        await sleep(100);
    }
    const body = document.body?.innerText?.slice(0, 4000) ?? "document body unavailable";
    throw new Error(`Timed out waiting for ${description}. Body: ${body}`);
};

const button = (label) => Array.from(document.querySelectorAll("button"))
    .find((candidate) => candidate.textContent.trim() === label && !candidate.disabled);

const enabled = (id) => {
    const element = document.getElementById(id);
    return element && !element.disabled ? element : null;
};

// Exercise the hit target at the given location, including any overlay above it.
const clickCenter = (element) => {
    element.scrollIntoView({block: "center"});
    const bounds = element.getBoundingClientRect();
    const point = [bounds.left + bounds.width / 2, bounds.top + bounds.height / 2];
    if (hasNativeMouse) {
        dioxus.send("click-at");
        dioxus.send(point);
    } else {
        document.elementFromPoint(...point).click();
    }
};

const input = async (element, value) => {
    const setter = Object.getOwnPropertyDescriptor(
        Object.getPrototypeOf(element),
        "value",
    ).set;
    setter.call(element, value);
    element.dispatchEvent(new Event("input", { bubbles: true }));
    await sleep(100);
};

const waitForLivePreviews = () => waitFor(() => ["camera-0-video", "camera-1-video"].every((id) => {
    const video = document.getElementById(id);
    const tracks = video?.srcObject?.getVideoTracks?.() ?? [];
    return video && video.videoWidth > 0 && tracks.some((track) => track.readyState === "live");
}), "two live previews", 45000);

const startSession = async () => {
    (await waitFor(() => button("Start session"), "Start session button")).click();
    await waitFor(() => document.body.innerText.includes("Session active"), "active session", 45000);
    await waitFor(
        () => document.querySelectorAll('[aria-label$="recorder status: Recording"]').length === 2,
        "two recording statuses",
    );
};

const stopSession = async () => {
    (await waitFor(() => button("Stop session"), "Stop session button")).click();
    await waitFor(() => document.body.innerText.includes("Session idle"), "idle session", 45000);
};

const openPage = async (label, readyId) => {
    const link = await waitFor(() => Array.from(document.querySelectorAll('nav[aria-label="Primary navigation"] a'))
        .find((candidate) => candidate.textContent.trim() === label), label + " navigation");
    link.click();
    await waitFor(() => document.getElementById(readyId), label + " page");
    await waitFor(() => currentSection() === label, label + " marked current in navigation");
};
const currentSection = () => {
    const active = document.querySelectorAll('nav[aria-label="Primary navigation"] a[aria-current]');
    return active.length === 1 && active[0].textContent.trim();
};
const openExercises = () => openPage("Exercises", "exercise-selector");
const openRecordings = () => openPage("Recordings", "completed-sessions-title");
const openSettings = () => openPage("Settings", "application-settings-title");

const configureExercise = async (twoCriteria = false) => {
    await openExercises();
    (await waitFor(() => enabled("exercise-create"), "create exercise")).click();
    await input(await waitFor(() => document.getElementById("exercise-name"), "exercise name"), "Operator workflow test");
    const requirements = ["Keep movement controlled. Pauses are allowed."];
    if (twoCriteria) requirements.push("Keep the work area visible");
    for (const requirement of requirements) {
        enabled("checkpoint-add").click();
        const field = await waitFor(() => {
            const field = document.getElementById("checkpoint-rule");
            return field?.value === "" && field;
        }, "selected blank checkpoint");
        await input(field, requirement);
    }
    document.querySelector("[data-checkpoint]").click();
    document.getElementById("exercise-context").closest("details").open = true;
    await input(document.getElementById("exercise-context"), "Indoor workbench with the operator visible from two cameras.");
    const order = document.getElementById("exercise-order");
    order.value = "explicit"; order.dispatchEvent(new Event("change", { bubbles: true }));
    (await waitFor(() => enabled("exercise-check-ambiguity"), "ambiguity check")).click();
    await input(await waitFor(() => document.querySelector('section[aria-label="Clarification"] textarea'), "optional question on the checkpoint"), "Pauses are allowed.");
    (await waitFor(() => enabled("exercise-publish"), "save exercise")).click();
    await waitFor(() => document.body.innerText.includes("Exercise ready for analysis."), "published exercise");
};

const recordingRow = () => document.querySelector('a[aria-label^="Session "]');

const refreshRecordings = async () => {
    const refresh = await waitFor(() => enabled("session-refresh"), "recording list refresh");
    const previous = refresh.dataset.refreshCompleted;
    refresh.click();
    await waitFor(() => {
        const current = enabled("session-refresh");
        return current && current.dataset.refreshCompleted !== previous;
    }, "completed recording list refresh");
    if (document.body.innerText.includes("Session list could not be refreshed")) {
        throw new Error("Recording list refresh failed");
    }
};

const beginAnalysis = async () => {
    await openRecordings();
    await refreshRecordings();
    (await waitFor(recordingRow, "completed recording in the inbox")).click();
    const launch = await waitFor(() => enabled("analysis-start") || enabled("analysis-new"), "analysis launch for the recording");
    if (currentSection() !== "Recordings") throw new Error("Recording detail lost its navigation section");
    if (launch.id === "analysis-new") launch.click();
    (await waitFor(() => enabled("analysis-start"), "start analysis for the selected recording")).click();
};

const checkpointRows = () => Array.from(document.querySelectorAll("button[data-assessment-criterion]"));
const checkpointReview = () => document.querySelector('section[aria-label="Checkpoint review"]');

const waitForCompletedAnalysis = async () => {
    await waitFor(() => checkpointReview() && checkpointRows().length, "ready checkpoint review", 120000);
    const progress = document.querySelector('section[aria-label="Analysis run progress"]');
    if (!progress?.closest("details:not([open])") || enabled("analysis-resume")) {
        throw new Error("The ready run did not collapse its processing details");
    }
};

const pinPlaybackMoment = async () => {
    await checkSynchronizedFootage();
    const timeline = document.querySelector('[data-transport="timeline"]');
    const pinnedMs = timeline.valueAsNumber;
    if (!(pinnedMs > 0 && pinnedMs < Number(timeline.max))) {
        throw new Error(`Expected a paused moment inside the recording, got ${pinnedMs} ms`);
    }
    document.querySelector('[data-transport="pin"]').click();
    const moment = await waitFor(() => enabled("review-moment"), "pinned review moment");
    await input(timeline, String(Math.floor(pinnedMs / 2)));
    if (timeline.valueAsNumber === pinnedMs) throw new Error("The shared playhead did not move away from the pin");
    moment.click();
    await waitFor(() => timeline.valueAsNumber === pinnedMs, "seek back to the pinned recording time");
    return pinnedMs;
};

const openOverallAssessment = async () => {
    const details = await waitFor(() => document.querySelector("details#overall-assessment"), "overall assessment");
    if (!details.open) details.querySelector("summary").click();
    return waitFor(() => enabled("student-outcome"), "overall decision");
};

const reviewCheckpoints = async () => {
    const rows = checkpointRows();
    if (rows.length !== 2 || rows[0].getAttribute("aria-pressed") !== "true") {
        throw new Error("Expected two checkpoints with the first selected");
    }
    const findings = checkpointReview().querySelectorAll('section[aria-label="Model finding"]');
    if (findings.length !== 1 || document.getElementById("analysis-recheck")) {
        throw new Error("Expected one model finding for the selected checkpoint");
    }
    const modelReason = findings[0].querySelector("p").textContent;
    const pinnedMs = await pinPlaybackMoment();
    checkpointReview().querySelector('[data-judgment="unmet"]').click();
    const comment = await typeAcrossDelayedRender(document.getElementById("correction-reason"), "Gap");
    if (comment !== "Gap") throw new Error(`Checkpoint typing changed to ${comment}`);
    (await waitFor(() => enabled("analysis-save-review"), "save first checkpoint")).click();
    await waitFor(() => checkpointReview()?.innerText.includes("Checkpoint 2 of 2"), "advance to the next unreviewed checkpoint");
    const selected = checkpointRows()[1].getAttribute("aria-pressed");
    const nextComment = document.getElementById("correction-reason").value;
    const nextPin = document.getElementById("review-moment")?.textContent;
    if (selected !== "true" || nextComment || nextPin) {
        throw new Error(`Second checkpoint opened with selected=${selected}, comment=${JSON.stringify(nextComment)}, pin=${nextPin ?? "none"}`);
    }
    const playedCitedClip = await checkCitedClip(checkpointReview());
    checkpointReview().querySelector('[data-judgment="unknown"]').click();
    (await waitFor(() => enabled("analysis-save-review"), "save a judgment without a comment or timestamp")).click();
    const summary = await waitFor(() => {
        const section = document.querySelector('section[aria-label="Review summary"]');
        return section?.innerText.includes("2 of 2 reviewed") && section;
    }, "both checkpoints reviewed without an overall assessment");
    if (summary.querySelector("details").open || summary.innerText.includes("Overall decision:")) {
        throw new Error("Completing the checkpoints unexpectedly filled the optional overall decision");
    }
    const outcome = await openOverallAssessment();
    outcome.value = "practice";
    outcome.dispatchEvent(new Event("change", { bubbles: true }));
    await input(document.getElementById("student-note"), "Repeat the second step.");
    (await waitFor(() => enabled("student-save"), "save overall decision")).click();
    await waitFor(() => summary.innerText.includes("Overall decision:") && document.getElementById("student-save")?.disabled,
        "saved overall decision");
    return { pinnedMs, modelReason, playedCitedClip };
};

const verifyRunHistory = async (reviewedRun) => {
    (await waitFor(() => enabled("analysis-new"), "new analysis for the same recording")).click();
    (await waitFor(() => enabled("analysis-start"), "start second analysis")).click();
    await waitFor(() => {
        const current = document.getElementById("analysis-run-history")?.value;
        return current && current !== reviewedRun && checkpointReview();
    }, "second run's checkpoint review", 120000);
    const history = document.getElementById("analysis-run-history");
    const freshRun = history.value;
    if (history.options.length !== 2 || !Array.from(history.options).some((option) => option.value === reviewedRun)) {
        throw new Error("Run history lost the earlier analysis");
    }
    if (!document.getElementById("student-outcome")?.disabled || !document.getElementById("student-note")?.disabled) {
        throw new Error("Overall edits must wait until the checkpoints have been reviewed");
    }
    if (!document.querySelector('section[aria-label="Review summary"]').innerText.includes("0 of 2 reviewed")
        || document.getElementById("correction-reason").value || document.getElementById("review-moment")
        || document.getElementById("student-note").value) {
        throw new Error("The new run inherited review details from the first run");
    }

    (await waitFor(() => enabled("analysis-back"), "back to Recordings")).click();
    await waitFor(() => currentSection() === "Recordings", "Recordings stays current after returning to the list");
    (await waitFor(() => {
        const row = recordingRow();
        return row?.getAttribute("aria-label").includes("Ready for review") && row;
    }, "recording with a completed run")).click();
    const picker = await waitFor(() => enabled("analysis-run-history"), "past runs for the reopened recording");
    picker.value = reviewedRun;
    picker.dispatchEvent(new Event("change", { bubbles: true }));
    await waitForCompletedAnalysis();
    await waitFor(() => document.querySelector('section[aria-label="Review summary"]')?.innerText.includes("2 of 2 reviewed"),
        "reviewed historical run");
    checkpointRows()[0].click();
    await waitFor(() => checkpointReview()?.querySelector('[data-judgment="unmet"][aria-pressed="true"]')
        && document.getElementById("correction-reason")?.value === "Gap"
        && enabled("review-moment"), "historical checkpoint comment and pinned moment");
    const outcome = await openOverallAssessment();
    await waitFor(() => outcome.value === "practice" && document.getElementById("student-note")?.value === "Repeat the second step.",
        "historical overall decision and note");
    return freshRun;
};

const completeAnalysis = async () => {
    await waitForLivePreviews();
    const reader = document.querySelector('script[src$="/reader.js"]');
    const publicPreview = await fetch(new URL("camera-0/whep", reader.src), {
        method: "POST",
        credentials: "omit",
        headers: { "Content-Type": "application/sdp" },
        body: "v=0\r\n",
    });
    if (publicPreview.status !== 401) {
        throw new Error(`Unauthenticated preview request was not rejected: ${publicPreview.status}`);
    }

    const first = document.getElementById("camera-0-video");
    const second = document.getElementById("camera-1-video");
    const zoomOnSecond = () => document.querySelector('button[aria-label="Zoom in on Salon 2"]');
    clickCenter(second);
    await waitFor(zoomOnSecond, "selecting Salon 2 through its live video", 3000);
    await startSession();
    if (!zoomOnSecond()) throw new Error("Starting a session lost the selected camera");
    clickCenter(first.closest("article").querySelector("h2"));
    await waitFor(() => document.querySelector('button[aria-label="Zoom in on Salon 1"]'),
        "selecting Salon 1 through its caption while recording", 3000);
    if (!first.isConnected || !second.isConnected) throw new Error("Camera selection remounted a preview");
    await sleep(4000);
    await openRecordings();
    await refreshRecordings();
    if (recordingRow() || document.body.innerText.includes("Recordings needing repair")) {
        throw new Error("The active recording appeared in the completed recording list");
    }
    Array.from(document.querySelectorAll("a")).find((link) => link.textContent.trim() === "Monitor").click();
    await waitFor(() => document.body.innerText.includes("Session active"), "capture still active after refreshing recordings");
    await stopSession();
    await configureExercise(true);
    await beginAnalysis();
    await waitForCompletedAnalysis();
    const reviewedRun = document.getElementById("analysis-run-history").value;
    const review = await reviewCheckpoints();
    const freshRun = await verifyRunHistory(reviewedRun);
    return "ok\n" + JSON.stringify({ reviewedRun, freshRun, ...review });
};

const recoverAnalysis = async () => {
    await waitForLivePreviews();
    await startSession();
    await sleep(4000);
    await stopSession();
    await configureExercise();
    await beginAnalysis();
    const progressPanel = await waitFor(() => {
        const panel = document.querySelector('section[aria-label="Analysis run progress"]');
        return panel?.innerText.includes("Processing paused") && enabled("analysis-resume") && panel;
    }, "paused analysis with a resume action", 120000);
    const progress = progressPanel.querySelector("progress");
    if (!progress || progress.value <= 0 || progress.value >= progress.max) {
        throw new Error("Paused progress did not show the completed and outstanding requests");
    }
    const completed = progress.value;
    const runId = document.getElementById("analysis-run-history").value;
    progressPanel.querySelector("#analysis-resume").click();
    (await waitFor(() => enabled("analysis-pause"), "Pause analysis during the retry")).click();
    await waitFor(() => enabled("analysis-resume") && progressPanel.innerText.includes("Processing paused"),
        "analysis paused by the instructor");
    await openRecordings();
    (await waitFor(recordingRow, "return to the paused recording")).click();
    const resume = await waitFor(() => enabled("analysis-resume"), "resume on the reopened recording");
    if (document.getElementById("analysis-run-history").value !== runId
        || document.querySelector('section[aria-label="Analysis run progress"] progress')?.value !== completed) {
        throw new Error("Pausing and reopening the recording lost the run or its completed requests");
    }
    resume.click();
    await waitForCompletedAnalysis();
    if (document.getElementById("analysis-run-history").value !== runId) {
        throw new Error("Resuming opened a different analysis run");
    }
    return "ok\n" + JSON.stringify({ runId, completed });
};

const recordWithoutPreview = async () => {
    await waitFor(
        () => Array.from(document.querySelectorAll('[role="alert"]')).find((candidate) => {
            const message = candidate.textContent;
            return message.includes("Live preview is unavailable")
                && message.includes("free the preview ports");
        }),
        "preview failure guidance",
    );
    // A short monitor must still let the operator scroll to a camera below the warning.
    const body = document.getElementById("body");
    const camera = document.querySelector('button[aria-label="Select Salon 2"]');
    body.style.flex = "0 0 200px";
    try {
        camera.scrollIntoView({block: "center", behavior: "instant"});
        const bounds = camera.getBoundingClientRect();
        if (document.elementFromPoint(bounds.left + bounds.width / 2, bounds.top + bounds.height / 2) !== camera) {
            throw new Error("The preview warning made the camera card unreachable in a short window");
        }
    } finally {
        body.style.removeProperty("flex");
        body.scrollTop = 0;
    }
    await startSession();
    (await waitFor(() => button("Exclude from analysis"), "participation control")).click();
    await sleep(2000);
    dioxus.send("inject-metadata-failure");
    await dioxus.recv();
    (await waitFor(() => button("Include in analysis"), "participation control")).click();
    await waitFor(() => document.body.innerText.includes("Participation changes could not be saved"), "metadata write failure");
    const selectCamera = (name) => document.querySelector(`button[aria-label="Select ${name}"]`);
    selectCamera("Salon 2").click();
    const zoomIn = await waitFor(() => document.querySelector('button[aria-label="Zoom in on Salon 2"]:enabled'), "camera zoom after metadata failure");
    zoomIn.click();
    selectCamera("Salon 1").click();
    await waitFor(() => document.querySelector('button[aria-label="Zoom in on Salon 1"]:enabled'), "independent zoom on first camera");
    await sleep(2000); // Capture the tighter framing before reversing the step.
    selectCamera("Salon 2").click();
    (await waitFor(() => document.querySelector('button[aria-label="Zoom out on Salon 2"]:enabled'), "second camera zoom out")).click();
    await sleep(3000);
    if (document.querySelectorAll('[aria-label$="recorder status: Recording"]').length !== 2) {
        throw new Error("Metadata failure interrupted camera recording");
    }
    await stopSession();
    await startSession();
    await sleep(3000);
    await stopSession();
    return "ok\nrecording continued across metadata failure and a second session";
};

// A deliberately opt-in 15-minute capture plus two short restart cycles.
// Analysis is omitted so model inference cannot compete with capture.
const recordingRehearsal = async () => {
    await waitForLivePreviews();
    await startSession();
    const started = Date.now();
    await sleep(30000);
    (await waitFor(() => button("Exclude from analysis"), "participation control")).click();
    await sleep(10000);
    (await waitFor(() => button("Include in analysis"), "participation control")).click();
    await sleep(Math.max(0, 900000 - (Date.now() - started)));
    if (document.querySelectorAll('[aria-label$="recorder status: Recording"]').length !== 2) {
        throw new Error("Both recorders did not remain active through the rehearsal");
    }
    await stopSession();
    for (let cycle = 0; cycle < 2; cycle++) {
        await startSession();
        await sleep(10000);
        await stopSession();
    }
    return "ok\n15-minute recording and two subsequent sessions completed";
};

const presetSettings = async (save) => {
    await openSettings();
    const fast = await waitFor(() => document.getElementById("settings-preset-fast-preview"), "Fast preview preset");
    if (save) {
        await waitFor(() => document.getElementById("settings-preset-standard").checked, "Standard preset selected initially");
        fast.click();
        await waitFor(() => document.body.innerText.includes("Unsaved changes"), "preset selected");
        button("Save settings").click();
        await waitFor(() => document.body.innerText.includes("Settings saved. New work uses Fast preview."), "preset applied");
    }
    await waitFor(() => fast.checked, "saved Fast preview selection");
    return "ok\nFast preview selected";
};

const typeAcrossDelayedRender = async (field, text = "abc") => {
    await input(field, "");
    const value = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(field), "value");
    const delayed = [];
    const interpreter = window.interpreter;
    const apply = interpreter.setAttributeInner;
    // Delay one host render before its equality check, matching a slower native bridge.
    interpreter.setAttributeInner = function(node, property, next, namespace) {
        if (node === field && (property === "value" || property === "initial_value")) {
            delayed.push({ value: next, apply: () => apply.call(this, node, property, next, namespace) });
        } else {
            apply.call(this, node, property, next, namespace);
        }
    };
    const edit = (text) => {
        value.set.call(field, text);
        field.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText" }));
    };
    try {
        edit(text[0]);
        await waitFor(() => delayed.length > 0, "first host input acknowledgement", 5000);
        edit(text.slice(0, 2));
        delayed.shift().apply();
        edit(field.value + text[2]);
        await waitFor(() => delayed.some((update) => update.value.endsWith(text[2])), "final input reached editor state", 5000);
    } finally {
        interpreter.setAttributeInner = apply;
        for (const update of delayed) update.apply();
    }
    return field.value;
};


const settingsText = async () => {
    await openSettings();
    const failures = [];
    const check = async (field, label, text = "abc") => {
        const actual = await typeAcrossDelayedRender(field, text);
        if (actual !== text) failures.push(`${label}: ${actual}`);
        return actual;
    };
    const cameraButton = (id) => Array.from(document.querySelectorAll('section[aria-labelledby="settings-cameras-title"] button'))
        .find((candidate) => candidate.textContent.includes(`Camera ID ${id}`));
    const firstName = await check(await waitFor(() => document.getElementById("camera-1-name"), "first camera name"), "camera name");
    const url = document.getElementById("camera-1-rtsp-url");
    const originalUrl = url.value;
    await check(url, "camera URL");
    await input(url, originalUrl);
    cameraButton(2).click();
    const second = await waitFor(() => {
        const field = document.getElementById("camera-2-name");
        return field?.value === "Salon 2" ? field : null;
    }, "second camera's own name", 5000);
    await input(second, "Second camera retained");
    cameraButton(1).click();
    await waitFor(() => document.getElementById("camera-1-name")?.value === firstName, "first camera's retained edit", 5000);
    await check(document.getElementById("settings-recorder-timeout"), "recorder timeout", "123");
    if (failures.length) throw new Error(`Older renders replaced Settings typing: ${failures.join("; ")}`);
    (await waitFor(() => button("Save settings"), "typed settings ready to save")).click();
    await waitFor(() => document.body.innerText.includes("Settings saved."), "typed settings saved");
    const settingsPage = document.querySelector("main");
    if (settingsPage.scrollHeight > settingsPage.clientHeight) {
        settingsPage.scrollTop = settingsPage.scrollHeight;
        await waitFor(() => settingsPage.scrollTop > 0, "scrolled Settings form");
    }
    await openRecordings();
    await waitFor(() => document.querySelector("main").scrollTop === 0, "Recordings opens at its heading");
    await openSettings();
    await waitFor(() => document.getElementById("camera-1-name")?.value === "abc"
        && document.getElementById("settings-recorder-timeout")?.value === "123", "saved Settings drafts restored after navigation");
    return "ok\nSettings typing survived delayed rendering, camera selection restored its own draft, and edits were saved";
};

const queuedCameraEvents = async () => {
    await openSettings();
    const removedName = await waitFor(() => document.getElementById("camera-1-name"), "first camera selected");
    const remove = button("Remove camera");
    remove.click();
    remove.click();
    const setName = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(removedName), "value").set;
    setName.call(removedName, "Late input for the removed camera");
    removedName.dispatchEvent(new Event("input", { bubbles: true }));
    const remaining = await waitFor(() => {
        const field = document.getElementById("camera-2-name");
        return field?.value === "Salon 2" ? field : null;
    }, "second camera retained after queued removal and input", 5000);
    await input(remaining, "Surviving camera");
    (await waitFor(() => button("Save settings"), "remaining camera ready to save")).click();
    await waitFor(() => document.body.innerText.includes("Settings saved."), "remaining camera saved");
    return "ok\nQueued removal and input affected only the intended camera; the remaining camera stayed editable and saved";
};

await (async () => {
    await verifyPreviewReaderLifecycle(previewReaderProgram);
    if (scenario === "complete-analysis") {
        dioxus.send(await completeAnalysis());
    } else if (scenario === "settings-text") {
        dioxus.send(await settingsText());
    } else if (scenario === "camera-events") {
        dioxus.send(await queuedCameraEvents());
    } else if (scenario === "analysis-recovery") {
        dioxus.send(await recoverAnalysis());
    } else if (scenario === "record-without-preview") {
        dioxus.send(await recordWithoutPreview());
    } else if (scenario === "recording-rehearsal") {
        dioxus.send(await recordingRehearsal());
    } else if (scenario === "save-preset" || scenario === "reload-preset") {
        dioxus.send(await presetSettings(scenario === "save-preset"));
    } else if (scenario === "analyze-existing") {
        await configureExercise();
        await beginAnalysis();
        await waitForCompletedAnalysis();
        dioxus.send("ok\nExisting recording analyzed");
    } else if (scenario === "exercise-recovery") {
        dioxus.send(await recoverExerciseLibrary());
    } else if (scenario === "exercise-preparation") {
        dioxus.send(await prepareAndReviewExercise());
    } else {
        throw new Error(`Unknown desktop E2E scenario: ${scenario}`);
    }
})().catch((error) => {
    dioxus.send(`error: ${error?.message ?? error}\n${error?.stack ?? ""}`);
});
