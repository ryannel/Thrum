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
const client = crypto.randomUUID();
const replies = new Map(), subscriptions = new Map(), networkReplies = new Set();
let serial = 0, outbox = [], connected = false, view = "entities";
let catalog, rows = [], fields = [], ordered = [], sort, selection, entityWatch, profileWatch;
const historyLimit = 120;
let history = [], review, entityDirty = false;
let entityShape, generation = 0, reading = false, refreshDue = 0, settingsNodes = new Map();
let gameStatus = null, statusPending = false, networkHistory = [], networkSynced = false;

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
function reset() {
    connected = false;
    catalog = undefined;
    gameStatus = null;
    statusPending = false;
    networkHistory = [];
    networkSynced = false;
    reading = false;
    entityWatch = profileWatch = null;
    replies.clear();
    subscriptions.clear();
    networkReplies.clear();
    outbox = [];
    settingsNodes.clear();
    $("controls").replaceChildren();
    $("nav-network").hidden = true;
    if (view === "network") switchView("entities");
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
            activate();
        }
        $("connection").classList.toggle("live", connected);
        $("connection").lastElementChild.textContent = connectionLabel();
        if (connected && performance.now() >= refreshDue) {
            refreshDue = performance.now() + (view === "network" ? 250 : 850);
            readStatus();
            if (view === "entities") readTable();
            if (view === "settings") readSettings();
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
        const prev = gameStatus;
        gameStatus = message.result;
        const wasInMatch = Boolean(prev?.in_match);
        const inMatch = Boolean(gameStatus.in_match);
        $("nav-network").hidden = !inMatch;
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
    });
}
function switchView(next) {
    if (next === view) return;
    stop(entityWatch);
    stop(profileWatch);
    entityWatch = profileWatch = null;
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
                options($("prefab"), catalog.prefabs);
                $("prefab").add(new Option("No prefab", ""));
                options($("filter"), catalog.components, "Any component");
                options($("projection"), catalog.components);
                const health = [...$("projection").options].find(option => /health/i.test(option.textContent));
                if (health) health.selected = true;
                readTable();
            });
        }
    } else if (view === "profile") {
        profileWatch = send("watch_profile", {}, undefined, profile);
    } else if (view === "network") {
        readNetwork();
    } else {
        readSettings();
    }
}
for (const button of buttons) button.onclick = () => switchView(button.dataset.view);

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
    $("entity-detail").textContent = "Pick a row to watch and edit its fields.";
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
                    send("set_component", { entity, name, field: path, value }, message => {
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
function row(...values) {
    const tr = el("tr");
    tr.append(...values.map(value => el("td", value)));
    return tr;
}

function readSettings() {
    send("settings", {}, message => {
        if (!message.result || view !== "settings") return;
        $("settings-tick").textContent = tick(message.tick);
        const { controls } = message.result;
        if (JSON.stringify(controls.map(control => control.key)) !== JSON.stringify([...settingsNodes.keys()])) {
            settingsNodes = new Map(controls.map(control => [control.key, setting(control)]));
            $("controls").replaceChildren(...[...settingsNodes.values()].map(({ row }) => row));
        }
        for (const control of controls) {
            const entry = settingsNodes.get(control.key);
            entry.update(control);
        }
    });
}
function ownerText(control) {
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
    const write = (value, done) => send("set_setting", { key: control.key, value }, message => {
        if (message?.error) update(current);
        if (view === "settings") readSettings();
        done?.();
    });
    if (control.kind === "slider") {
        widget = el("input");
        widget.type = "range";
        widget.min = control.min;
        widget.max = control.max;
        widget.step = control.step > 0 ? control.step : "any";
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

// The Review tab. The tool writes every marker, so the page never spells one itself.
let takes = "", captures = [], moment, markerTurn = 0;
async function ask(path) {
    const response = await fetch(`/review/${path}`);
    if (!response.ok) throw new Error("Cannot read the kept turns");
    const body = await response.json();
    if (body.error) throw new Error(body.error);
    return body;
}
async function readTakes() {
    try {
        const listed = (await ask("takes")).takes;
        const shape = JSON.stringify(listed);
        if (shape === takes) return;
        takes = shape;
        const select = $("take"), held = select.value;
        select.replaceChildren(...listed.map(take => new Option(
            `${take.label ?? "Unnamed turn"} · tick ${take.start_tick}${take.pinned ? " · pinned" : ""} · ${take.id.slice(0, 8)}`, take.id)));
        $("take-empty").hidden = listed.length > 0;
        // A new turn must not move the designer off the one they are looking at.
        if (listed.some(take => take.id === held)) select.value = held;
        else await openTake();
    } catch (failure) {
        if (view === "review") error(failure.message);
    }
}
async function openTake() {
    const id = $("take").value;
    captures = [];
    $("moment").hidden = true;
    $("take-frame").replaceChildren();
    if (!id) return;
    try {
        const opened = await ask(`take/${id}`);
        if (id !== $("take").value) return;
        error(null);
        captures = opened.captures;
        $("take-frame").replaceChildren(...captures.map(frame => new Option(
            `${frame.frame_index} · ${tick(frame.newer_tick)} (+${frame.offset})`, frame.frame_index)));
        showMoment();
    } catch (failure) {
        if (id === $("take").value) error(failure.message);
    }
}
function showMoment() {
    moment = captures.find(frame => String(frame.frame_index) === $("take-frame").value);
    $("moment").hidden = !moment;
    if (!moment) return;
    const [width, height] = moment.extent;
    $("moment-title").textContent = tick(moment.newer_tick);
    $("moment-frame").textContent = `frame ${moment.frame_index} · submission ${moment.capture.submission} · ${width} × ${height}`;
    const kept = moment.picture?.status === "available";
    $("shot").hidden = !kept;
    $("shot-gone").hidden = kept;
    if (kept) $("shot").src = `/review/picture/${moment.picture.hash}`;
    else $("shot").removeAttribute("src");
    wholeFrame();
}
function wholeFrame() {
    markerTurn++;
    $("spot").hidden = $("clear-spot").hidden = true;
    showMarker(moment.marker);
}
function showMarker(text) {
    $("marker").value = text ?? "";
    $("copy-marker").disabled = !text;
    $("marker-status").textContent = "";
}
$("take").onchange = openTake;
$("take-frame").onchange = showMoment;
$("clear-spot").onclick = wholeFrame;
$("shot").onclick = async event => {
    const box = $("shot").getBoundingClientRect(), [width, height] = moment.extent;
    // Mean the middle of the pixel under the pointer.
    const along = (at, size, pixels) =>
        (Math.min(pixels - 1, Math.max(0, Math.floor(at / size * pixels))) + .5) / pixels;
    const x = along(event.clientX - box.left, box.width, width);
    const y = along(event.clientY - box.top, box.height, height);
    const turn = ++markerTurn;
    showMarker(null);
    $("spot").style.left = `${x * 100}%`;
    $("spot").style.top = `${y * 100}%`;
    $("spot").hidden = $("clear-spot").hidden = false;
    try {
        const { marker } = await ask(`mark/${$("take").value}/${moment.frame_index}/${x},${y}`);
        if (turn === markerTurn) showMarker(marker);
    } catch (failure) {
        if (turn === markerTurn) error(failure.message);
    }
};
$("copy-marker").onclick = async () => {
    try {
        await navigator.clipboard.writeText($("marker").value);
        $("marker-status").textContent = "Copied";
    } catch {
        $("marker").select();
        $("marker-status").textContent = "Press ⌘C or Ctrl+C to copy";
    }
};
setInterval(() => { if (view === "review") readTakes(); }, 1500);
pump();
