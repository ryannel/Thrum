// Point at three moving things in a running game in headless Chrome, as a person does with a mouse, and
// read what the tools page beside it shows. `sdk_pick.py person` starts it. It keeps both pages as frames.
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import path from "node:path";
import {spawn} from "node:child_process";

const [tools, play, output, profile] = process.argv.slice(2);
const [WIDTH, HEIGHT] = [960, 540];
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
async function wait(read, label, timeout = 30_000) {
    const end = performance.now() + timeout;
    while (performance.now() < end) {
        const result = await read();
        if (result) return result;
        await sleep(20);
    }
    throw new Error(`Timed out waiting for ${label}`);
}

const log = await fs.open(path.join(output, "chrome.log"), "w");
const chrome = spawn("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", [
    `--user-data-dir=${profile}`, "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check",
    "--headless=new", "--disable-backgrounding-occluded-windows", "--disable-renderer-backgrounding",
    "--disable-background-timer-throttling", "about:blank",
], {stdio: ["ignore", log.fd, log.fd]});

let ws, sequence = 0;
const pending = new Map();
const call = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = ++sequence;
    pending.set(id, {resolve, reject});
    ws.send(JSON.stringify({id, method, params, sessionId}));
});
async function open(url, width, height) {
    const {targetId} = await call("Target.createTarget", {url: "about:blank", newWindow: true});
    const {sessionId} = await call("Target.attachToTarget", {targetId, flatten: true});
    const command = (method, params = {}) => call(method, params, sessionId);
    await command("Emulation.setDeviceMetricsOverride", {width, height, deviceScaleFactor: 1, mobile: false});
    await command("Page.enable");
    await command("Page.navigate", {url});
    const read = async expression => {
        const {result, exceptionDetails} = await command("Runtime.evaluate",
            {expression, awaitPromise: true, returnByValue: true});
        if (exceptionDetails) throw new Error(JSON.stringify(exceptionDetails));
        return result.value;
    };
    return {command, read};
}

// The yard's camera, as `yard.rs` sets it.
const [EYE, TARGET, FOV] = [[0, 2.2, 9], [0, 1, 0], Math.PI / 4];
function seen(point) {
    const way = TARGET.map((value, axis) => value - EYE[axis]), length = Math.hypot(...way);
    const ahead = way.map(value => value / length), up = [0, -ahead[2], ahead[1]];
    const away = point.map((value, axis) => value - EYE[axis]);
    const dot = (a, b) => a.reduce((sum, value, axis) => sum + value * b[axis], 0);
    const scale = HEIGHT / 2 / Math.tan(FOV / 2) / dot(away, ahead);
    return [WIDTH / 2 + away[0] * scale, HEIGHT / 2 - dot(away, up) * scale];
}

try {
    const endpoint = await wait(() => fs.readFile(path.join(profile, "DevToolsActivePort"), "utf8").catch(() => null), "Chrome");
    const [port, address] = endpoint.trim().split("\n");
    ws = new WebSocket(`ws://127.0.0.1:${port}${address}`);
    await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
    ws.onmessage = ({data}) => {
        const {id, result, error} = JSON.parse(data), task = pending.get(id);
        pending.delete(id);
        if (task) error ? task.reject(new Error(error.message)) : task.resolve(result);
    };
    const game = await open(play, WIDTH, HEIGHT);
    await wait(() => game.read("!!window.thrum?.exchangeDev"), "the running game", 180_000);
    const page = await open(tools, 540, 720);
    await wait(() => page.read(`document.querySelectorAll("#prefab option").length > 1`), "the tools page");
    // Headless Chrome draws no pointer, so the film gets one.
    await game.read(`(() => {
        const arrow = document.createElement("div");
        arrow.style.cssText = "position:fixed;left:0;top:0;z-index:9;pointer-events:none;width:0;height:0;" +
            "border-left:13px solid #fff;border-bottom:13px solid transparent;filter:drop-shadow(0 0 2px #000)";
        document.body.append(arrow);
        addEventListener("pointermove", event => {
            arrow.style.transform = "translate(" + event.clientX + "px," + event.clientY + "px)";
        }, true);
    })()`);

    // Where everybody is, from a client of its own.
    const places = new Map();
    let last = 0;
    const poll = async (requests = []) => {
        const response = await fetch(new URL("poll", tools), {method: "POST", headers: {Origin: new URL(tools).origin},
            body: JSON.stringify({client: "pointer", requests})});
        const {events} = await response.json();
        for (const event of events) {
            assert(!event.error, JSON.stringify(event));
            if (event.event === "entity" && event.result) {
                const {x, y, z} = Object.values(event.result.components)[0].position;
                places.set(event.result.entity ?? event.entity, {at: [x, y, z], tick: event.tick});
                last = event.tick;
            }
        }
        return events;
    };
    const entity = async component => {
        const id = 100 + ++sequence;
        let events = await poll([{id, request: "entities", group: {by: "component", name: component}, components: [], limit: 1}]);
        return wait(async () => {
            const found = events.find(event => event.id === id && event.result)?.result[0]?.entity;
            events = found ? events : await poll();
            return found;
        }, component);
    };
    const walker = await entity("Walker"), ball = await entity("Ball"), passer = await entity("Passer");
    let watch = 1;
    for (const id of [walker, ball, passer]) await poll([{id: watch++, request: "watch_entity", entity: id, components: ["Transform3d"]}]);
    await wait(async () => { await poll(); return places.size === 3; }, "where they are");

    const frames = [];
    let filming = true;
    const film = (async () => {
        const start = performance.now();
        while (filming) {
            const shots = await Promise.all([game, page].map(tab =>
                tab.command("Page.captureScreenshot", {format: "jpeg", quality: 85})));
            const name = String(frames.length).padStart(4, "0");
            await Promise.all(shots.map(({data}, side) =>
                fs.writeFile(path.join(output, `frame-${side}-${name}.jpg`), Buffer.from(data, "base64"))));
            frames.push(performance.now() - start);
        }
    })();

    await page.read(`document.querySelector("#point").click()`);
    const picked = [];
    const mouse = (type, [x, y], more = {}) => game.command("Input.dispatchMouseEvent", {type, x, y, ...more});
    let pointer = [40, HEIGHT - 60];
    const card = () => page.read(`document.querySelector("#pointed").hidden ? "" : document.querySelector("#pointed").innerText`);
    // What the tool reads of the person's pointer.
    const reading = async () => {
        const id = 1000 + ++sequence;
        let events = await poll([{id, request: "pixel"}]);
        return wait(async () => {
            const found = events.find(event => event.id === id && !event.event)?.result;
            events = found ? events : await poll();
            return found;
        }, "what the person points at");
    };
    const detail = () => page.read(`document.querySelector("#entity-detail").innerText`);
    for (const [name, id, up, expected] of [
        ["Walker", walker, 1.0, "walker"], ["Ball", ball, 0, "sphere"], ["Passer", passer, 1.2, "person"],
    ]) {
        const began = performance.now();
        const follow = async share => {
            await poll();
            const {at: [x, y, z]} = places.get(id);
            const goal = seen([x, y + up, z]);
            pointer = pointer.map((from, axis) => from + (goal[axis] - from) * share);
            await mouse("mouseMoved", pointer);
        };
        for (let step = 0; step < 14; step++) { await follow(0.25); await sleep(30); }
        let words, found, chosen, tries = 0;
        // It can walk behind something just as the person clicks, who then tries again.
        for (; !chosen && tries < 5; tries++) {
            words = await wait(async () => {
                await follow(1);
                const {things: [front]} = (await reading()).under_pointer ?? {things: []};
                return front?.entity === id && front;
            }, `${name} under the pointer`);
            found ??= performance.now();
            await mouse("mousePressed", pointer, {button: "left", clickCount: 1});
            await mouse("mouseReleased", pointer, {button: "left", clickCount: 1});
            for (const until = performance.now() + 1500; !chosen && performance.now() < until; await sleep(30)) {
                const now = await card();
                chosen = now.includes("Chosen") && now.includes(expected) && now;
            }
        }
        assert(chosen, `${name} is not chosen: ${await card()}`);
        const fields = await wait(async () => {
            const now = await detail();
            return now.includes(name) && now.includes("Transform3d") && now;
        }, `${name}'s fields`);
        await sleep(900);
        picked.push({name, id, tries, words, chosen, fields: fields.slice(0, 300), ms: Math.round(found - began)});
    }
    // An agent asks what the person means.
    const answer = await reading();
    assert.equal(answer.chosen.things[0].entity, passer, JSON.stringify(answer));
    await game.command("Input.dispatchKeyEvent", {type: "rawKeyDown", code: "Escape", key: "Escape", windowsVirtualKeyCode: 27});
    await game.command("Input.dispatchKeyEvent", {type: "keyUp", code: "Escape", key: "Escape", windowsVirtualKeyCode: 27});
    await wait(() => page.read(`document.querySelector("#point").getAttribute("aria-pressed") === "false"`), "Esc to end it");
    filming = false;
    await film;
    await fs.writeFile(path.join(output, "person.json"), JSON.stringify({picked, answer, frames, last}, null, 1));
    console.log(`${picked.length} moving things picked with the pointer, ${frames.length} frames in ${(frames.at(-1) / 1000).toFixed(1)} s`);
} finally {
    const over = new Promise(resolve => chrome.once("exit", resolve));
    chrome.kill();
    await over;
}
