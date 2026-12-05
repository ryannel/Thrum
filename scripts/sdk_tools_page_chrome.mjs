// Drive the loopback tools page and retain its actual browser and submitted-output evidence.
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import path from "node:path";
import {spawn, execFileSync} from "node:child_process";
import {crc32, deflateSync} from "node:zlib";

const [target, url, output, profile, ...args] = process.argv.slice(2);
const web = target === "chrome-webgpu";
const smoke = args.includes("--smoke");
let chrome;
if (web) {
    const chromeLog = await fs.open(path.join(output, "chrome.log"), "w");
    chrome = spawn("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", [
        `--user-data-dir=${profile}`, "--remote-debugging-port=0", "--no-first-run",
        "--no-default-browser-check", "--headless=new", "--disable-backgrounding-occluded-windows",
        "--disable-renderer-backgrounding", "--disable-background-timer-throttling",
        "--window-size=760,720", "about:blank",
    ], {stdio: ["ignore", chromeLog.fd, chromeLog.fd]});
    await chromeLog.close();
}
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
async function wait(read, label, timeout = 20_000) {
    const end = performance.now() + timeout;
    while (performance.now() < end) {
        const result = await read();
        if (result) return result;
        await sleep(30);
    }
    throw new Error(`Timed out waiting for ${label}`);
}
const json = (name, value) => fs.writeFile(path.join(output, name), JSON.stringify(value, null, 2));
if (chrome) await json("browser-launch.json", {pid: chrome.pid, arguments: chrome.spawnargs});
async function readFile(file) {
    return fs.readFile(file).catch(error => {
        if (error.code === "ENOENT") return null;
        throw error;
    });
}
const origin = new URL(url).origin;
const pollDev = async (client, requests = [], close = false) => {
    const response = await fetch(new URL("poll", url), {
        method: "POST", headers: {Origin: origin},
        body: JSON.stringify({client, requests, close}),
    });
    if (!response.ok) throw new Error(`Dev poll returned ${response.status}`);
    return (await response.json()).events;
};
const observedPoses = new Map();
let watchTimer, watchError, watchBusy = false;
function remember(events) {
    for (const event of events) {
        if (event.error) throw new Error(event.error);
        if (event.event === "entity" && event.result) {
            observedPoses.set(event.tick, Object.values(event.result.components)[0].position);
        }
    }
}
async function watchPoses(entity) {
    remember(await pollDev("pose-oracle", [{id: 1, request: "watch_entity", entity, components: ["Transform2d"]}]));
    watchTimer = setInterval(async () => {
        if (watchBusy) return;
        watchBusy = true;
        try { remember(await pollDev("pose-oracle")); }
        catch (error) { watchError = error; }
        finally { watchBusy = false; }
    }, 40);
    await wait(() => observedPoses.size >= 3, "independent committed poses before capture");
}
async function verifyPose(image, checkPixel) {
    const {record, pixels, extent: [width, height]} = image;
    const [older, newer] = await wait(() => {
        if (watchError) throw watchError;
        const older = observedPoses.get(record.previous);
        const newer = observedPoses.get(record.tick);
        return older && newer && [older, newer];
    }, `committed reads at ${record.previous} and ${record.tick}`);
    record.committed = [older, newer];
    const expected = {x: older.x + (newer.x - older.x) * record.alpha, y: older.y + (newer.y - older.y) * record.alpha};
    record.expected = expected;
    if (!checkPixel) return;
    const scale = Math.min(width / 24, height / 17);
    const point = [Math.round(width / 2 + expected.x * scale), Math.round(height / 2 - expected.y * scale)];
    let found = false;
    for (let dx = -5; dx <= 5; dx++) for (let dy = -5; dy <= 5; dy++) {
        const offset = ((point[1] + dy) * width + point[0] + dx) * 4;
        const [r, g, b] = pixels.subarray(offset, offset + 3);
        found ||= r > 165 && r > g * 1.25 && g > b;
    }
    assert(found, `enemy at ${point} in submission ${record.submission}`);
}
let ws;
let sequence = 0;
const pending = new Map();
const call = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = ++sequence;
    const timer = setTimeout(() => {
        pending.delete(id);
        reject(new Error(`CDP ${method} timed out`));
    }, 30_000);
    pending.set(id, {resolve, reject, timer});
    ws.send(JSON.stringify({id, method, params, sessionId}));
});
async function page(targetId) {
    const {sessionId} = await call("Target.attachToTarget", {targetId, flatten: true});
    const command = (method, params = {}) => call(method, params, sessionId);
    await command("Page.enable");
    const evaluate = async expression => {
        const response = await command("Runtime.evaluate", {expression, awaitPromise: true, returnByValue: true});
        if (response.exceptionDetails) throw new Error(JSON.stringify(response.exceptionDetails));
        return response.result.value;
    };
    return {evaluate, command, targetId};
}
async function screenshot(tab, name) {
    const {data} = await tab.command("Page.captureScreenshot", {format: "png"});
    await fs.writeFile(path.join(output, `${name}.png`), Buffer.from(data, "base64"));
}
function writePng(name, pixels, width, height) {
    const chunk = (type, buffer) => {
        const result = Buffer.alloc(buffer.length + 12);
        result.writeUInt32BE(buffer.length);
        result.write(type, 4);
        buffer.copy(result, 8);
        result.writeUInt32BE(crc32(result.subarray(4, result.length - 4)), result.length - 4);
        return result;
    };
    const format = Buffer.alloc(13), stride = width * 4;
    format.writeUInt32BE(width); format.writeUInt32BE(height, 4);
    format[8] = 8; format[9] = 6;
    const filtered = Buffer.alloc(height * (stride + 1));
    for (let y = 0; y < height; y++) pixels.copy(filtered, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
    return fs.writeFile(path.join(output, `${name}.png`), Buffer.concat([
        Buffer.from([137,80,78,71,13,10,26,10]), chunk("IHDR", format),
        chunk("IDAT", deflateSync(filtered)), chunk("IEND", Buffer.alloc(0)),
    ]));
}
const nativeCapture = async (name, request = true) => {
    const root = path.join(output, "submitted");
    if (request) await fs.writeFile(path.join(root, "capture.request"), name);
    const record = JSON.parse(await wait(() => readFile(path.join(root, `${name}.json`)), `submitted ${name}`));
    const witness = JSON.parse(await fs.readFile(path.join(root, `${name}.world-${record.tick}.json`)));
    const raw = path.join(root, `${name}.rgba`);
    const pixels = await fs.readFile(raw);
    await fs.unlink(raw);
    return {record: {...record, previous: witness.previous_tick, witness}, pixels, extent: record.capture_extent};
};
async function browserCapture(game) {
    await game.command("Page.bringToFront");
    await wait(() => game.evaluate("!document.hidden"), "the game window visible for capture");
    const now = await game.evaluate(`(() => {
        window.thrumManual = true;
        thrum.capture();
        return Math.max(performance.now(), window.thrumManualTime ?? 0) + 1000 / 60;
    })()`);
    try {
        await wait(() => game.evaluate(
            `window.thrumManualTime = ${now}; thrum.frame(${now})`), "fixed WebGPU submission");
        const capture = await wait(() => game.evaluate(`(() => {
            const image = thrum.poll();
            if (!image) return null;
            const {pixels, width, height, ...record} = image;
            const witness = JSON.parse(thrum.witness());
            if (witness.commit_tick !== record.tick) throw new Error("capture and committed witness diverged");
            let encoded = "";
            for (let start = 0; start < pixels.length; start += 8192) {
                encoded += String.fromCharCode(...pixels.subarray(start, start + 8192));
            }
            return {record: {...record, mode: "fixed", previous: witness.previous_tick, witness},
                pixels: btoa(encoded), extent: [width, height]};
        })()`), "completed WebGPU capture");
        return {...capture, pixels: Buffer.from(capture.pixels, "base64")};
    } finally {
        await sleep(20);
        await game.evaluate("thrum.endCapture(); window.thrumManual = false");
    }
}

try {
    const endpoint = await wait(() => readFile(path.join(profile, "DevToolsActivePort")), "Chrome endpoint");
    const [port, address] = String(endpoint).trim().split("\n");
    ws = new WebSocket(`ws://127.0.0.1:${port}${address}`);
    await new Promise((resolve, reject) => {
        ws.addEventListener("open", resolve, {once: true});
        ws.addEventListener("error", reject, {once: true});
    });
    ws.addEventListener("message", event => {
        const response = JSON.parse(event.data), task = pending.get(response.id);
        if (!task) return;
        pending.delete(response.id); clearTimeout(task.timer);
        if (response.error) task.reject(new Error(response.error.message));
        else task.resolve(response.result);
    });
    const version = await call("Browser.getVersion");
    const system = await call("SystemInfo.getInfo");
    assert.match(JSON.stringify(system.gpu.devices), /Apple M3 Max/);
    if (web) assert.equal(system.gpu.featureStatus.webgpu, "enabled");
    await json("device.json", {version, gpu: system.gpu});

    let game, tools;
    if (web) {
        game = await page((await call("Target.createTarget", {url: "about:blank", newWindow: true})).targetId);
        await game.command("Emulation.setDeviceMetricsOverride", {
            width: 640, height: 360, deviceScaleFactor: 1, mobile: false,
        });
        await game.command("Page.navigate", {url: args[0]});
        await wait(() => game.evaluate("!!window.thrum?.exchangeDev"), "running WebGPU game", 150_000);
        await game.command("Page.bringToFront");
        for (const [type, autoRepeat] of [["rawKeyDown", false], ["rawKeyDown", true], ["keyUp", false]]) {
            await game.command("Input.dispatchKeyEvent", {type, autoRepeat, code: "F1", key: "F1", windowsVirtualKeyCode: 112});
        }
        const opened = await wait(async () => {
            const {targetInfos} = await call("Target.getTargets");
            return targetInfos.find(info => info.type === "page" && info.url === url);
        }, "tools opened by F1");
        await sleep(200);
        const {targetInfos} = await call("Target.getTargets");
        assert.equal(targetInfos.filter(info => info.type === "page" && info.url === url).length, 1);
        tools = await page(opened.targetId);
    } else {
        for (const info of (await call("Target.getTargets")).targetInfos.filter(info => info.type === "page")) {
            const {windowId} = await call("Browser.getWindowForTarget", {targetId: info.targetId});
            await call("Browser.setWindowBounds", {windowId, bounds: {left: 806, top: 90, width: 730, height: 710}});
        }
        await nativeCapture("settled-window", false);
        await sleep(150);
        assert.equal(String(await fs.readFile(args[1])), url + "\n");
        const openedTarget = await wait(async () => {
            const {targetInfos} = await call("Target.getTargets");
            return targetInfos.find(info => info.type === "page" && info.url === url);
        }, "Chrome page launched by the F1 opener");
        tools = await page(openedTarget.targetId);
    }
    const place = async (tab, bounds) => {
        const {windowId} = await call("Browser.getWindowForTarget", {targetId: tab.targetId});
        await call("Browser.setWindowBounds", {windowId, bounds});
    };
    if (game) await place(game, {left: 36, top: 90, width: 744, height: 600});
    await place(tools, {left: 806, top: 90, width: 730, height: 710});
    console.log("F1 and a held repeat opened one loopback tools page", url);
    await tools.command("Page.addScriptToEvaluateOnNewDocument", {source: `
      window.toolsProof = [];
      const actual = window.fetch;
      window.fetch = async (...args) => {
        const response = await actual(...args);
        if (args[0] === "/poll" && response.ok) {
          const sent = JSON.parse(args[1].body);
          const data = await response.clone().json();
          for (const request of sent.requests) {
            window.toolsProof.push({request});
          }
          window.toolsProof.push(...data.events);
        }
        return response;
      };
    `});
    await tools.command("Page.reload");
    const inspect = tools.evaluate;
    const find = expression => wait(() => inspect(expression), expression);
    const view = name => inspect(`document.querySelector('[data-view="${name}"]').click()`);
    const all = expression => inspect(`toolsProof.filter(message => ${expression})`);
    const latest = async expression => (await all(expression)).at(-1);

    await find('Array.from(document.querySelector("#prefab").options).some(option => option.value === "enemy")');
    await inspect(`const prefab = document.querySelector('#prefab');
      prefab.value = 'enemy'; prefab.dispatchEvent(new Event('change'));`);
    await find('document.querySelector("#table-tick").textContent.startsWith("2,000")');
    const census = await latest("message.result?.prefabs?.enemy === 2000 || message.result?.enemy === 2000");
    assert.deepEqual(census.result.prefabs ?? census.result, {enemy: 2000, hero: 1});
    assert.equal(census.result.unassigned ?? 0, 0);
    const data = await latest("message.result?.length === 2000 && !!message.result[0]?.components");
    const values = data.result.map(row => Object.values(row.components)[0].points);
    assert.deepEqual(values, Array.from({length: 2000}, (_, index) => index === 1817 ? 1000 : 51 + index % 50));
    const planted = data.result[1817].entity;
    const tuningStarted = performance.now();
    if (smoke) {
        const button = await inspect(`(() => {
            const item = document.querySelector('[data-view="settings"]');
            const rect = item.getBoundingClientRect();
            return {x: rect.x + rect.width / 2, y: rect.y + rect.height / 2};
        })()`);
        for (const type of ["mousePressed", "mouseReleased"]) {
            await tools.command("Input.dispatchMouseEvent", {...button, type, button: "left", clickCount: 1});
        }
        await find(`document.querySelector('[aria-label="Crowd speed"]')?.getBoundingClientRect().width > 0`);
        const settings = await latest("message.result?.controls");
        assert(settings.result.controls.some(control => control.label === "Crowd speed"));
        await json("background-input.json", {f1Opened: url, click: button, settings});
    } else {
    await inspect(`const component = document.querySelector('#filter');
        component.value = [...component.options].find(option => option.value.endsWith('::Player')).value;
        component.dispatchEvent(new Event('change'));`);
    await find('document.querySelector("#table-tick").textContent.startsWith("0 rows")');
    await inspect(`const healthFilter = document.querySelector('#filter');
        healthFilter.value = [...healthFilter.options].find(option => option.value.endsWith('::Health')).value;
        healthFilter.dispatchEvent(new Event('change'));`);
    await find('document.querySelector("#table-tick").textContent.startsWith("2,000")');
    await inspect("document.querySelector('#entity-head th:nth-child(2) button').click()");
    await find(`document.querySelector('#entity-body .entity')?.dataset.entity === '${planted}' &&
        document.querySelector('#entity-body .entity td:nth-child(2)')?.textContent === '1000'`);
    const foundOutlierMs = Math.round(performance.now() - tuningStarted);
    // Visit the far end of the sort and return to the outlier, using the table as displayed.
    await inspect("document.querySelector('#grid').scrollTop = 60000");
    await find("document.querySelector('#entity-body .entity:last-of-type td:nth-child(2)')?.textContent === '51'");
    await inspect("document.querySelector('#grid').scrollTop = 0");
    await find(`document.querySelector('#entity-body .entity')?.dataset.entity === '${planted}'`);
    await find('toolsProof.some(message => message.request?.has?.endsWith("::Health"))');
    await inspect("document.querySelector('#entity-body .entity button').click()");
    await find("toolsProof.filter(message => message.event === 'entity').length >= 11");
    const reads = await all("message.event === 'entity' && !!message.result");
    const ten = reads.slice(-10);
    const component = (message, name) => Object.entries(message.result.components).find(([key]) => key.endsWith(`::${name}`))?.[1];
    for (let i = 1; i < ten.length; i++) {
        assert.equal(ten[i].tick, ten[i - 1].tick + 1);
        assert.equal(component(ten[i], "Cooldown").ticks, component(ten[i - 1], "Cooldown").ticks + 1);
    }
    assert(Object.keys(ten[0].result.components).length >= 5);
    console.log("Found health outlier in", foundOutlierMs, "ms; census tick", census.tick,
        "HP table tick", data.tick, "selected live ticks", ten.map(read => read.tick));
    await json("committed-table.json", {census, health: data, selected: ten});
    await screenshot(tools, "entities");

    const cooldown = '#entity-detail input[aria-label="Cooldown.ticks"]';
    const liveField = `(() => {
        const input = document.querySelector('${cooldown}');
        return {tick: Number(document.querySelector('#entity-tick').textContent.split(' ').at(-1)),
            value: Number(input.value), focused: input === document.activeElement};
    })()`;
    await inspect(`document.querySelector('${cooldown}').focus()`);
    const focusStart = await inspect(liveField);
    const focusEnd = await find(`(() => {
        const sample = ${liveField};
        return sample.tick >= ${focusStart.tick + 5} && sample;
    })()`);
    assert(focusStart.focused && focusEnd.focused);
    assert.equal(focusEnd.value - focusStart.value, focusEnd.tick - focusStart.tick);
    const draft = await inspect(`(() => {
        const input = document.querySelector('${cooldown}');
        input.value = '99999';
        input.dispatchEvent(new Event('input'));
        return {draft: input.value, committed: input.nextElementSibling.textContent};
    })()`);
    const draftTick = await inspect(liveField);
    const draftLater = await find(`(() => {
        const input = document.querySelector('${cooldown}');
        const sample = ${liveField};
        const observed = input.nextElementSibling;
        return sample.tick > ${draftTick.tick} && {sample, observed: observed.textContent, visible: !observed.hidden};
    })()`);
    assert.equal(draftLater.sample.value, 99999);
    assert(draftLater.visible);
    assert.notEqual(draftLater.observed, draft.committed);
    await inspect(`document.querySelector('${cooldown}').dispatchEvent(new KeyboardEvent('keydown', {key:"Escape"}))`);
    await inspect("document.querySelector('#review-ticks').click()");
    const byTick = new Map((await all("message.event === 'entity' && !!message.result")).map(read => [read.tick, read]));
    const historyTicks = await inspect("[...document.querySelector('#history-tick').options].map(option => Number(option.value))");
    const reviewed = [];
    for (const tick of historyTicks.slice(0, 10).reverse()) {
        const sample = await inspect(`(() => {
            const list = document.querySelector('#history-tick');
            list.value = '${tick}'; list.dispatchEvent(new Event('change'));
            return ${liveField};
        })()`);
        assert.equal(sample.tick, tick);
        assert.equal(sample.value, component(byTick.get(tick), "Cooldown").ticks);
        reviewed.push(sample);
    }
    assert.equal(reviewed.length, 10);
    for (let i = 1; i < reviewed.length; i++) assert.equal(reviewed[i].tick, reviewed[i - 1].tick + 1);
    await screenshot(tools, "entity-history");
    await inspect("document.querySelector('#review-ticks').click()");
    await find("document.querySelector('#entity-tick').textContent.startsWith('Tick ')");
    await json("entity-history.json", {focusStart, focusEnd, draft, draftLater, reviewed});
    console.log("The untouched focused field stayed live, the draft showed its separate committed value, and history showed ten consecutive committed ticks");

    await watchPoses(planted);
    const submitted = [];
    let edit;
    async function capture(name) {
        const image = web ? await browserCapture(game) : await nativeCapture(name);
        await writePng(name, image.pixels, ...image.extent);
        if (edit) assert(image.record.tick >= edit.tick, "capture taken after committing the edit");
        await verifyPose(image, Boolean(edit));
        submitted.push({name, ...image.record});
        await json("submissions.json", {edit, samples: submitted});
        return image;
    }
    const before = await capture("before-edit");
    assert.equal(before.record.mode, "fixed");
    await inspect(`const x = document.querySelector('[aria-label="Transform2d.position.x"]');
        x.focus(); x.value = "8"; x.dispatchEvent(new Event('change')); x.blur();`);
    edit = await wait(async () => {
        const update = await latest("message.request?.request === 'set_component'");
        return update && latest(`message.id === ${update.request.id} && !message.request && !message.event`);
    }, "edit committed");
    assert.equal(edit.error, undefined);
    await capture("after-edit");
    const second = await capture("after-edit-next");
    assert.equal(observedPoses.get(edit.tick).x, 8);
    assert(second.record.previous >= edit.tick);

    const started = performance.now();
    await view("profile");
    await find('document.querySelector("#rules .slow")?.textContent.includes("redundant_scan")');
    const profileTick = await latest("message.event === 'profile'");
    const names = profileTick.result.rules.map(rule => rule.rule.split("::").at(-1));
    assert.deepEqual(names, ["steer", "populate", "follow", "redundant_scan", "sample_speed"]);
    const ruleTimes = profileTick.result.rules.map(rule => rule.nanos);
    assert(ruleTimes.every(time => Number.isFinite(time) && time >= 0));
    assert(ruleTimes[3] > Math.max(...ruleTimes.filter((_, index) => index !== 3)));
    await find('document.querySelector("#profile-counts").textContent.includes("enemy2,000")');
    await find('document.querySelector("#passes tr")');
    const frame = await latest("message.event === 'frame'");
    const openFrame = await capture("profile-frame-open");
    assert.equal(openFrame.record.timing_requested, true);
    assert(frame.result.frame.rows.some(([name]) => name.includes("sprite")));
    console.log("Found planted slow rule in", Math.round(performance.now() - started), "ms", names);
    await json("profile-open.json", {tick: profileTick, frame, submitted: openFrame.record});
    await screenshot(tools, "profile");

    await view("settings");
    await find('document.querySelector(\'[aria-label="Crowd speed"]\')');
    const settings = await latest("message.result?.controls");
    assert.deepEqual(settings.result.controls.map(({owner}) => owner).sort(), ["local", "local", "shared"]);
    const sharedControl = settings.result.controls.find(control => control.owner === "shared");
    assert.deepEqual([sharedControl.min, sharedControl.max, sharedControl.step], [0, 8, 1]);
    const sliderPointer = async label => {
        const rect = await inspect(`(() => {
            const b = document.querySelector('[aria-label="${label}"]').getBoundingClientRect();
            return {left: b.left, width: b.width, y: b.top + b.height / 2};
        })()`);
        return (type, fraction) => tools.command("Input.dispatchMouseEvent", {
            type, x: rect.left + rect.width * fraction, y: rect.y, button: "left",
            buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1,
        });
    };
    const sliderRead = label => `(() => {
        const input = document.querySelector('[aria-label="${label}"]');
        const output = input.closest('label').querySelector('output').textContent;
        return {value: input.valueAsNumber, step: input.step, output};
    })()`;
    const continuousDefault = await inspect(sliderRead("Status intensity"));
    assert.equal(continuousDefault.step, "any");
    assert(Math.abs(continuousDefault.value - 0.37) < 0.00001);
    const intensityPointer = await sliderPointer("Status intensity");
    await intensityPointer("mousePressed", 0.37);
    await intensityPointer("mouseMoved", 0.75);
    await intensityPointer("mouseReleased", 0.75);
    const continuous = await wait(async () => {
        const latestSettings = await latest("message.result?.controls");
        const canonical = latestSettings?.result.controls.find(control => control.label === "Status intensity");
        const shown = await inspect(sliderRead("Status intensity"));
        return canonical?.value > 0.5 && canonical.value < 0.9 && shown.value === canonical.value &&
            shown.output === canonical.text && shown;
    }, "continuous control round-trips as a fraction");
    let readId = 0;
    const status = async (request, extra) => {
        const id = ++readId;
        const initial = await pollDev("verification", [{id, request, ...extra}]);
        return initial.find(event => event.id === id) || wait(async () =>
            (await pollDev("verification")).find(event => event.id === id), request);
    };
    const nativePanel = () => JSON.parse(execFileSync(args[0], [args[2], "panel"], {encoding: "utf8"}));
    const afterLabel = (rows, label) => rows[rows.findIndex(row => row.AXValue === label) + 1];
    if (web) await game.evaluate("document.querySelector('#game-settings').open = true");
    const panelSpeed = () => web
        ? game.evaluate("document.querySelector('#tuning-speed').valueAsNumber")
        : afterLabel(nativePanel(), "Crowd speed")?.AXValue;
    const speedPointer = await sliderPointer("Crowd speed");
    await speedPointer("mousePressed", 0.15);
    const heldDrag = [];
    for (const [fraction, expected] of [[0.38, 3], [0.87, 7]]) {
        await speedPointer("mouseMoved", fraction);
        const match = await wait(async () => {
            const sent = await latest(`message.request?.key === 'tuning.speed' && message.request.value === ${expected}`);
            if (!sent) return null;
            const admission = await latest(`message.id === ${sent.request.id} && !message.request && !message.event`);
            if (!admission) return null;
            assert(!admission.error, admission.error);
            const toolsValue = await inspect(sliderRead("Crowd speed"));
            const panelValue = await panelSpeed();
            if (toolsValue.value !== expected || parseFloat(toolsValue.output) !== expected ||
                panelValue !== expected) return null;
            const read = await status("resource", {name: "Crowd"});
            assert.equal(read.result.observed_speed, expected);
            assert.equal(read.result.observed_at?.[0] ?? read.result.observed_at, admission.tick);
            return {sent, admission, read, toolsValue, panelValue};
        }, `speed ${expected} admitted and visible in both panels before pointer release`);
        heldDrag.push(match);
        await screenshot(tools, `settings-held-${expected}`);
        console.log("During one held drag: speed", expected, "shown in both panels and read by the rule at tick",
            match.admission.tick);
    }
    assert(heldDrag[0].admission.tick < heldDrag[1].admission.tick);
    await json("settings-held-drag.json", heldDrag);
    await speedPointer("mouseReleased", 0.87);
    await inspect(`document.querySelector('[aria-label="Bright status"]').click()`);
    await find("toolsProof.filter(message => message.request?.request === 'set_setting').length >= 2");
    const updated = await wait(async () => {
        const result = await latest("message.result?.controls");
        return result?.result.controls.find(control => control.label === "Bright status")?.value ? result : null;
    }, "updated canonical settings");
    const speed = updated.result.controls.find(control => control.owner === "shared").value;
    assert(speed > 1);
    const bright = await capture("local-setting");
    assert(bright.record.witness.ui_text.some(text => text.includes(`Speed ${speed} / Bright`)));
    let panel;
    if (web) {
        panel = await game.evaluate(`JSON.parse(thrum.controls_json())`);
        assert.equal(panel.controls.find(control => control.label === "Crowd speed").value, speed);
        assert.equal(panel.controls.find(control => control.label === "Bright status").value, true);
        await screenshot(game, "game-panel");
    } else {
        panel = await wait(() => {
            const rows = nativePanel();
            const slider = afterLabel(rows, "Crowd speed"), toggle = afterLabel(rows, "Bright status");
            return slider?.AXRole === "AXSlider" && slider.AXValue === speed &&
                slider.AXMinValue === 0 && slider.AXMaxValue === 8 &&
                toggle?.AXRole === "AXCheckBox" && toggle.AXValue === 1 ? rows : null;
        }, "native panel shows the same shared and local settings");
    }
    await screenshot(tools, "settings");
    await json("settings.json", {settings, updated, settled: bright.record});
    const observed = await status("resource", {name: "Crowd"});
    assert.equal(observed.result.observed_speed, speed);
    const shared = await latest("message.request?.key === 'tuning.speed'");
    const admission = await latest(`message.id === ${shared.request.id} && !message.request && !message.event`);
    assert.equal(shared.request.id, heldDrag.at(-1).sent.request.id, "release does not resubmit the same setting");
    assert.equal(observed.result.observed_at?.[0] ?? observed.result.observed_at, admission.tick);
    console.log("Shared speed read by the rule at its admission tick", admission.tick, "and drawn beside the local setting");
    await json("settings.json", {settings, updated, admission, observed, panel, settled: bright.record});
    // Make the last-focused widget disagree, then edit the actual game panel in the other window.
    const reverse = web ? "Crowd speed" : "Bright status";
    await inspect(`document.querySelector('[aria-label="${reverse}"]').focus()`);
    if (web) {
        await game.command("Page.bringToFront");
        await game.evaluate(`const slider = document.querySelector('#tuning-speed');
            slider.value = 3; slider.dispatchEvent(new Event('input', {bubbles: true}));`);
    } else {
        execFileSync(args[0], [args[2], "toggle-bright"]);
    }
    const fromGame = await find(`(() => {
        const widget = document.querySelector('[aria-label="${reverse}"]');
        const output = widget.closest('label').querySelector('output').textContent;
        return (${web ? "widget.valueAsNumber === 3 && parseFloat(output) === 3" : "!widget.checked && output === 'Off'"})
            && {checked: widget.checked, value: widget.value, output, focused: widget === document.activeElement};
    })()`);
    assert(fromGame.focused);
    const panelFromGame = web ? await game.evaluate("document.querySelector('#tuning-speed').valueAsNumber") :
        JSON.parse(execFileSync(args[0], [args[2], "panel"], {encoding: "utf8"}));
    if (web) assert.equal(panelFromGame, 3);
    else assert.equal(panelFromGame[panelFromGame.findIndex(row => row.AXValue === "Bright status") + 1].AXValue, 0);
    await screenshot(tools, "settings-round-trip");
    await json("settings-round-trip.json", {continuousDefault, continuous, fromGame, panelFromGame});
    console.log("Continuous slider selected a fraction, and the last-focused control followed a game-panel edit");
    await call("Target.closeTarget", {targetId: tools.targetId});
    await sleep(3500);
    const closedA = await status("status");
    await sleep(400);
    const closedB = await status("status");
    assert.equal(closedA.result.profile_work, closedB.result.profile_work);
    assert(closedB.tick > closedA.tick);
    const closed = await capture("profile-closed");
    assert.equal(closed.record.timing_requested, false);
    await json("profile-closed.json", {closedA, closedB, frame: closed.record});
    }
} finally {
    clearInterval(watchTimer);
    ws?.close();
    chrome?.kill("SIGTERM");
}
