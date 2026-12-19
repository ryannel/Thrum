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
    try:
        lease_build.prebuild([tool, "run", mode], game, env, folder / "prebuild.jsonl")
    except RuntimeError as error:  # The run builds it then, inside its lock.
        with log.open("a") as sink:
            sink.write(f"prebuild skipped: {error}\n")
    (folder / "state.json").write_text(json.dumps(
        {"tool": str(tool), "revision": revision, "env": env, "game": str(game)}))
    print(f"prepared {target} at {revision}")


def with_rocks(game):
    """The variant with a second sheet and two rocks drawn from it."""
    art = game / "assets" / "rocks"
    art.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(FIXTURE / "rocks.png", art / "rocks.png")
    shutil.copyfile(FIXTURE / "rocks.sheet.ron", art / "rocks.sheet.ron")
    rules = game / "src" / "rules.rs"
    rules.write_text((FIXTURE / "rules.rs.in").read_text() + "\n" + (FIXTURE / "rocks.rs.in").read_text())
    lib = (FIXTURE / "lib.rs.in").read_text()
    lib = lib.replace("rules::prefabs(", "rules::rocks(rules::prefabs(").replace(
        ".resource(rules::Work::default()),\n    )", ".resource(rules::Work::default()),\n    ))")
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
    run["expired"] = mcp.tool("frame_costs", refused=True, session=first["session"],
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


def run_target(target):
    state = json.loads((work(target) / "state.json").read_text())
    tool, env, game = state["tool"], state["env"], Path(state["game"])
    output = EVIDENCE / TARGETS[target]
    for stale in output.glob("*.png"):
        stale.unlink()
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
