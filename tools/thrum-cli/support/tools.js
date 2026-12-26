import { timeStrip } from "/time.js";
import { changesStrip } from "/changes.js";

const $ = id => document.getElementById(id);
const el = (tag, text) => {
    const node = document.createElement(tag);
    if (text !== undefined) node.textContent = text;
    return node;
};
const short = name => name.split("::").at(-1);
const shown = value => value === undefined ? "—" : JSON.stringify(value);
const tick = value => `Tick ${value}`;
const ms = nanos => `${(nanos / 1e6).toFixed(3)} ms`;
const buttons = [...document.querySelectorAll("nav button")];
const layerBoxes = [...document.querySelectorAll("#layers input")];
const client = crypto.randomUUID();
const replies = new Map(), subscriptions = new Map(), networkReplies = new Set();
let serial = 0, outbox = [], connected = false, view = "entities";
let catalog, rows = [], fields = [], ordered = [], sort, selection, entityWatch, profileWatch, mindsWatch, mindsPending = false;
const historyLimit = 120;
let history = [], review, entityDirty = false;
let entityShape, generation = 0, reading = false, refreshDue = 0, settingsNodes = new Map();
const sceneNodes = new Map();
let gameStatus = null, statusPending = false, layersPending = false, networkHistory = [], networkSynced = false;

function error(message) {
    $("error").hidden = !message;
    $("error").textContent = message || "";
}
function send(request, args = {}, receive = () => {}, event) {
    const id = ++serial;
    replies.set(id, receive);
    if (event) subscriptions.set(id, event);
    outbox.push({ id, request, ...args });
    return id;
}
function stop(id) {
    if (!id) return;
    subscriptions.delete(id);
    if (connected) send("stop", { subscription: id });
}
function receive(message) {
    if (message.event === "disconnected") {
        reset();
        return;
    }
    if (message.event) {
        subscriptions.get(message.id)?.(message);
        return;
    }
    const callback = replies.get(message.id);
    replies.delete(message.id);
    const isNetworkPoll = networkReplies.delete(message.id);
    if (message.error) {
        if (!(isNetworkPoll && (!gameStatus?.in_match || view !== "network"))) {
            error(message.error);
        }
        subscriptions.delete(message.id);
    }
    callback?.(message);
}
const time = timeStrip({ send, error });
const changes = changesStrip({ send, done: () => { if (view === "settings") readSettings(); } });
/** Set a value of the game. What is changed shows in the list at once. */
function set(request, args, receive) {
    return send(request, args, message => {
        receive(message);
        changes.read();
    });
}
function reset() {
    time.gone();
    changes.gone();
    connected = false;
    catalog = undefined;
    gameStatus = null;
    statusPending = layersPending = false;
    networkHistory = [];
    networkSynced = false;
    reading = false;
    entityWatch = profileWatch = mindsWatch = null;
    mindsPending = false;
    pointing(null);
    replies.clear();
    subscriptions.clear();
    networkReplies.clear();
    outbox = [];
    settingsNodes.clear();
    sceneNodes.clear();
    $("controls").replaceChildren();
    $("scene-controls").replaceChildren();
    $("nav-network").hidden = $("nav-minds").hidden = true;
    if (view === "network" || view === "minds") switchView("entities");
    clearDetail();
}
async function pump() {
    try {
        const response = await fetch("/poll", {
            method: "POST",
            body: JSON.stringify({ client, requests: outbox.splice(0, 16) }),
        });
        if (!response.ok) throw new Error("Cannot reach the tools session");
        const { ready, events } = await response.json();
        if (!ready && connected) reset();
        for (const event of events) receive(event);
        if (entityDirty && !review) {
            entityDirty = false;
            detail(history.at(-1));
        }
        if (ready && !connected) {
            connected = true;
            error(null);
            readStatus();
            changes.here();
            activate();
        }
        $("connection").classList.toggle("live", connected);
        $("connection").lastElementChild.textContent = connectionLabel();
        if (connected && performance.now() >= refreshDue) {
            refreshDue = performance.now() + (["network", "minds", "log"].includes(view) ? 250 : 850);
            readStatus();
            changes.read();
            if (view === "entities") readTable();
            if (view === "settings") readSettings();
            if (view === "minds") readMinds();
            if (view === "log") readLog();
            if (view === "network" && gameStatus?.in_match) readNetwork();
        }
    } catch (failure) {
        reset();
        error(failure.message);
    }
    setTimeout(pump, connected ? 55 : 300);
}
addEventListener("pagehide", () => {
    navigator.sendBeacon("/poll", JSON.stringify({ client, requests: [], close: true }));
});
function connectionLabel() {
    if (!connected) return "Waiting for game";
    if (!gameStatus?.in_match) return "Game attached · Solo";
    const seat = Number.isInteger(gameStatus.seat) ? ` (seat ${gameStatus.seat})` : "";
    return `Game attached · Match ${gameStatus.role}${seat}`;
}
function readStatus() {
    if (statusPending) return;
    statusPending = true;
    send("status", {}, message => {
        statusPending = false;
        if (!message.result) return;
        time.read(message);
        const prev = gameStatus;
        gameStatus = message.result;
        const wasInMatch = Boolean(prev?.in_match);
        const inMatch = Boolean(gameStatus.in_match);
        $("nav-network").hidden = !inMatch;
        $("nav-minds").hidden = !("minds" in (gameStatus.shows || {}));
        if (wasInMatch !== inMatch) {
            networkHistory = [];
            networkSynced = false;
            if (!inMatch) {
                error(null);
                if (view === "network") switchView("entities");
            }
            if (view === "settings") {
                settingsNodes.clear();
                $("controls").replaceChildren();
                readSettings();
            }
        } else if (
            prev &&
            (prev.seat !== gameStatus.seat ||
                prev.role !== gameStatus.role ||
                prev.can_edit_shared !== gameStatus.can_edit_shared) &&
            view === "settings"
        ) {
            settingsNodes.clear();
            $("controls").replaceChildren();
            readSettings();
        }
        $("connection").lastElementChild.textContent = connectionLabel();
        const stopped = gameStatus.stopped?.error;
        if (stopped) error(`${stopped} The game waits at tick ${message.tick}. Save a correction, and it goes on from there.`);
        else if (prev?.stopped) error(null);
        readLayers(gameStatus.shows || {});
    });
}
/** What the game's own code says, by the line of source that says it. */
function readLog() {
    const asked = { all: true, last: 8 };
    for (const name of ["rule", "entity", "text"]) {
        const words = $(`log-${name}`).value.trim();
        if (words) asked[name] = words;
    }
    const at = Number.parseInt($("log-tick").value, 10);
    if (at >= 0) asked.tick = at;
    send("log", asked, ({ result }) => {
        if (!result || view !== "log" || getSelection()?.toString()) return;
        $("log-rows").replaceChildren(...result.said.toReversed().map(place => {
            const row = el("tr");
            const last = el("td");
            for (const said of place.last.toReversed()) {
                const who = said.entity ? `entity ${said.entity}: ` : "";
                const words = said.text ?? `and ${said.more} more in this tick`;
                last.append(el("div", `${said.tick === undefined ? "" : `${tick(said.tick)}, `}${who}${words}`));
            }
            row.append(el("td", place.at || "—"), el("td", place.rule ? short(place.rule) : "—"), el("td", place.times), last);
            return row;
        }));
        $("log-count").textContent = result.said.length ? "" : "Nothing yet";
        const words = rows => (rows || []).join("\n");
        $("log-failed").hidden = !result.faults;
        $("log-faults").textContent = words(result.faults?.map(fault => fault.error).slice(-5));
        $("log-plain").hidden = !result.printed;
        $("log-printed").textContent = words(result.printed?.slice(-40));
    });
}
/** What the game can have drawn over it, and what is. */
function readLayers(shows) {
    $("layers").hidden = Object.keys(shows).length === 0;
    for (const box of layerBoxes) {
        box.closest("label").hidden = !(box.value in shows);
        if (!layersPending) box.checked = Boolean(shows[box.value]);
    }
}
function switchView(next) {
    if (next === view) return;
    stop(entityWatch);
    stop(profileWatch);
    stop(mindsWatch);
    entityWatch = profileWatch = mindsWatch = null;
    $(view).hidden = true;
    document.querySelector("nav [aria-current]")?.removeAttribute("aria-current");
    const button = buttons.find(b => b.dataset.view === next);
    button?.setAttribute("aria-current", "page");
    view = next;
    $(view).hidden = false;
    error(null);
    activate();
}
function activate() {
    // Takes are on disk, so the Review tab needs no game.
    if (view === "review") {
        readTakes();
        return;
    }
    if (!connected) return;
    if (view === "entities") {
        if (catalog) {
            readTable();
            if (selection) watch(selection);
        } else {
            send("catalog", {}, message => {
                if (!message.result) return;
                catalog = message.result;
                const names = rows => rows.map(row => row.name);
                options($("prefab"), names(catalog.prefabs));
                $("prefab").add(new Option("No prefab", ""));
                options($("filter"), names(catalog.components), "Any component");
                options($("projection"), names(catalog.components));
                const health = [...$("projection").options].find(option => /health/i.test(option.textContent));
                if (health) health.selected = true;
                readTable();
            });
        }
    } else if (view === "profile") {
        profileWatch = send("watch_profile", {}, undefined, profile);
    } else if (view === "minds") {
        mindsWatch = send("watch_minds", {}, undefined, () => {});
        readMinds();
    } else if (view === "log") {
        readLog();
    } else if (view === "network") {
        readNetwork();
    } else {
        readSettings();
    }
}
for (const button of buttons) button.onclick = () => switchView(button.dataset.view);
for (const box of layerBoxes) box.onchange = () => {
    layersPending = true;
    const show = layerBoxes.filter(box => box.checked && !box.closest("label").hidden).map(box => box.value);
    send("show", { show }, () => {
        layersPending = false;
        readStatus();
    });
};

function options(select, names, none) {
    select.replaceChildren();
    if (none) select.add(new Option(none, ""));
    for (const name of names) select.add(new Option(short(name), name));
}
function counts(node, data, switchable = false) {
    node.replaceChildren(...Object.entries(data).map(([name, count]) => {
        const badge = el(switchable ? "button" : "span", short(name));
        const value = el("b", count.toLocaleString());
        badge.append(value);
        if (switchable) badge.onclick = () => { $("prefab").value = name; reread(); };
        return badge;
    }));
}
function readTable() {
    if (!catalog || reading) return;
    const name = $("prefab").value;
    const current = generation;
    send("census", {}, message => {
        if (!message.result || view !== "entities") return;
        $("census").setAttribute("aria-label", `Prefab counts at tick ${message.tick}`);
        $("census").title = `Prefab counts at tick ${message.tick}`;
        counts($("census"), message.result.prefabs, true);
        if (message.result.unassigned) {
            const badge = el("button", "No prefab");
            badge.append(el("b", message.result.unassigned.toLocaleString()));
            badge.onclick = () => { $("prefab").value = ""; reread(); };
            $("census").append(badge);
        }
        $("census").append(el("span", tick(message.tick)));
    });
    reading = true;
    const components = [...$("projection").selectedOptions].map(option => option.value);
    const has = $("filter").value || null;
    const group = name ? { by: "prefab", name } : { by: "unassigned" };
    send("entities", { group, has, components, limit: 4294967295 }, message => {
        reading = false;
        if (current !== generation) { readTable(); return; }
        if (!message.result || view !== "entities") return;
        rows = message.result;
        const keys = new Map();
        for (const row of rows) {
            for (const [component, object] of Object.entries(row.components)) {
                for (const field of flatten(object)) {
                    keys.set(`${component}|${field.path.join(".")}`, { ...field, component });
                }
            }
        }
        const nextFields = [...keys];
        if (JSON.stringify(fields.map(([key]) => key)) !== JSON.stringify(nextFields.map(([key]) => key))) {
            fields = nextFields;
            buildHeader();
        }
        $("table-tick").textContent = `${rows.length.toLocaleString()} rows · ${tick(message.tick)}`;
        reorder();
    });
}
function flatten(object, path = []) {
    if (object === null || typeof object !== "object" || Object.keys(object).length === 0) {
        return [{ path, value: object }];
    }
    return Object.entries(object).flatMap(([key, value]) => flatten(value, [...path, key]));
}
function reread() {
    generation++;
    refreshDue = performance.now() + 850;
    readTable();
}
for (const id of ["prefab", "filter", "projection"]) $(id).onchange = reread;
$("refresh").onclick = reread;

function fieldOf(row, field) {
    return field ? field.path.reduce((value, part) => value?.[part], row.components[field.component]) : row.entity;
}
function compare(a, b) {
    if (typeof a === "number" && typeof b === "number") return a - b;
    return shown(a).localeCompare(shown(b), undefined, { numeric: true });
}
function buildHeader() {
    const header = el("tr");
    for (const [key, field] of [["", null], ...fields]) {
        const label = field ? `${short(field.component)}.${field.path.join(".")}` : "Entity";
        const th = el("th");
        th.scope = "col";
        const direction = sort?.key === key ? (sort.down ? "descending" : "ascending") : null;
        if (direction) th.setAttribute("aria-sort", direction);
        const button = el("button", direction ? `${label} ${sort.down ? "↓" : "↑"}` : label);
        button.onclick = () => {
            sort = { key, down: sort?.key !== key || !sort.down };
            $("grid").scrollTop = 0;
            buildHeader();
            reorder();
        };
        th.append(button);
        header.append(th);
    }
    $("entity-head").replaceChildren(header);
}
function reorder() {
    const field = fields.find(([key]) => key === sort?.key)?.[1];
    ordered = sort ? [...rows].sort((a, b) => {
        const first = fieldOf(a, field), second = fieldOf(b, field);
        if (first === undefined || second === undefined) return Number(first === undefined) - Number(second === undefined);
        return compare(first, second) * (sort.down ? -1 : 1);
    }) : rows;
    renderWindow();
}
function renderWindow() {
    if (!$("entity-head").children.length) buildHeader();
    const grid = $("grid"), body = $("entity-body"), fragment = document.createDocumentFragment();
    const first = Math.max(0, Math.floor(grid.scrollTop / 30) - 5);
    const last = Math.min(ordered.length, first + Math.ceil(grid.clientHeight / 30) + 12);
    const spacer = count => {
        if (count < 1) return;
        const tr = el("tr"), td = el("td");
        tr.setAttribute("aria-hidden", "true");
        td.colSpan = fields.length + 1;
        td.style.cssText = `height:${count * 30}px;padding:0;border:0`;
        tr.append(td);
        fragment.append(tr);
    };
    spacer(first);
    for (const row of ordered.slice(first, last)) {
        const tr = el("tr");
        tr.className = "entity";
        tr.dataset.entity = row.entity;
        tr.setAttribute("aria-selected", String(selection === row.entity));
        const cell = el("td"), button = el("button", row.entity.slice(0, 8) + "…" + row.entity.slice(-6));
        button.title = row.entity;
        button.onclick = () => watch(row.entity);
        cell.append(button);
        tr.append(cell, ...fields.map(([, field]) => el("td", shown(fieldOf(row, field)))));
        tr.onclick = event => { if (event.target !== button) watch(row.entity); };
        fragment.append(tr);
    }
    spacer(ordered.length - last);
    body.replaceChildren(fragment);
}
$("grid").onscroll = renderWindow;
new ResizeObserver(renderWindow).observe($("grid"));

function clearDetail() {
    history = [];
    review = null;
    entityDirty = false;
    entityShape = null;
    $("review-ticks").disabled = true;
    $("review-ticks").textContent = "Review ticks";
    $("history-tick").hidden = true;
    $("history-tick").replaceChildren();
    $("entity-tick").textContent = "";
    $("entity-status").textContent = "";
    $("entity-detail").textContent = "Pick a row, or point at a thing in the game, to watch and edit its fields.";
    $("entity-detail").classList.add("empty");
}
function rememberDetail(message) {
    if (!Number.isInteger(message.tick) || message.tick <= (history.at(-1)?.tick ?? -1)) return;
    if (history.length === historyLimit) history.shift();
    history.push(message);
    entityDirty = true;
    $("review-ticks").disabled = false;
}
$("review-ticks").onclick = () => {
    const select = $("history-tick");
    if (review) {
        review = null;
        select.hidden = true;
        select.replaceChildren();
        $("review-ticks").textContent = "Review ticks";
        detail(history.at(-1));
    } else {
        review = new Map([...history].reverse().map(message => [message.tick, message]));
        select.replaceChildren(...[...review.keys()].map(value => new Option(tick(value), value)));
        select.hidden = false;
        $("review-ticks").textContent = "Back to live";
        detail(review.get(Number(select.value)));
    }
};
$("history-tick").onchange = event => detail(review?.get(Number(event.target.value)));

function watch(entity) {
    // The card of another thing goes with its fields.
    if (entity !== selection) $("pointed").hidden = true;
    selection = entity;
    stop(entityWatch);
    clearDetail();
    renderWindow();
    send("entity", { entity }, message => {
        if (entity === selection && view === "entities" && !message.error) rememberDetail(message);
    });
    entityWatch = send("watch_entity", { entity }, undefined, message => {
        if (entity === selection) rememberDetail(message);
    });
}
// The person's pointer picks things in the game while this holds its subscription.
let pointWatch = null;
function pointing(id) {
    pointWatch = id;
    $("point").setAttribute("aria-pressed", String(id !== null));
    $("point").textContent = id === null ? "Point in the game" : "Stop pointing";
}
$("point").onclick = () => {
    if (pointWatch !== null) {
        stop(pointWatch);
        pointing(null);
    } else if (connected) {
        pointing(send("watch_pointing", {}, message => { if (message.error) pointing(null); }, message => {
            if (message.event === "pointing") pointing(null);
            if (message.event === "pointed") pointed(message);
        }));
    }
};
function words(thing) {
    const name = thing.prefab ?? thing.asset ?? thing.text ?? thing.shape ?? thing.what ?? thing.system;
    return [thing.kind, name && short(name), thing.soil && `of ${thing.soil}`].filter(Boolean).join(" ");
}
function pointed({ chosen, answer }) {
    // The card stands over the fields of what is chosen. The game itself names what is passed over
    // on the way to the next choice.
    const card = $("pointed"), [front, ...behind] = answer.things;
    if (!chosen && (selection || card.classList.contains("chosen"))) return;
    const entity = front?.entity ?? front?.on?.entity;
    if (chosen && entity) {
        if (view !== "entities") switchView("entities");
        watch(entity);
    } else if (chosen) {
        stop(entityWatch);
        entityWatch = selection = null;
        renderWindow();
        clearDetail();
        $("entity-detail").textContent = "This is no entity, so it has no fields. Change it where it was made.";
    }
    card.hidden = false;
    card.classList.toggle("chosen", chosen);
    if (!front) { card.replaceChildren(el("strong", "Nothing is drawn there.")); return; }
    const lines = [];
    const say = (name, value) => { if (value) lines.push(el("dt", name), el("dd", value)); };
    const made = thing => thing?.made && `${thing.made.file}:${thing.made.line}`;
    say("Made at", made(front));
    say("File", front.file);
    say("Mesh", [front.mesh, front.material].filter(Boolean).join(" · "));
    say("On", front.on && (words(front.on) || front.on.entity));
    say("Behind it", behind.map(words).join(", "));
    say("Lit by", (answer.lit_by ?? []).map(lamp => lamp.prefab ? short(lamp.prefab) : made(lamp) ?? "a lamp").join(", "));
    const list = el("dl");
    list.append(...lines);
    card.replaceChildren(el("strong", words(front)), el("span", chosen ? "Chosen" : "Under the pointer"), list);
}
function detail(message) {
    if (!message) return;
    const { tick: committed, result } = message;
    const container = $("entity-detail");
    $("entity-tick").textContent = review ? `History · ${tick(committed)}` : tick(committed);
    if (!result) {
        container.textContent = "The entity is no longer present.";
        entityShape = null;
        return;
    }
    const entries = Object.entries(result.components).map(([name, object]) => [name, flatten(object)]);
    const shape = JSON.stringify([Boolean(review), entries.map(([name, fields]) => [name, fields.map(field => field.path)])]);
    if (shape !== entityShape) {
        entityShape = shape;
        container.classList.remove("empty");
        const entity = selection;
        container.replaceChildren(...entries.map(([name, fields]) => {
            const group = el("details");
            group.open = true;
            const summary = el("summary", short(name));
            summary.title = name;
            group.append(summary);
            for (const { path } of fields) {
                const label = el("label", path.join(".") || "Value"), input = el("input");
                const committedValue = el("small");
                label.className = "field";
                input.setAttribute("aria-label", `${short(name)}.${path.join(".")}`);
                input.readOnly = Boolean(review);
                input.oninput = () => {
                    input.dataset.draft = "";
                    committedValue.hidden = false;
                    committedValue.textContent = `Committed: ${input.dataset.committed}`;
                };
                const restore = () => {
                    delete input.dataset.draft;
                    input.value = input.dataset.committed;
                    committedValue.hidden = true;
                };
                input.onblur = restore;
                input.onkeydown = event => {
                    if (event.key === "Escape") restore();
                    if (event.key === "Enter") input.blur();
                };
                input.onchange = () => {
                    const draft = input.value;
                    restore();
                    if (input.readOnly) return;
                    let value;
                    try { value = JSON.parse(draft); }
                    catch { error("Enter a JSON value, with quotes around text."); return; }
                    set("set_component", { entity, name, field: path, value }, message => {
                        if (!message.error && entity === selection) {
                            $("entity-status").textContent = `Edit committed · ${tick(message.tick)}`;
                        }
                    });
                };
                label.append(input, committedValue);
                committedValue.hidden = true;
                group.append(label);
            }
            return group;
        }));
    }
    const inputs = container.querySelectorAll("input");
    const values = entries.flatMap(([, fields]) => fields.map(field => field.value));
    inputs.forEach((input, index) => {
        const value = shown(values[index]);
        input.dataset.committed = value;
        if ("draft" in input.dataset) input.nextElementSibling.textContent = `Committed: ${value}`;
        else if (input.value !== value) input.value = value;
    });
}
function profile(message) {
    if (view !== "profile" || !message.result) return;
    const { rules, prefabs, frame } = message.result;
    if (rules) {
        $("profile-tick").textContent = tick(message.tick);
        const slow = rules.reduce((max, row) => Math.max(max, row.nanos), 0);
        $("rules").replaceChildren(...rules.map(rule => {
            const tr = row(rule.rule, rule.phase === null ? rule.scene : `${rule.scene} / ${shown(rule.phase)}`, ms(rule.nanos));
            if (rule.nanos > 0 && rule.nanos === slow) tr.className = "slow";
            return tr;
        }));
        counts($("profile-counts"), prefabs);
    }
    if (frame) {
        $("frame-id").textContent = `Submission ${frame.submission} · ${tick(frame.tick)}`;
        $("passes").replaceChildren(...frame.rows.map(([name, time]) => row(name, time)));
    }
}
function readMinds() {
    if (mindsPending) return;
    mindsPending = true;
    send("minds", {}, message => {
        mindsPending = false;
        if (!message.result || view !== "minds") return;
        $("minds-tick").textContent = tick(message.tick);
        const { minds, of } = message.result;
        const lines = (...texts) => {
            const cell = el("td");
            cell.append(...texts.flat().filter(Boolean).map(text => el("div", text)));
            return cell;
        };
        $("mind-rows").replaceChildren(...minds.map(mind => {
            const tr = el("tr");
            const knows = mind.knows?.length === 0 ? "Nobody and no noise" : mind.knows;
            tr.append(lines(mind.name), lines(mind.order, mind.going), lines(knows), lines(mind.looks), lines(mind.before));
            return tr;
        }));
        if (minds.length < of) $("mind-rows").append(row(`and ${of - minds.length} more`));
        if (of === 0) $("mind-rows").append(row("Nobody in this scene walks or has senses"));
    });
}
function row(...values) {
    const tr = el("tr");
    tr.append(...values.map(value => el("td", value)));
    return tr;
}

/** Show some controls in a place of their own, and keep the ones that are there under the hand. */
function showControls(place, nodes, controls) {
    const name = control => `${control.scene ?? ""} ${control.key}`;
    if (JSON.stringify(controls.map(name)) !== JSON.stringify([...nodes.keys()])) {
        nodes.clear();
        for (const control of controls) nodes.set(name(control), setting(control));
        place.replaceChildren(...[...nodes.values()].map(({ row }) => row));
    }
    for (const control of controls) nodes.get(name(control)).update(control);
}
function readSettings() {
    send("settings", {}, message => {
        if (!message.result || view !== "settings") return;
        $("settings-tick").textContent = tick(message.tick);
        showControls($("controls"), settingsNodes, message.result.controls);
    });
    send("scene_values", {}, message => {
        if (!message.result || view !== "settings") return;
        const { scene, controls } = message.result;
        for (const control of controls) control.scene = scene;
        $("scene-values").hidden = controls.length === 0;
        showControls($("scene-controls"), sceneNodes, controls);
    });
}
function ownerText(control) {
    if (control.owner === "scene") {
        const by = control.set_by?.map(short).join(", ");
        return { badge: "Scene · This screen", cls: "owner-local", hint: by ? `${by} may set it for each picture` : "" };
    }
    if (control.owner === "local") {
        return { badge: "Local · This screen", cls: "owner-local", hint: "Persists on this machine · steps no tick" };
    }
    const auth = control.authority === "lowest_seat" ? "Lowest seat" : "Host";
    if (control.editable === false) {
        return { badge: `Shared · ${auth} only`, cls: "owner-readonly", hint: `Owned by ${auth.toLowerCase()} · edits on this peer are refused` };
    }
    return { badge: `Shared · World (${auth})`, cls: "owner-shared", hint: "Admitted at a tick on every machine" };
}
function setting(control) {
    const row = el("label"), label = el("span", control.label), value = el("output");
    const badge = el("span"), hint = el("small");
    row.className = "control";
    label.append(badge, hint);
    const applyOwner = next => {
        const info = ownerText(next);
        badge.className = `owner-badge ${info.cls}`;
        badge.textContent = info.badge;
        hint.textContent = info.hint;
        row.classList.toggle("readonly-shared", next.owner === "shared" && next.editable === false);
    };
    applyOwner(control);
    let widget, editing = false, current = control;
    let writing = false, pending;
    const update = next => {
        current = next;
        applyOwner(next);
        value.textContent = next.text ?? shown(next.value);
        if (editing || writing || !widget) return;
        if (next.kind === "toggle") widget.checked = next.value;
        else if (widget.value !== String(next.value)) widget.value = next.value;
    };
    const request = control.owner === "scene" ? "set_scene_value" : "set_setting";
    const write = (value, done) => set(request, { key: control.key, value, scene: control.scene }, message => {
        if (message?.error) update(current);
        if (view === "settings") readSettings();
        done?.();
    });
    if (control.kind === "slider") {
        widget = el("input");
        widget.type = "range";
        widget.min = control.min;
        widget.max = control.max;
        // A hand on a slider means 10.5 and not 10.4997, which is what the source would get.
        const fine = 10 ** Math.floor(Math.log10((control.max - control.min) / 100));
        widget.step = control.step > 0 ? control.step : Number.isFinite(fine) && fine > 0 ? fine : "any";
        label.append(el("small", `${control.min}–${control.max} ${control.display?.unit || ""}`));
        // Keep the latest thumb position while a write is outstanding. Each admitted
        // edit can step the world, so don't queue every pointer sample.
        const flush = () => {
            if (writing || pending === undefined) return;
            writing = true;
            const next = pending;
            pending = undefined;
            write(next, () => {
                writing = false;
                flush();
            });
        };
        widget.oninput = () => {
            pending = widget.valueAsNumber;
            flush();
        };
        widget.onpointerdown = () => { editing = true; };
        const endDrag = () => { editing = false; };
        widget.onlostpointercapture = endDrag;
        widget.onpointerup = endDrag;
        widget.onpointercancel = endDrag;
    } else if (control.kind === "toggle") {
        widget = el("input");
        widget.type = "checkbox";
    } else if (control.choices) {
        widget = el("select");
        options(widget, control.choices);
    } else if (control.kind === "text") {
        widget = el("input");
        widget.oninput = () => { editing = true; };
    }
    if (widget) {
        widget.onblur = () => { editing = false; update(current); };
        widget.setAttribute("aria-label", control.label);
        if (control.kind !== "slider") widget.onchange = () => {
            editing = false;
            write(control.kind === "toggle" ? widget.checked : widget.value);
        };
    }
    row.append(label, widget || el("span"), value);
    return { row, update };
}
function syncPair(rangeId, numberId) {
    const range = $(rangeId), number = $(numberId);
    range.oninput = () => { number.value = range.value; };
    number.oninput = () => { range.value = number.value; };
}
syncPair("net-delay-range", "net-delay");
syncPair("net-jitter-range", "net-jitter");
syncPair("net-loss-range", "net-loss");

function applyNetworkConditions(delayMs, jitterMs, lossPercent) {
    const delay_ms = Math.max(0, Math.round(Number(delayMs) || 0));
    const jitter_ms = Math.min(delay_ms, Math.max(0, Math.round(Number(jitterMs) || 0)));
    const loss_ppm = Math.min(1_000_000, Math.max(0, Math.round((Number(lossPercent) || 0) * 10_000)));
    $("net-delay").value = $("net-delay-range").value = String(delay_ms);
    $("net-jitter").value = $("net-jitter-range").value = String(jitter_ms);
    const pct = (loss_ppm / 10_000).toFixed(1).replace(/\.0$/, "");
    $("net-loss").value = $("net-loss-range").value = pct;
    error(null);
    send("set_network", { delay_ms, jitter_ms, loss_ppm }, message => {
        if (message.result) renderNetwork(message);
    });
}
$("network-form").onsubmit = event => {
    event.preventDefault();
    applyNetworkConditions($("net-delay").value, $("net-jitter").value, $("net-loss").value);
};
$("net-reset").onclick = () => applyNetworkConditions(0, 0, 0);

function readNetwork() {
    const id = send("network", {}, message => {
        if (message.error) {
            readStatus();
            return;
        }
        if (!message.result || !gameStatus?.in_match || view !== "network") return;
        renderNetwork(message);
    });
    networkReplies.add(id);
}
function renderNetwork(message) {
    const { conditions, metrics, role } = message.result;
    $("network-role").textContent = `${role === "host" ? "Match host" : "Match guest"} · delay ${conditions.delay_ms} ms · jitter ±${conditions.jitter_ms} ms · loss ${(conditions.loss_ppm / 10_000).toFixed(1)}%`;
    $("network-tick").textContent = tick(message.tick);
    if (!networkSynced) {
        networkSynced = true;
        $("net-delay").value = $("net-delay-range").value = String(conditions.delay_ms);
        $("net-jitter").value = $("net-jitter-range").value = String(conditions.jitter_ms);
        const pct = (conditions.loss_ppm / 10_000).toFixed(1).replace(/\.0$/, "");
        $("net-loss").value = $("net-loss-range").value = pct;
    }
    $("net-rtt").textContent = `${metrics.rtt_ms.toFixed(1)} ms`;
    $("net-loss-rate").textContent = `${(metrics.loss_rate * 100).toFixed(1)}%`;
    $("net-ticks-ahead").textContent = String(metrics.ticks_ahead);
    $("net-ahead").textContent = message.result.ahead?.why ?? "";
    $("net-corrections").textContent = String(metrics.corrections);

    const last = networkHistory.at(-1);
    if (!last || last.tick !== message.tick || last.rtt_ms !== metrics.rtt_ms || last.corrections !== metrics.corrections) {
        networkHistory.push({ tick: message.tick, ...metrics });
        if (networkHistory.length > 60) networkHistory.shift();
    }
    renderNetworkChart();
    $("network-rows").replaceChildren(
        ...[...networkHistory].reverse().slice(0, 12).map(sample =>
            row(
                tick(sample.tick),
                `${sample.rtt_ms.toFixed(1)} ms`,
                `${(sample.loss_rate * 100).toFixed(1)}%`,
                String(sample.ticks_ahead),
                String(sample.corrections),
            )
        )
    );
}
function renderNetworkChart() {
    const svg = $("net-chart");
    const peak = Math.max(20, ...networkHistory.map(s => s.rtt_ms));
    $("net-chart-max").textContent = `RTT peak: ${peak.toFixed(1)} ms`;
    if (networkHistory.length < 2) {
        svg.innerHTML = "";
        return;
    }
    const w = 600, h = 110, pad = 8;
    const pts = networkHistory.map((sample, i) => {
        const x = (i / (networkHistory.length - 1)) * w;
        const y = h - pad - ((sample.rtt_ms / peak) * (h - pad * 2));
        return `${x.toFixed(1)},${y.toFixed(1)}`;
    });
    svg.innerHTML =
        `<polyline fill="none" stroke="#b7e593" stroke-width="2" points="${pts.join(" ")}"/>` +
        `<polygon fill="rgba(183,229,147,0.12)" points="0,${h} ${pts.join(" ")} ${w},${h}"/>`;
}

// The Review tab. The tool writes every marker and decides every pairing, so the page does neither.
const modes = { fixed: "Fixed playback", realtime: "Realtime capture", sampled: "Sampled stills" };
let takes = "", listed = [], turn, other, pairs = [], index = 0, playing = 0, opening = 0;
let moment, markerTurn = 0;
async function ask(path) {
    const response = await fetch(`/review/${path}`);
    if (!response.ok) throw new Error("Cannot read the kept turns");
    const body = await response.json();
    if (body.error) throw new Error(body.error);
    return body;
}
const nameOf = take => take.label ?? `Unnamed turn ${take.id.slice(0, 8)}`;
const optionOf = take => new Option(
    `${nameOf(take)} · ${modes[take.mode]}${take.pinned ? " · pinned" : ""} · ${take.id.slice(0, 8)}`, take.id);
const inPicture = image => {
    const frame = image.frame;
    return frame.picture?.status === "available" && !image.failed;
};
async function readTakes() {
    try {
        const now = (await ask("takes")).takes;
        const shape = JSON.stringify(now);
        if (shape === takes) return;
        takes = shape;
        listed = now;
        const wanted = new URLSearchParams(location.hash.slice(1));
        const held = $("take").value || wanted.get("take"), heldWith = $("take-with").value || wanted.get("with");
        $("take").replaceChildren(...listed.map(optionOf));
        $("take-empty").hidden = listed.length > 0;
        $("take-tools").hidden = !listed.length || Boolean(beside);
        // A new turn must not move the designer off the one they are looking at.
        const still = listed.some(take => take.id === held);
        if (still) $("take").value = held;
        offerOthers(heldWith);
        if (!still || turn?.id !== held) await openTake(still ? Number(wanted.get("frame")) : 0);
        else if ((other?.id ?? "") !== $("take-with").value) await openOther();
    } catch (failure) {
        if (view === "review") error(failure.message);
    }
}
function offerOthers(held) {
    const others = listed.filter(take => take.id !== $("take").value);
    $("take-with").replaceChildren(new Option("Nothing", ""), ...others.map(optionOf));
    if (others.some(take => take.id === held)) $("take-with").value = held;
    $("take-with").disabled = !others.length;
}
async function load(id) {
    const take = await ask(`take/${id}`);
    // Every picture is fetched before it is needed, so that playback never waits for one.
    take.images = take.captures.map(frame => {
        const image = new Image();
        image.frame = frame;
        image.draggable = false;
        image.style.setProperty("--wide", frame.extent[0]);
        image.style.setProperty("--ratio", frame.extent[0] / frame.extent[1]);
        if (frame.picture?.status !== "available") return image;
        image.src = `/review/picture/${frame.picture.hash}`;
        image.ready = image.decode().catch(() => { image.failed = true; });
        return image;
    });
    return take;
}
async function openTake(frame = 0) {
    const id = $("take").value, asked = ++opening;
    pause();
    turn = other = undefined;
    $("moment").hidden = true;
    $("download").hidden = !id;
    if (!id) return;
    try {
        const opened = await load(id);
        if (asked !== opening) return;
        error(null);
        turn = opened;
        index = Math.min(Number.isInteger(frame) ? Math.max(0, frame) : 0, turn.captures.length - 1);
        $("download").href = `/review/sequence/${id}.zip`;
        $("download").download = `${nameOf(turn).replace(/[^\w.-]+/g, "-")}-${id.slice(0, 8)}.zip`;
        $("take-frame").replaceChildren(...turn.captures.map((frame, at) => new Option(
            `${frame.frame_index} · ${tick(frame.newer_tick)} (+${frame.offset})`, at)));
        layTimeline();
        await openOther();
    } catch (failure) {
        if (asked === opening) error(failure.message);
    }
}
async function openOther() {
    const id = $("take-with").value, asked = opening;
    try {
        if (id) {
            const [opened, compared] = await Promise.all([load(id), ask(`compare/${turn.id}/${id}`)]);
            if (asked !== opening || id !== $("take-with").value) return;
            other = opened;
            pairs = compared.frames;
        } else {
            other = undefined;
        }
    } catch (failure) {
        other = undefined;
        if (asked === opening) error(failure.message);
    }
    if (turn) show(index);
}
function layTimeline() {
    const { sequence, timeline: { plays, at } } = turn, end = at.at(-1) ?? 0;
    const count = `${at.length} frame${at.length === 1 ? "" : "s"}`;
    $("mode").textContent = modes[sequence.mode];
    $("mode").className = `mode ${sequence.mode}`;
    $("mode-note").textContent = {
        fixed: `one frame per tick · simulated time at ${sequence.tick_hz} ticks a second`,
        realtime: `elapsed time between submissions · ${count} in ${Math.round(sequence.span_ms)} ms · ${sequence.omitted} omitted`,
        sampled: `${count}, chosen while paused · no motion between them`,
    }[sequence.mode];
    $("scrubber").max = end || 1;
    $("scrubber").disabled = at.length < 2;
    $("play").disabled = $("speed").disabled = $("loop").disabled = !plays || at.length < 2;
    $("frame-marks").replaceChildren(...at.map((place, nth) => {
        const mark = el("i");
        mark.style.left = `${end ? place / end * 100 : 0}%`;
        mark.classList.toggle("lost", !inPicture(turn.images[nth]));
        return mark;
    }));
}
function put(slot, gone, image) {
    const kept = inPicture(image);
    if (image.failed) image.frame.picture = { ...image.frame.picture, status: "unavailable" };
    const old = $(slot);
    if (old !== image) {
        old.removeAttribute("id");
        image.id = slot;
        old.replaceWith(image);
    }
    image.alt = kept ? `The game at ${tick(image.frame.newer_tick)}` : "";
    image.hidden = !kept;
    $(gone).hidden = kept;
}
const about = frame => `${frame.view} · ${frame.extent[0]} × ${frame.extent[1]}`;
function show(at, place = turn.timeline.at[at]) {
    const pair = other && pairs[at];
    index = at;
    moment = turn.captures[at];
    $("moment").hidden = !moment || Boolean(beside);
    if (!moment) return;
    const paired = Boolean(pair?.paired);
    // A turn that ended sooner stays on its last picture. Two turns through different cameras still
    // stand side by side, marked as no matched pair.
    const last = other?.captures.length - 1;
    const over = Boolean(other) && !pair.after && moment.offset > other.captures[last]?.offset;
    const after = over ? last : pair?.after
        ? other.captures.findIndex(frame => frame.frame_index === pair.after.frame_index) : -1;
    const both = after >= 0;
    put("shot", "shot-gone", turn.images[at]);
    $("moment-title").textContent = other ? `Before · ${nameOf(turn)}` : nameOf(turn);
    $("moment-frame").textContent = about(moment);
    $("panes").classList.toggle("pair", both);
    $("pane-after").hidden = !both;
    if (both) {
        put("shot-after", "after-gone", other.images[after]);
        $("after-title").textContent = `After · ${nameOf(other)}`;
        $("after-frame").textContent = `${about(other.captures[after])}${over ? ` · ended at +${other.captures[after].offset}` : ""}`;
    }
    $("pairing").hidden = !other;
    $("moment").classList.toggle("solo", !other);
    $("open-other").hidden = both;
    $("pairing").classList.toggle("unpaired", !paired);
    if (other) {
        $("pairing-name").textContent = paired ? "Paired" : "Unpaired";
        $("pairing-why").textContent = !paired ? `${both ? "Same moment, not one view" : "Not shown side by side"}: ${pair.reason}`
            : `Same offset, camera and size${pair.pixels_changed === null ? "" : pair.pixels_changed ? " · the pictures differ" : " · the pictures are identical"}`;
    }
    $("take-frame").value = at;
    $("scrubber").value = place;
    $("place").textContent = placeOf(turn, at);
    $("frame-marks").querySelector(".on")?.classList.remove("on");
    $("frame-marks").children[at].classList.add("on");
    $("back").disabled = at === 0;
    $("next").disabled = at === turn.captures.length - 1;
    facts(both ? other.captures[after] : undefined);
    wholeFrame();
    if (!playing) remember();
}
function placeOf(take, at) {
    const offset = `+${take.captures[at].offset} tick${take.captures[at].offset === 1 ? "" : "s"}`;
    if (!take.timeline.plays) return `${offset} · ${at + 1} of ${take.captures.length}`;
    return `${offset} · ${Math.round(take.timeline.at[at])} of ${Math.round(take.timeline.at.at(-1))} ms`;
}
const round = value => typeof value === "number" ? Number(value.toFixed(4)) : value;
function facts(after) {
    const sides = [[turn, moment], ...(after ? [[other, after]] : [])];
    const rows = {
        "Turn offset": (_, frame) => `+${frame.offset}`,
        "Committed tick": (_, frame) => frame.older_tick === frame.newer_tick ? `${frame.newer_tick}`
            : `between ${frame.older_tick} and ${frame.newer_tick}`,
        Fraction: (_, frame) => `${round(frame.fraction)}`,
        Time: (take, frame) => ({
            fixed: () => `${(frame.offset * 1000 / take.sequence.tick_hz).toFixed(1)} ms simulated`,
            realtime: () => `${frame.elapsed_ms.toFixed(1)} ms elapsed since the first submission`,
            sampled: () => "paused",
        })[take.sequence.mode](),
        Captured: (take, frame) => `${modes[take.sequence.mode]} · session ${frame.capture.session} · submission ${frame.capture.submission}`,
        Camera: (_, { camera }) => {
            const at = point => `(${point.map(round).join(", ")})`;
            if (!camera) return "not recorded";
            return camera.kind === "3d" ? `at ${at(camera.eye)} · looking ${at(camera.forward)} · ${round(camera.fov)}°`
                : `centre ${at(camera.centre)} · ${round(camera.pixels_per_unit)} px per unit`;
        },
    };
    const readings = (take, frame) => take.readings.filter(reading => reading.tick === frame.newer_tick);
    const subject = query => [short(query.name ?? query.entity ?? "World"), ...(query.field ?? [])].join(".");
    for (const [take, frame] of sides) {
        for (const reading of readings(take, frame)) {
            rows[subject(reading.query)] ??= (take, frame) => {
                const found = readings(take, frame).find(other => subject(other.query) === subject(reading.query));
                if (!found) return "—";
                const { value } = found;
                return value && typeof value === "object" && !Array.isArray(value)
                    ? Object.entries(value).map(([name, field]) => `${name} ${typeof field === "object" ? JSON.stringify(field) : round(field)}`).join(" · ")
                    : shown(value);
            };
        }
    }
    $("facts-before").textContent = nameOf(turn);
    $("facts-after").textContent = after ? nameOf(other) : "";
    $("facts-after").hidden = !after;
    $("facts").replaceChildren(...Object.entries(rows).map(([name, read]) => {
        const row = el("tr");
        row.append(el("td", name), ...sides.map(([take, frame]) => el("td", read(take, frame))));
        return row;
    }));
}
// What is on screen survives a refresh.
function remember() {
    const held = new URLSearchParams({ tab: "review", take: turn.id, frame: index });
    if (other) held.set("with", other.id);
    window.history.replaceState(null, "", `#${held}`);
}
// The last frame reached. A gap between two submissions holds the frame before it.
function reached(place) {
    const next = turn.timeline.at.findIndex(at => at > place);
    return next < 0 ? turn.timeline.at.length - 1 : Math.max(0, next - 1);
}
function pause() {
    cancelAnimationFrame(playing);
    playing = 0;
    $("play").textContent = "Play";
}
async function play() {
    const take = turn, end = take.timeline.at.at(-1);
    playing = -1;
    $("play").textContent = "Pause";
    await Promise.all([...take.images, ...(other?.images ?? [])].map(image => image.ready));
    if (playing !== -1 || take !== turn) return;
    let from = index === take.captures.length - 1 ? 0 : take.timeline.at[index], since;
    const frame = now => {
        since ??= now;
        const place = from + (now - since) * Number($("speed").value);
        if (place < end) {
            const at = reached(place);
            if (at !== index) show(at, place);
            else $("scrubber").value = place;
        } else if (index !== take.captures.length - 1) {
            show(take.captures.length - 1);
        } else if ($("loop").checked) {
            // The last frame stays for as long as an average one before the turn begins again.
            if (place > end + end / (take.captures.length - 1)) {
                from = 0;
                since = now;
                show(0);
            }
        } else {
            pause();
            remember();
            return;
        }
        playing = requestAnimationFrame(frame);
    };
    playing = requestAnimationFrame(frame);
}
function toggle() {
    if (!playing) return play();
    pause();
    show(index);
}
function step(by) {
    pause();
    show(Math.min(turn.captures.length - 1, Math.max(0, index + by)));
}
function wholeFrame() {
    markerTurn++;
    for (const node of ["spot", "spot-after", "clear-spot"]) $(node).hidden = true;
    names(turn, moment);
    showMarker(moment.marker);
}
function names(take, frame, spot) {
    $("marker-names").textContent = `The marker names ${spot ? "the spot you clicked in " : ""}${nameOf(take)}, frame ${frame.frame_index} (+${frame.offset}). ${spot || frame.picture?.status !== "available" ? "" : "Click a picture to mark a spot. "}An agent with this project finds the same frame from it.`;
}
function showMarker(text) {
    $("marker").value = text ?? "";
    $("copy-marker").disabled = !text;
    $("marker-status").textContent = "";
}
async function markSpot(event, spot, take, frame) {
    if (event.target.tagName !== "IMG") return;
    const box = event.target.getBoundingClientRect(), [width, height] = frame.extent;
    // Mean the middle of the pixel under the pointer.
    const along = (at, size, pixels) =>
        (Math.min(pixels - 1, Math.max(0, Math.floor(at / size * pixels))) + .5) / pixels;
    const x = along(event.clientX - box.left, box.width, width);
    const y = along(event.clientY - box.top, box.height, height);
    if (playing) {
        pause();
        remember();
    }
    const asked = ++markerTurn;
    showMarker(null);
    names(take, frame, true);
    $("spot").hidden = $("spot-after").hidden = true;
    $(spot).style.left = `${x * 100}%`;
    $(spot).style.top = `${y * 100}%`;
    $(spot).hidden = $("clear-spot").hidden = false;
    try {
        const { marker } = await ask(`mark/${take.id}/${frame.frame_index}/${x},${y}`);
        if (asked === markerTurn) showMarker(marker);
    } catch (failure) {
        if (asked === markerTurn) error(failure.message);
    }
}
$("take").onchange = () => {
    offerOthers($("take-with").value);
    openTake();
};
$("take-with").onchange = openOther;
$("open-other").onclick = () => {
    const [before, after] = [$("take").value, $("take-with").value];
    $("take").value = after;
    offerOthers(before);
    openTake(pairs[index]?.after?.frame_index ?? 0);
};
$("take-frame").onchange = () => step(Number($("take-frame").value) - index);
$("scrubber").oninput = () => {
    pause();
    const place = Number($("scrubber").value);
    show(reached(place), place);
};
$("play").onclick = toggle;
$("back").onclick = () => step(-1);
$("next").onclick = () => step(1);
addEventListener("keydown", event => {
    if (view !== "review" || !turn || beside || event.ctrlKey || event.metaKey || event.altKey) return;
    if (event.target !== $("scrubber") && event.target.closest("input, select, button, a")) return;
    const act = { ArrowLeft: () => step(-1), ArrowRight: () => step(1), Home: () => step(-Infinity), End: () => step(Infinity), " ": () => $("play").disabled || toggle() }[event.key];
    if (!act) return;
    event.preventDefault();
    act();
});
$("clear-spot").onclick = wholeFrame;
$("pane-before").onclick = event => markSpot(event, "spot", turn, moment);
$("pane-after").onclick = event => markSpot(event, "spot-after", other, $("shot-after").frame);
$("copy-marker").onclick = async () => {
    try {
        await navigator.clipboard.writeText($("marker").value);
        $("marker-status").textContent = "Copied";
    } catch {
        $("marker").select();
        $("marker-status").textContent = "Press ⌘C or Ctrl+C to copy";
    }
};
// Play beside. The tool runs both games and compares them, and this shows what it says.
let beside, besideRead = 0;
async function askBeside(what) {
    const response = await fetch("/review/beside", { method: "POST", body: JSON.stringify(what) });
    if (!response.ok) throw new Error("The tool did not take that");
}
function showBeside() {
    $("beside").hidden = !beside;
    $("take-tools").hidden = !listed.length || Boolean(beside);
    $("moment").hidden = !moment || Boolean(beside);
    if (!beside) return;
    const { working, picture, answer } = beside, sides = answer?.beside, pictures = answer?.result;
    const parted = sides?.first_difference, turn = sides?.a?.turn;
    // The whole world can part while what the turn read stays the same, and then the pictures may show it.
    const apart = !parted && turn?.parted_from_recording ? turn.parted_from_recording - turn.started : 0;
    const after = ticks => `+${ticks} tick${ticks === 1 ? "" : "s"}`;
    for (const name of ["step", "steps", "again"]) $(`beside-${name}`).disabled = working || !picture;
    $("beside").querySelector(".pairing").classList.toggle("unpaired", Boolean(answer?.error || parted || apart));
    $("beside-name").textContent = answer?.error ? "Refused" : !picture ? "Starting"
        : parted ? `They part at ${after(parted.offset)}` : apart ? `Their worlds part at ${after(apart)}`
        : sides?.not_compared ? "The same where the turn was read" : "The same so far";
    const place = ({ resource }, at) => resource ? [short(resource), at].filter(Boolean).join(".") : at;
    // What cannot be compared is no difference, and says so.
    const unlike = (sides?.only_on_one_side ?? []).map(({ watch, at, side }) => `Only ${side === "a" ? "your files have" : "the turn's rules had"} ${place(watch, at)}. `)
        .concat((sides?.not_compared ?? []).map(({ watch, why }) => `${short(watch.resource ?? watch.component ?? "The entity")}: ${why}. `)).join("");
    const left = (turn?.left_out?.length ? `Not taken over: ${turn.left_out.join("; ")}. ` : "")
        + Object.entries(turn?.settings ?? {}).filter(([, { recorded, starts }]) => recorded !== starts)
            .map(([key, { recorded, starts }]) => `${key} starts at ${shown(round(starts))}, and was ${shown(round(recorded))}. `).join("");
    $("beside-why").textContent = answer?.error ?? (!picture ? "Building the game of the turn, and the one of your files. The first time takes longest."
        : left + unlike + (parted || !apart ? "" : !sides.watch ? "The turn kept no reading that says in what." : "What the turn read is still the same."));
    $("beside-left").textContent = pictures ? pictures.left : "";
    $("beside-right").textContent = pictures ? pictures.right : "";
    $("beside-place").textContent = working ? "Working…" : sides ? `+${sides.a.ticks_played ?? 0} ticks${turn && turn.played >= turn.ticks ? " · the turn has ended" : ""}` : "";
    $("beside-facts").parentElement.hidden = !parted;
    $("beside-facts").replaceChildren(...(parted?.fields ?? []).map(({ at, a, b }) => {
        const row = el("tr");
        row.append(el("td", place(parted.watch, at)), ...[a, b].map(value => el("td", shown(round(value)))));
        return row;
    }));
    const shot = $("beside-shot");
    shot.hidden = !picture;
    if (picture && shot.dataset.picture !== `${picture}`) {
        const [wide, tall] = pictures.extent;
        shot.dataset.picture = picture;
        shot.style.setProperty("--wide", wide);
        shot.style.setProperty("--ratio", wide / tall);
        shot.alt = `Both games ${sides.a.ticks_played} ticks into the turn`;
        shot.src = `/review/beside/picture/${picture}`;
    }
}
async function readBeside() {
    clearTimeout(besideRead);
    if (!beside) return;
    try {
        const response = await fetch("/review/beside");
        if (!response.ok) throw new Error("The tool has gone");
        const state = await response.json();
        if (!beside) return;
        beside = state;
        showBeside();
        if (state.working) besideRead = setTimeout(readBeside, 150);
    } catch (failure) {
        error(failure.message);
    }
}
async function doBeside(what) {
    pause();
    try {
        await askBeside(what);
        beside = { ...beside, working: true };
        showBeside();
        await readBeside();
    } catch (failure) {
        error(failure.message);
    }
}
$("play-beside").onclick = () => {
    if (!turn) return;
    beside = {};
    doBeside({ take: turn.id });
};
$("beside-step").onclick = () => doBeside({ step: 1 });
$("beside-steps").onclick = () => doBeside({ step: 10 });
$("beside-again").onclick = () => doBeside({ again: true });
$("beside-stop").onclick = () => {
    beside = undefined;
    askBeside({ stop: true }).catch(failure => error(failure.message));
    showBeside();
};
// Two games go on through a refresh.
fetch("/review/beside").then(response => response.json()).then(state => {
    if (!state.working && !state.picture) return;
    beside = state;
    showBeside();
    readBeside();
}).catch(() => {});
const opened = new URLSearchParams(location.hash.slice(1)).get("tab");
if (["review", "log"].includes(opened)) switchView(opened);
setInterval(() => { if (view === "review") readTakes(); }, 1500);
pump();
