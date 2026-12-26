// The strip that lists what was changed by hand in the running game, whoever did it: from what to
// what, by whom and where the source says it. Each can be undone, and kept in the source.
const $ = id => document.getElementById(id);
const el = (tag, text, cls) => {
    const node = document.createElement(tag);
    if (text !== undefined) node.textContent = text;
    if (cls) node.className = cls;
    return node;
};

/** Work the strip. `send` asks the game's tools, `done` hears that a value was undone. */
export function changesStrip({ send, done }) {
    let rows = [], kept = [], unlisted, pending = false, again = false, live = false, drawn = "", busy = null;
    // What came of the last press, by the name of the value, for as long as it says something new.
    let told = new Map();

    const number = value => typeof value === "number" ? String(Number(value.toPrecision(6))) : JSON.stringify(value);
    function read() {
        if (!live) return;
        if (pending) { again = true; return; }
        pending = true;
        send("changes", {}, ({ result }) => {
            pending = false;
            if (result) ({ changes: rows, kept, unlisted } = result);
            draw();
            if (again) { again = false; read(); }
        });
    }
    function source(row) {
        if (row.cannot_keep) return el("span", `Cannot be kept: ${row.cannot_keep}`, "why");
        if (!row.at) return el("span");
        const says = row.source_says === null ? "says nothing of it yet" : `says ${row.source_says}`;
        return el("span", `${row.at} ${says}`, "at");
    }
    function press(row, request, name) {
        busy = row.change;
        draw();
        send(request, { change: row.change }, ({ error, error_code, result }) => {
            busy = null;
            told.delete(row.name);
            if (error) told.set(row.name, { note: error, again: error_code === "keep-again" });
            else if (request === "undo_change") done();
            else if (result) told.delete(row.name);
            read();
            draw();
        });
    }
    function line(row) {
        const item = el("li"), said = told.get(row.name);
        const name = el("strong", row.prefab ? `${row.prefab} · ${row.name}` : row.name);
        const values = el("span", `${number(row.from)} → ${number(row.to)}`, "values");
        const by = el("span", row.by === "you" ? "by you" : `by ${row.by}`, "by");
        const undo = el("button", "Undo"), keep = el("button", said?.again ? "Keep all the same" : "Keep");
        undo.type = keep.type = "button";
        undo.title = row.gone ? "Take it off this list" : row.steps
            ? `Back to ${number(row.steps.at(-1).from)}, as it was before ${row.by} changed it`
            : `Back to ${number(row.from)}`;
        keep.title = row.at ? `Write ${number(row.to)} into ${row.at}` : "Write it into your source";
        undo.setAttribute("aria-label", `Undo ${row.name}`);
        keep.setAttribute("aria-label", `Keep ${row.name}`);
        keep.disabled = busy !== null || Boolean(row.cannot_keep);
        undo.disabled = busy !== null;
        undo.onclick = () => press(row, "undo_change");
        keep.onclick = () => press(row, "keep_change");
        item.append(name, values, by, source(row), undo, keep);
        const notes = [];
        if (row.gone) notes.push("The game no longer has it. Undo takes it off this list");
        if (said) notes.push(said.note);
        else if (row.also) notes.push(row.also);
        if ("now" in row) notes.push(row.set_by
            ? `The game has ${number(row.now)}: ${row.set_by.join(", ")} sets it for each picture`
            : `The game has ${number(row.now)} by now`);
        if (notes.length) item.append(el("small", `${notes.join(". ")}.`));
        return item;
    }
    function draw() {
        $("changes").hidden = !live || !(rows.length || kept.length);
        // What has not changed keeps its buttons under the pointer.
        const now = JSON.stringify([rows, kept, unlisted, busy, [...told]]);
        if (now === drawn) return;
        drawn = now;
        const many = rows.length;
        $("changes-count").textContent = many === 0 ? "Kept" : many === 1 ? "1 change" : `${many} changes`;
        $("changes-hint").textContent = unlisted ? `${unlisted}.` : many
            ? "Only in the running game. Keep writes it into your source."
            : "Everything you tuned is in your source.";
        $("changes-rows").replaceChildren(
            ...rows.map(line),
            ...kept.slice(-3).reverse().map(row => {
                const item = el("li", undefined, "kept");
                item.append(el("strong", row.name), el("span", `${row.from} → ${row.to}`, "values"), el("span", `kept in ${row.at}`, "at"));
                return item;
            }),
        );
    }
    return {
        read,
        here: () => { live = true; read(); },
        gone: () => { live = pending = again = false; busy = null; drawn = ""; told.clear(); draw(); },
    };
}
