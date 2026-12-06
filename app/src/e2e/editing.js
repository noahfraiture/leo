// Exercise scenarios share the native driver helpers and disposable filesystem.
const prepareAndReviewExercise = async () => {
    await openExercises();
    await waitFor(() => document.getElementById("exercise-name")?.value === "Prepare a sample", "seeded exercise");
    await input(document.querySelector('article[data-reference-id] input'), "The yellow sample box.");
    button("Add checkpoint").click();
    await waitFor(() => document.getElementById("checkpoint-rule")?.value === "", "new checkpoint");
    await input(document.getElementById("checkpoint-name"), "Close case");
    await input(document.getElementById("checkpoint-rule"), "Close the case.");
    const selectCheckpoint = async (name, rule) => {
        const row = await waitFor(() => Array.from(document.querySelectorAll("[data-checkpoint]"))
            .find(el => el.querySelector("b")?.textContent === name), "checkpoint "+name);
        row.click();
        await waitFor(() => document.getElementById("checkpoint-name")?.value === name
            && document.getElementById("checkpoint-rule")?.value === rule, "restored fields for "+name);
    };
    const video = await waitFor(() => {
        const candidate = document.querySelector('video[aria-label="Instructor demonstration"]');
        return candidate?.readyState >= 1 ? candidate : null;
    }, "demonstration metadata");
    const references = () => document.querySelector('section[aria-label="Sequence clips"]');
    enabled("checkpoint-select-clip").click();
    await waitFor(() => document.activeElement?.id === "exercise-demonstration-panel", "checkpoint action reaching the clip selector");
    button("Set start here").click();
    await waitFor(() => document.body.innerText.includes("0:00.000 – …"), "pending mark on second checkpoint");
    await selectCheckpoint("Place the sample", "Place the sample in the marked case.");
    await waitFor(() => document.body.innerText.includes("… – …"), "fresh clip marks on first checkpoint");
    await selectCheckpoint("Close case", "Close the case.");
    for (const [time, mark] of [[0.5, "Set start here"], [1.5, "Set end here"]]) {
        video.currentTime = time;
        await waitFor(() => !video.seeking && Math.abs(video.currentTime - time) < 0.06, "demonstration seek");
        button(mark).click();
        await waitFor(() => document.body.innerText.includes(time === 0.5 ? "0:00.500" : "0:01.500"), "displayed clip boundary");
    }
    button("Attach clip").click();
    const play = await waitFor(() => references().querySelector("button[aria-controls]"), "attached clip on selected checkpoint");
    const action = () => play.querySelector("[data-clip-action]").textContent;
    const playClip = () => new Promise(resolve => {
        video.addEventListener("play", () => resolve(video.currentTime), {once: true});
        play.click();
    });
    const waitForPlayback = (condition, description) => waitFor(() => {
        if (condition()) return true;
        // WebKit can pause a playing video when another window covers the desktop test.
        // Resume an interruption before the clip end. A stop at its boundary must remain observable.
        if (document.hidden && video.paused && video.currentTime < 1.5) void video.play();
        return false;
    }, description);
    if (await playClip() >= 1.4 || action() !== "Pause") throw new Error("The example did not play from its start");
    play.click();
    await waitFor(() => video.paused && action() === "Resume", "pause example with the same button");
    video.currentTime = 1;
    await waitFor(() => !video.seeking && video.currentTime === 1, "scrub to the middle of the paused clip");
    await sleep(250);
    if (!video.paused || video.currentTime !== 1) throw new Error("Paused example kept playing");
    if (await playClip() < 0.95) throw new Error("Resuming the example rewound it");
    video.pause();
    await waitFor(() => action() === "Resume", "native pause reflected on the clip button");
    await video.play();
    await waitForPlayback(() => video.paused && action() === "Play" && Math.abs(video.currentTime - 1.5) < 0.06,
        "native resume still stops at the clip boundary");
    if (await playClip() >= 1.4) throw new Error("Replaying the example did not return to its start");
    video.pause();
    video.currentTime = 3;
    await waitFor(() => !video.seeking && video.paused && Math.abs(video.currentTime - 3) < 0.06,
        "scrubbing outside a paused preview to mark a new clip");
    button("Set start here").click();
    await waitFor(() => document.body.innerText.includes("0:03.000 – …"), "new mark outside the previous clip");
    await playClip();
    video.pause();
    await selectCheckpoint("Place the sample", "Place the sample in the marked case.");
    await video.play();
    await waitForPlayback(() => video.currentTime > 1.65, "the full demonstration runs past the deselected clip");
    video.pause();
    (await waitFor(() => enabled("exercise-check-ambiguity"), "ambiguity check")).click();
    const first = await waitFor(() => Array.from(document.querySelectorAll("[data-checkpoint]")).find(el => el.innerText.includes("Clarification")), "checkpoint with a question");
    first.click();
    const answer = await waitFor(() => document.querySelector('section[aria-label="Clarification"] textarea'), "checkpoint clarification");
    await input(answer, "Yes, pauses are allowed.");
    (await waitFor(() => enabled("exercise-publish"), "can publish complete exercise")).click();
    await waitFor(() => document.body.innerText.includes("Exercise ready for analysis."), "published revision");
    const revision = document.querySelector("footer [role=status] span")?.textContent;
    if (!/^Published revision \d+$/.test(revision ?? "")) throw new Error("Missing published revision in the footer");
    button("Remove video").click();
    await waitFor(() => button("Remove video and clips"), "range removal confirmation");
    button("Cancel").click();
    await waitFor(() => !button("Remove video and clips") && video.isConnected, "preserved video");
    button("Remove video").click();
    (await waitFor(() => button("Remove video and clips"), "confirmed range removal")).click();
    await waitFor(() => !video.isConnected, "removed draft video");
    const chooser = references()?.querySelector('input[type="file"]');
    if (chooser?.id !== "checkpoint-video-upload" || chooser.disabled) {
        throw new Error("The selected checkpoint must offer a file chooser for its first clip");
    }
    (await waitFor(() => enabled("exercise-save-draft"), "save video-free draft")).click();
    await waitFor(() => document.body.innerText.includes("Draft saved."), "saved without video");
    if (document.querySelector("footer [role=status] span")?.textContent !== revision) {
        throw new Error("Saving a draft changed its published revision label");
    }
    enabled("exercise-open-recordings").click();
    await waitFor(() => document.getElementById("session-refresh"), "recordings after exercise preparation");
    return "ok\nPublished captioned image, cut clip and instructor answer, then detached the draft video.";
};

const recoverExerciseLibrary = async () => {
    await openExercises();
    const choose = async (name) => {
        const option = await waitFor(() => Array.from(document.getElementById("exercise-selector")?.options ?? [])
            .find((option) => option.textContent === name), "saved exercise "+name);
        const select = document.getElementById("exercise-selector");
        select.value = option.value;
        select.dispatchEvent(new Event("change", { bubbles: true }));
        await waitFor(() => document.getElementById("exercise-name")?.value === name, "selected "+name);
        document.getElementById("exercise-name").closest("details").open = true;
    };
    await choose("Healthy saved configuration");
    await waitFor(() => document.body.innerText.includes("Configurations needing repair"), "damaged folder warning");
    await input(document.getElementById("exercise-name"), "Healthy configuration updated");
    await input(document.getElementById("checkpoint-rule"), "Use the yellow case.");
    (await waitFor(() => enabled("exercise-publish"), "healthy publication writable")).click();
    await waitFor(() => document.body.innerText.includes("Exercise ready for analysis."), "healthy publication");
    await choose("Publication needs repair");
    await waitFor(() => document.getElementById("checkpoint-rule")?.value === "Place the item in the case", "other exercise's requirement");
    await input(document.getElementById("checkpoint-rule"), "Use the blue case.");
    await input(document.getElementById("exercise-name"), "Publication draft remains editable");
    await waitFor(() => document.body.innerText.includes("Unsaved changes."), "edit to damaged publication's draft");
    if (!document.body.innerText.includes("Saved publications could not load")) {
        throw new Error("Editing hid the publication storage warning");
    }
    await choose("Healthy configuration updated");
    await waitFor(() => document.getElementById("checkpoint-rule")?.value === "Use the yellow case.", "published exercise's own requirement");
    await choose("Publication draft remains editable");
    await waitFor(() => document.getElementById("checkpoint-rule")?.value === "Use the blue case.", "other exercise's unsaved edit");
    return "ok\nHealthy exercise updated independently of damaged publications.";
};
