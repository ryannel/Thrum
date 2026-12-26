// What a game's screen says, for a reader and for the system's own keyboard.
//
// A canvas says nothing to a reader. This keeps one element for each part of the screen, where it
// stands and in the order it is read, which nobody sees. A field is a real input, so that a phone
// brings up its keyboard for it and an input method can write in it.

const parts = new Map();
let canvas, layer, ask, stood, moving = false;

// Take the canvas and the function that carries what is asked of a part to the game.
export function begin(game, send) {
    canvas = game;
    ask = send;
    layer = document.createElement("div");
    layer.id = "game-reader";
    layer.style.cssText = "position:absolute;inset:0;overflow:hidden;pointer-events:none;opacity:0";
    canvas.after(layer);
    canvas.addEventListener("click", (event) => {
        // A phone shows its keyboard only for a field that has the focus within the tap itself.
        const at = [event.clientX, event.clientY];
        const under = [...parts.values()].find((element) => {
            const box = element.getBoundingClientRect();
            return element.localName === "input" && !element.disabled
                && at[0] >= box.left && at[0] <= box.right && at[1] >= box.top && at[1] <= box.bottom;
        });
        under?.focus({preventScroll: true});
    });
    document.addEventListener("selectionchange", () => {
        const input = document.activeElement;
        if (input?.localName === "input" && layer.contains(input) && !moving) write(input);
    });
}

function write(input) {
    const caret = [...input.value.slice(0, input.selectionEnd ?? undefined)].length;
    if (input.dataset.sent === `${caret} ${input.value}`) return;
    input.dataset.sent = `${caret} ${input.value}`;
    ask("write", input.dataset.part, input.value, caret);
}

function field(id) {
    const input = document.createElement("input");
    input.type = "text";
    input.autocomplete = "off";
    input.spellcheck = false;
    input.enterKeyHint = "done";
    input.addEventListener("input", () => write(input));
    input.addEventListener("keydown", (event) => {
        if (event.isComposing) return event.stopPropagation();
        if (event.key === "Enter") {
            event.preventDefault();
            event.stopPropagation();
            ask("enter", id, "", 0);
        } else if (!["Escape", "Tab", "ArrowUp", "ArrowDown"].includes(event.key)) {
            // The rest are letters and the caret's, and the game hears of them through what is written.
            event.stopPropagation();
        }
    });
    return input;
}

function make(part) {
    const element = part.role === "field" ? field(part.id) : document.createElement("div");
    element.dataset.part = part.id;
    element.dataset.role = part.role;
    // Safari on a phone comes closer to an input whose letters are smaller than this.
    element.style.cssText = "position:absolute;margin:0;padding:0;border:0;font-size:16px;overflow:hidden";
    const role = {
        heading: "heading", picture: "img", button: "button", switch: "switch", slider: "slider",
        choice: "slider", meter: "meter",
    }[part.role];
    if (role) element.setAttribute("role", role);
    if (part.works) {
        element.tabIndex = -1;
        element.addEventListener("click", (event) => {
            event.stopPropagation();
            ask("press", part.id, "", 0);
        });
        element.addEventListener("focus", () => {
            if (!moving) ask("focus", part.id, "", 0);
        });
    }
    return element;
}

function set(element, name, value) {
    if (value === undefined || value === null) element.removeAttribute(name);
    else if (element.getAttribute(name) !== String(value)) element.setAttribute(name, value);
}

function tell(element, part, scale) {
    const [x, y, wide, high] = part.bounds.map((pixels) => `${(pixels * scale).toFixed(1)}px`);
    Object.assign(element.style, {left: x, top: y, width: wide, height: high});
    if (part.role === "field") {
        set(element, "aria-label", part.words);
        element.disabled = !part.enabled;
        const text = part.value ?? "";
        if (element.value !== text) {
            element.value = text;
            element.dataset.sent = "";
        }
        return;
    }
    if (part.role === "text") {
        const words = part.value ? `${part.words}, ${part.value}` : part.words;
        if (element.textContent !== words) element.textContent = words;
        return;
    }
    // How many of a thing a slot has belongs to its name: a reader may leave a description out.
    const count = part.role === "button" && /^\d+$/.test(part.value ?? "");
    set(element, "aria-label", count ? `${part.words}, ${part.value}` : part.words);
    set(element, "aria-valuetext", part.role === "button" ? undefined : part.value);
    set(element, "aria-description", part.role === "button" && !count ? part.value : undefined);
    set(element, "aria-disabled", part.enabled ? undefined : true);
    set(element, "aria-pressed", part.role === "button" && part.chosen ? true : undefined);
    set(element, "aria-checked", part.role === "switch" ? part.now === 1 : undefined);
    set(element, "aria-valuemin", part.low);
    set(element, "aria-valuemax", part.high);
    set(element, "aria-valuenow", part.role === "switch" ? undefined : part.now);
}

// Say what the screen says now, all of it.
export function say(text) {
    const spoken = JSON.parse(text);
    const scale = canvas.clientWidth / canvas.width;
    const here = new Set(spoken.parts.map((part) => part.id));
    let before = null;
    moving = true;
    try {
        // What is gone goes first: an element that has to move for it would lose the focus.
        for (const [id, element] of parts) {
            if (here.has(id)) continue;
            element.remove();
            parts.delete(id);
        }
        for (const part of spoken.parts) {
            let element = parts.get(part.id);
            if (element?.dataset.role !== part.role) {
                element?.remove();
                element = make(part);
                parts.set(part.id, element);
            }
            tell(element, part, scale);
            const next = before ? before.nextSibling : layer.firstChild;
            if (next !== element) layer.insertBefore(element, next);
            before = element;
        }
        set(layer, "role", spoken.menu === null ? "group" : "dialog");
        set(layer, "aria-label", spoken.menu ?? document.title);
        const stands = parts.get(spoken.writing ?? spoken.focus);
        if (stands && (stands !== stood || spoken.writing && document.activeElement !== stands)) {
            // An input that takes the focus by itself has its caret at the end.
            stands.focus({preventScroll: true});
        } else if (!spoken.writing && layer.contains(document.activeElement)
            && document.activeElement.localName === "input" && !stands) {
            document.activeElement.blur();
        }
        stood = stands;
    } finally { moving = false; }
}
