#!/usr/bin/env python3
"""Drive the installed tool's frame cost reports on a small 2D game, offscreen Metal or Chrome.

`prepare <target>` installs the tool from this checkout's HEAD, makes the fixture game and builds
it, without a lock. `run <target>` drives it by MCP and saves every reply, picture and report
under the evidence folder; run it inside `lock gpu` (offscreen) or `lock chrome` (chrome-webgpu).
The offline check is `.orchestrate/evidence/GAME-SDK/WP85/check.py`.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lease_build  # noqa: E402
from sdk_mcp import Mcp  # noqa: E402
from sdk_outside_game import ROOT, installed, run  # noqa: E402

EVIDENCE = ROOT / ".orchestrate/evidence/GAME-SDK/WP85"
FIXTURE = ROOT / "tests/fixtures/game-sdk/frame-costs"
TARGETS = {"offscreen": "mac-costs", "chrome-webgpu": "chrome-costs"}
# The rule's baseline work and the raised work an agent sets through `edit`.
LOOPS = (20_000, 400_000)


def work(target):
    return Path("/private/tmp") / f"thrum-wp85-{target}"


def prepare(target):
    folder = work(target)
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir()
    output = EVIDENCE / TARGETS[target]
    output.mkdir(parents=True, exist_ok=True)
    log = output / "build.log"
    log.unlink(missing_ok=True)
    tool, revision, env, wasm = installed(folder, log)
    env["CARGO_TARGET_DIR"] = str(folder / "game-target")
    paths = [env["PATH"]] + ([str(Path(wasm).parent)] if wasm else [])
    env["PATH"] = os.pathsep.join([*paths, "/usr/bin", "/bin"])
    game = folder / "costs"
    run(log, [tool, "new", game, "--template", "2d"], folder, env)
    for stem in ("lib", "rules"):
        shutil.copyfile(FIXTURE / f"{stem}.rs.in", game / "src" / f"{stem}.rs")
    mode = "--offscreen" if target == "offscreen" else "--web"
    if target != "offscreen":
        # A new game resolves the newest wasm-bindgen; keep the engine's, which the web tool matches.
        run(log, ["cargo", "generate-lockfile", "--offline"], game, env)
        pin_bindgen(game / "Cargo.lock")
        run(log, ["cargo", "metadata", "--offline", "--format-version", "1"], game, env)
    try:
        lease_build.prebuild([tool, "run", mode], game, env, folder / "prebuild.jsonl")
    except RuntimeError as error:  # The run builds it then, inside its lock.
        with log.open("a") as sink:
            sink.write(f"prebuild skipped: {error}\n")
    (folder / "state.json").write_text(json.dumps(
        {"tool": str(tool), "revision": revision, "env": env, "game": str(game)}))
    print(f"prepared {target} at {revision}")


BINDGEN = {"wasm-bindgen", "js-sys", "web-sys", "wasm-bindgen-futures", "wasm-bindgen-macro",
           "wasm-bindgen-macro-support", "wasm-bindgen-shared"}


def pin_bindgen(game_lock):
    """Give the game the engine's wasm-bindgen family; cargo cannot step the coupled crates down."""
    def split(text):
        head, *rest = text.split("\n[[package]]\n")
        return head, rest

    def name(block):
        return block.split('"', 2)[1]

    engine = {name(block): block for block in split((ROOT / "Cargo.lock").read_text())[1]
              if name(block) in BINDGEN}
    head, rest = split(game_lock.read_text())
    game_lock.write_text("\n[[package]]\n".join([head, *(engine.get(name(b), b) for b in rest)]))


def with_rocks(game):
    """The variant with a second sheet and two rocks drawn from it."""
    art = game / "assets" / "rocks"
    art.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(FIXTURE / "rocks.png", art / "rocks.png")
    shutil.copyfile(FIXTURE / "rocks.sheet.ron", art / "rocks.sheet.ron")
    rules = game / "src" / "rules.rs"
    rules.write_text((FIXTURE / "rules.rs.in").read_text() + "\n" + (FIXTURE / "rocks.rs.in").read_text())
    lib = (FIXTURE / "lib.rs.in").read_text()
    lib = lib.replace("rules::prefabs(game)", "rules::rocks(rules::prefabs(game))")
    lib = lib.replace("scene.on_enter(rules::crowd);", "scene.on_enter((rules::crowd, rules::rubble));")
    (game / "src" / "lib.rs").write_text(lib)


class Session:
    def __init__(self, mcp, output, target):
        self.mcp, self.output, self.target = mcp, output, target
        self.rows = {}

    def picture(self, label, **arguments):
        load = os.getloadavg()
        start = time.monotonic()
        reply, png = self.mcp.tool("picture", **arguments)
        elapsed = (time.monotonic() - start) * 1000
        (self.output / f"{label}.png").write_bytes(png)
        row = {"arguments": arguments, "reply": reply, "picture": f"{label}.png",
               "round_trip_ms": elapsed, "load": list(load)}
        if "costs" in reply:
            (self.output / f"{label}.costs.json").write_text(json.dumps(reply["costs"], indent=1))
        self.rows[label] = row
        return reply

    def status(self):
        return self.mcp.tool("status")


def started(mcp, target, record=None):
    assert mcp.request("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                      "clientInfo": {"name": "wp85", "version": "1"}})
    mcp.request("notifications/initialized", notify=True)
    arguments = {"target": target}
    if record:
        arguments["record"] = record
    return mcp.tool("start", **arguments)


def spawn(mcp, prefab, count):
    return [mcp.tool("edit", operation="spawn", prefab=prefab) for _ in range(count)]


def drive(mcp, output, target, record):
    session = Session(mcp, output, target)
    start = started(mcp, target, record)
    run = {"target": target, "start": start}
    mcp.tool("time", operation="step", ticks=3)
    run["baseline_status"] = session.status()
    # A normal picture before costs: the game keeps no cost work until asked.
    session.picture("plain-first", step=1)
    run["idle_status"] = session.status()
    session.picture("baseline", costs=True, step=1)
    # A held tick: a plain picture and a costs picture of the same commit, nothing stepped.
    run["held_before"] = session.status()
    session.picture("held-plain")
    session.picture("held-costs", costs=True)
    run["held_after"] = session.status()
    # 1. The rule given more work.
    run["work_edit"] = mcp.tool("edit", operation="resource", name="Work", field=["loops"],
                                value=LOOPS[1])
    session.picture("more-work", costs=True, step=1)
    mcp.tool("edit", operation="resource", name="Work", field=["loops"], value=LOOPS[0])
    session.picture("less-work", costs=True, step=1)
    # 2. Twice the sprites: as many dots again as the baseline drew rows.
    rows = session.rows["baseline"]["reply"]["costs"]["sprites"]["world_rows"]
    run["dots"] = spawn(mcp, "dot", rows)
    session.picture("twice-sprites", costs=True, step=1)
    # 3. A stack of three full-screen veils.
    run["veils"] = spawn(mcp, "veil", 3)
    session.picture("veils", costs=True, step=1)
    # Read one report again by session and submission, and ask for an expired one.
    first = session.rows["baseline"]["reply"]["result"]
    run["unknown"] = mcp.tool("frame_costs", refused=True, session=10_000_000 + first["session"],
                              submission=first["submission"])
    last = session.rows["veils"]["reply"]["result"]
    run["reread"] = mcp.tool("frame_costs", session=last["session"], submission=last["submission"])
    run["stop_costs"] = mcp.tool("frame_costs", operation="stop")
    run["final_status"] = session.status()
    assert mcp.tool("stop")["stopped"]
    run["pictures"] = session.rows
    return run


def drive_rocks(mcp, output, target):
    session = Session(mcp, output, target)
    run = {"start": started(mcp, target)}
    mcp.tool("time", operation="step", ticks=3)
    session.picture("rocks", costs=True, step=1)
    run["rock"] = spawn(mcp, "rock", 1)
    session.picture("third-rock", costs=True, step=1)
    assert mcp.tool("stop")["stopped"]
    run["pictures"] = session.rows
    return run


def serve(tool, game, env, output, name, body):
    with (output / f"{name}-stderr.log").open("w") as stderr, \
            (output / f"{name}-transcript.jsonl").open("w") as transcript:
        child = subprocess.Popen([tool, "mcp"], cwd=game, env=env, stdin=subprocess.PIPE,
                                 stdout=subprocess.PIPE, stderr=stderr, start_new_session=True)
        try:
            result = body(Mcp(child, transcript))
            child.stdin.close()
            assert child.wait(timeout=30) == 0
            return result
        finally:
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGTERM)
                child.wait(timeout=10)


def replay(tool, game, env, output, tick):
    pictures = output / "replay"
    shutil.rmtree(pictures, ignore_errors=True)
    command = [tool, "trace", "costs.thrum-rec", "--tick", str(tick), "--costs",
               "--pictures", pictures, "--message-format=json"]
    load = os.getloadavg()
    start = time.monotonic()
    done = subprocess.run([str(part) for part in command], cwd=game, env=env, capture_output=True,
                          text=True, timeout=1500)
    (output / "replay-stderr.log").write_text(done.stderr)
    (output / "replay.json").write_text(done.stdout)
    assert done.returncode == 0, done.stderr[-3000:]
    return {"command": [str(part) for part in command[1:]], "ms": (time.monotonic() - start) * 1000,
            "load": list(load), "pictures": sorted(path.name for path in pictures.iterdir())}


CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
# Hide the timestamp-query feature from the page's adapter and device requests, keeping a way
# to read what the real adapter offered.
HIDE = """(() => {
  const real = Object.getOwnPropertyDescriptor(GPUAdapter.prototype, 'features').get;
  globalThis.__wp85Offered = (adapter) => [...real.call(adapter)].sort();
  Object.defineProperty(GPUAdapter.prototype, 'features', {get() {
    return new Set([...real.call(this)].filter((name) => name !== 'timestamp-query'));
  }});
  const request = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = function (descriptor) {
    if (descriptor && descriptor.requiredFeatures) {
      descriptor = {...descriptor, requiredFeatures:
        [...descriptor.requiredFeatures].filter((name) => name !== 'timestamp-query')};
    }
    return request.call(this, descriptor);
  };
})();"""
ADAPTER = """navigator.gpu.requestAdapter().then((adapter) => ({
  offered: __wp85Offered(adapter), shown: [...adapter.features].sort(),
  info: adapter.info && {vendor: adapter.info.vendor, architecture: adapter.info.architecture,
    device: adapter.info.device, description: adapter.info.description,
    fallback: adapter.info.isFallbackAdapter}}))"""


class Cdp:
    """Chrome's DevTools protocol over --remote-debugging-pipe."""

    def __init__(self, profile, log):
        # Chrome reads commands on fd 3 and writes replies on fd 4.
        read_end, self.writer = os.pipe()
        self.replies, write_end = os.pipe()

        # Python's own descriptors are not inherited; dup2 makes 3 and 4 inheritable, and
        # close_fds would close them again after this runs.
        def plumb():
            os.dup2(read_end, 3)
            os.dup2(write_end, 4)

        self.process = subprocess.Popen(
            [CHROME, f"--user-data-dir={profile}", "--remote-debugging-pipe", "--headless=new",
             "--no-first-run", "--no-default-browser-check", "--window-size=960,640",
             "--disable-backgrounding-occluded-windows", "about:blank"],
            stdin=subprocess.DEVNULL, stdout=log, stderr=log, close_fds=False,
            preexec_fn=plumb, start_new_session=True)
        os.close(read_end)
        os.close(write_end)
        self.serial = 0
        self.buffer = b""

    def send(self, method, session=None, **params):
        self.serial += 1
        message = {"id": self.serial, "method": method, "params": params}
        if session:
            message["sessionId"] = session
        os.write(self.writer, json.dumps(message).encode() + b"\0")
        end = time.monotonic() + 60
        while time.monotonic() < end:
            while b"\0" in self.buffer:
                raw, self.buffer = self.buffer.split(b"\0", 1)
                reply = json.loads(raw)
                if reply.get("id") == self.serial:
                    assert "error" not in reply, reply
                    return reply["result"]
            chunk = os.read(self.replies, 65536)
            if not chunk:
                raise RuntimeError("Chrome closed its DevTools pipe")
            self.buffer += chunk
        raise RuntimeError(f"no DevTools reply to {method}")

    def close(self):
        if self.process.poll() is None:
            os.killpg(self.process.pid, signal.SIGTERM)
            self.process.wait(timeout=20)
        os.close(self.writer)
        os.close(self.replies)


def hidden_timestamps(tool, game, env, output, folder):
    """A watched web game in our own Chrome whose page cannot see timestamp queries."""
    opened = folder / "opened.txt"
    opened.unlink(missing_ok=True)
    opener = folder / "opener"
    opener.write_text('#!/bin/sh\nprintf "%s\\n" "$1" >> "$WP85_OPENED"\n')
    opener.chmod(0o700)
    env = {**env, "THRUM_BROWSER": str(opener), "WP85_OPENED": str(opened)}
    profile = folder / "hidden-chrome"
    shutil.rmtree(profile, ignore_errors=True)
    result = {"reason": "Chrome on this Mac offers timestamp-query; a script the page loads first "
                        "hides it from the adapter and the device request"}
    with (output / "hidden-run.log").open("w") as run_log, \
            (output / "hidden-chrome.log").open("w") as chrome_log:
        server = subprocess.Popen([tool, "run", "--web"], cwd=game, env=env, stdin=subprocess.DEVNULL,
                                  stdout=run_log, stderr=subprocess.STDOUT, start_new_session=True)
        cdp = None
        try:
            end = time.monotonic() + 1200

            def page():
                if opened.exists() and opened.read_text().strip():
                    return opened.read_text().split()
                printed = (output / "hidden-run.log").read_text()
                return [line.split("=", 1)[1] for line in printed.splitlines()
                        if line.startswith("THRUM_GAME_URL=")]

            while not page():
                assert server.poll() is None, (output / "hidden-run.log").read_text()[-3000:]
                assert time.monotonic() < end, "thrum run --web opened no page"
                time.sleep(1)
            urls = page()
            result["opened"] = urls
            cdp = Cdp(profile, chrome_log)
            page = next(target for target in cdp.send("Target.getTargets")["targetInfos"]
                        if target["type"] == "page")
            session = cdp.send("Target.attachToTarget", targetId=page["targetId"],
                               flatten=True)["sessionId"]
            cdp.send("Page.enable", session)
            cdp.send("Page.addScriptToEvaluateOnNewDocument", session, source=HIDE)
            cdp.send("Page.navigate", session, url=urls[0])
            time.sleep(5)
            adapter = cdp.send("Runtime.evaluate", session, expression=ADAPTER, awaitPromise=True,
                               returnByValue=True)["result"]["value"]
            result["adapter"] = adapter
            assert "timestamp-query" not in adapter["shown"], adapter
            result["attached"] = serve(tool, game, env, output, "hidden",
                                       lambda mcp: drive_hidden(mcp, output))
        finally:
            if cdp:
                cdp.close()
            if server.poll() is None:
                os.killpg(server.pid, signal.SIGTERM)
                server.wait(timeout=30)
    result["reports"] = {label: row["reply"]["costs"]
                         for label, row in result["attached"]["pictures"].items()}
    return result


def drive_hidden(mcp, output):
    assert mcp.request("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                      "clientInfo": {"name": "wp85", "version": "1"}})
    mcp.request("notifications/initialized", notify=True)
    run = {"start": mcp.tool("start", target="attach", wait_ms=120000)}
    mcp.tool("time", operation="pause")
    session = Session(mcp, output, "hidden")
    session.picture("hidden-baseline", costs=True, step=1)
    run["veils"] = spawn(mcp, "veil", 3)
    session.picture("hidden-veils", costs=True, step=1)
    run["status"] = session.status()
    assert mcp.tool("stop")
    run["pictures"] = session.rows
    return run


def run_target(target):
    state = json.loads((work(target) / "state.json").read_text())
    tool, env, game = state["tool"], state["env"], Path(state["game"])
    output = EVIDENCE / TARGETS[target]
    for stale in output.glob("*.png"):
        stale.unlink()
    # Start from the base fixture, whatever an earlier run left.
    shutil.rmtree(game / "assets" / "rocks", ignore_errors=True)
    for stem in ("lib", "rules"):
        shutil.copyfile(FIXTURE / f"{stem}.rs.in", game / "src" / f"{stem}.rs")
    record = "costs.thrum-rec" if target == "offscreen" else None
    if record:
        (game / record).unlink(missing_ok=True)
    result = {"cli": state["revision"], "target": target, "machine": os.uname().machine}
    result["main"] = serve(tool, game, env, output, "main",
                           lambda mcp: drive(mcp, output, target, record))
    if record:
        held = result["main"]["pictures"]["held-costs"]["reply"]["result"]["newer_tick"]
        result["replay"] = replay(tool, game, env, output, held)
        result["replay"]["tick"] = held
    if target == "chrome-webgpu":
        result["without_timestamps"] = hidden_timestamps(tool, game, env, output, work(target))
    with_rocks(game)
    result["rocks"] = serve(tool, game, env, output, "rocks",
                            lambda mcp: drive_rocks(mcp, output, target))
    sheet = FIXTURE / "rocks.png"
    result["rocks"]["sheet_png"] = sheet.name
    (output / "run.json").write_text(json.dumps(result, indent=1))
    print(f"saved {output / 'run.json'}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("phase", choices=("prepare", "run"))
    parser.add_argument("target", choices=tuple(TARGETS))
    args = parser.parse_args()
    (prepare if args.phase == "prepare" else run_target)(args.target)


if __name__ == "__main__":
    main()
