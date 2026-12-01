"""Serve the built SDK game and its product endpoint on loopback."""
from functools import partial
from html import escape
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import subprocess
import tempfile


PAGE = """<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Thrum</title>
<style>
html, body { margin: 0; width: 100%; height: 100%; background: #080c16; overflow: hidden; }
canvas { display: block; width: 100%; height: 100%; }
output { color: white; position: absolute; top: 1rem; left: 1rem; }
</style>
<canvas id="game" aria-label="Game"></canvas><output id="error"></output>
<script type="module">
import init from "./game.js";
window.thrumStore = __THRUM_ASSET_ORIGIN__;
const canvas = document.querySelector("#game");
const fail = (error) => { document.querySelector("#error").textContent = String(error); };
const size = () => {
    const width = Math.max(1, Math.round(canvas.clientWidth * devicePixelRatio));
    const height = Math.max(1, Math.round(canvas.clientHeight * devicePixelRatio));
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
};
size();
try {
    const wasm = await init();
    window.thrumExports = Object.keys(wasm);
    if (typeof wasm.main === "function") wasm.main();
} catch (error) { fail(error); }
function frame(now) {
    try {
        size();
        if (window.thrumError) throw window.thrumError;
        if (!window.thrumManual) window.thrum?.frame(now);
        if (document.pointerLockElement === canvas && !window.thrum?.wantsPointer()) {
            document.exitPointerLock();
        }
        requestAnimationFrame(frame);
    } catch (error) { fail(error); }
}
requestAnimationFrame(frame);
for (const [name, down] of [["keydown", true], ["keyup", false]]) {
    addEventListener(name, (event) => {
        if (window.thrum?.key(event.code, down, event.timeStamp)) event.preventDefault();
    });
}
let acquiringButton;
function releaseInput() {
    acquiringButton = undefined;
    window.thrum?.focusLost();
}
addEventListener("blur", releaseInput);
canvas.addEventListener("mousedown", (event) => {
    if (window.thrum?.wantsPointer() && document.pointerLockElement !== canvas) {
        acquiringButton = event.button;
        canvas.requestPointerLock()?.catch(fail);
        event.preventDefault();
        return;
    }
    window.thrum?.pointer(3, event.button, 1);
});
addEventListener("mouseup", (event) => {
    if (event.button === acquiringButton) {
        acquiringButton = undefined;
        event.preventDefault();
        return;
    }
    window.thrum?.pointer(3, event.button, 0);
});
document.addEventListener("pointerlockchange", () =>
    window.thrum?.pointer(2, document.pointerLockElement === canvas ? 1 : 0, 0));
canvas.addEventListener("mousemove", (event) => {
    window.thrum?.pointer(0, event.offsetX * devicePixelRatio, event.offsetY * devicePixelRatio);
    if (document.pointerLockElement === canvas) window.thrum?.pointer(1, event.movementX, event.movementY);
});
document.addEventListener("visibilitychange", () => {
    if (document.hidden) releaseInput();
    window.thrum?.visible(!document.hidden, performance.now());
});
</script>
</html>
"""


def serve(wasm, store, scene=None):
    with tempfile.TemporaryDirectory(prefix="play-web-", dir=wasm.parent) as path:
        root = Path(path)
        subprocess.run(["wasm-bindgen", "--target", "web", "--out-name", "game",
                        "--out-dir", root, wasm], check=True)
        page = PAGE.replace("__THRUM_ASSET_ORIGIN__", json.dumps(store))
        if scene is not None:
            page = page.replace('<canvas id="game"', f'<canvas id="game" data-scene="{escape(scene)}"')
        (root / "index.html").write_text(page)
        handler = partial(SimpleHTTPRequestHandler, directory=root)
        with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
            print(f"THRUM_GAME_URL=http://127.0.0.1:{server.server_port}/", flush=True)
            server.serve_forever()
