#!/usr/bin/env python3
"""Look at a game with twenty glTF props through the installed tool, offscreen Metal or Chrome.

`sdk_models.py <offscreen|chrome-webgpu> --output FOLDER [--work FOLDER]` installs the tool from this
checkout's HEAD, makes the fixture game, writes its props with `model_props.py` and drives it by MCP:
half of the props move and half stand still, a thousand more crates take no more draws, a rule and
a frame function change what plays, saves of an image, a shape and a size show in the running game,
and a save that breaks its format does not stop it. It opens no window: Chrome runs headless. Run it
inside `lock gpu` (offscreen) or `lock chrome` (chrome-webgpu). `--work` keeps the installed tool and
the game for the next run.
"""
import argparse
import json
import math
import os
from pathlib import Path
import shutil
import tempfile
import time

import model_props
from run_v1_showcase import read_png
from sdk_outside_game import ROOT, run
from sdk_session import pin_bindgen, serve, started, tool_for

FIXTURE = ROOT / "tests/fixtures/game-sdk/models3d"
EYE, TARGET, FOV = (0.0, 11.5, 9.5), (0.0, 0.3, 0.0), math.radians(45.0)
MOVING = [make.__name__ for make in model_props.MOVING]
# Where to look for a prop that is not over its own place: across, and up.
CLOTH = {"flag": (0.55, 1.35)}
NAMES = [make.__name__ for make in model_props.STILL + model_props.MOVING]


def pixel(point, extent):
    """Where the fixture's camera shows a world point, in pixels from the top left."""
    ahead = [t - e for t, e in zip(TARGET, EYE)]
    length = math.hypot(*ahead)
    ahead = [a / length for a in ahead]
    up = (0.0, -ahead[2], ahead[1])
    away = [p - e for p, e in zip(point, EYE)]
    depth = sum(a * b for a, b in zip(away, ahead))
    scale = extent[1] / 2 / math.tan(FOV / 2) / depth
    return extent[0] / 2 + away[0] * scale, extent[1] / 2 - sum(a * b for a, b in zip(away, up)) * scale


def place(name):
    index = NAMES.index(name)
    return index % 5 * 2 - 4, index // 5 * 3 - 5


class Picture:
    def __init__(self, path):
        self.width, self.height, self.stride, self.pixels = read_png(path)

    def patch(self, name, height=0.7, reach=0.045):
        """The pixels around a height above the place of a prop."""
        x, z = place(name)
        across, height = CLOTH.get(name, (0.0, height))
        left, top = pixel((x + across, height, z), (self.width, self.height))
        half = int(self.height * reach)
        return [self.pixels[(y * self.width + x) * self.stride:][:3]
                for y in range(int(top) - half, int(top) + half)
                for x in range(int(left) - half, int(left) + half)]

    def mean(self, name, **where):
        patch = self.patch(name, **where)
        return [sum(p[c] for p in patch) / len(patch) for c in range(3)]


def changed(before, after, name):
    """The share of a prop's pixels that changed by a visible step."""
    pairs = list(zip(before.patch(name), after.patch(name)))
    return sum(max(abs(a - b) for a, b in zip(p, q)) > 24 for p, q in pairs) / len(pairs)


def unsound():
    """A door whose clip moves a node that the file does not have."""
    door = model_props.door()
    door.doc["animations"][0]["channels"][0]["target"]["node"] = 99
    return door


def drive(mcp, game, output, target, stderr):
    record = {"start": started(mcp, target), "load": {}}
    props = game / "assets/props"

    def picture(label, **arguments):
        reply, png = mcp.tool("picture", **arguments)
        path = output / f"{label}.png"
        path.write_bytes(png)
        return Picture(path)

    def models():
        return mcp.tool("status")["result"]["assets"]["models"]

    def shows(label, seen, save, limit=240):
        """Save an edit and time how long the running game takes to show it."""
        record["load"][label] = os.getloadavg()
        start = time.monotonic()
        save()
        while True:
            try:
                now = picture(label)
            except (AssertionError, KeyError):  # The tool answers so while it changes the game.
                now = None
            if now and seen(now):
                record[f"{label} shows after"] = round(time.monotonic() - start, 2)
                return now
            assert time.monotonic() - start < limit, f"{label} never showed"
            time.sleep(0.05)

    mcp.tool("time", operation="step", ticks=30)
    first = picture("first")
    record["models"] = models()
    assert record["models"]["shown"] == 20, record["models"]
    # 0.6 seconds on, no clip is at a moment that looks like the first.
    mcp.tool("time", operation="step", ticks=18)
    second = picture("second")
    moved = {name: round(changed(first, second, name), 3) for name in NAMES}
    # The screen opens the door once on its own clock, so either picture may find it on its way. The
    # edges of a still prop shimmer a little from one picture to the next.
    moves = {name: moved.pop(name) for name in MOVING}
    door = moves.pop("door")
    record["moved"] = {"moving": moves, "still": moved, "door": door}
    assert min(moves.values()) > 2 * max(moved.values()), record["moved"]

    # A rule blends the worm into its other clip.
    mcp.tool("edit", operation="resource", name="Mood", field=["dancing"], value=True)
    mcp.tool("time", operation="step", ticks=16)
    picture("dancing")

    # A save that no reader could use is refused by name, and the running game keeps its last door.
    def told(words):
        until = time.monotonic() + 60
        while words not in stderr.read_text():
            assert time.monotonic() < until, f"the tool never said {words!r}: {stderr.read_text()[-2000:]}"
            time.sleep(0.05)

    unsound().write(props / "door.glb")
    told("clip 'Open' moves node 99")
    refused = mcp.request("tools/call", {"name": "reload", "arguments": {}})
    record["unsound"] = json.dumps(refused)
    assert "props/door" in record["unsound"] and "not of one export" in record["unsound"], record["unsound"]
    model_props.door().write(props / "door.glb")
    # A clip that changes something Thrum does not animate leaves a door that still shows.
    pointer = model_props.door()
    pointer.doc["animations"][0]["channels"][0]["target"] = {
        "path": "pointer", "extensions": {"KHR_animation_pointer": {"pointer": "/materials/0/emissiveFactor"}}}
    pointer.write(props / "door.glb")
    told("so what else clip 'Open' changes is left out")
    assert models()["shown"] == 20, models()
    model_props.door().write(props / "door.glb")

    # A thousand more crates are a thousand more copies in the same draws.
    before = models()
    mcp.tool("edit", operation="resource", name="Crowd", field=["crates"], value=1000)
    mcp.tool("time", operation="step", ticks=2)
    picture("crowd")
    crowd = models()
    record["crowd"] = {"before": before, "after": crowd}
    assert crowd["shown"] == before["shown"] + 1000, crowd
    assert crowd["main_draws"] == before["main_draws"], (before, crowd)
    mcp.tool("log")

    def blue(now):
        red, _, blue = now.mean("crate", height=0.5, reach=0.02)
        return blue > 1.3 * red

    paint = ((40, 70, 190), (25, 45, 120))
    shows("texture", blue, lambda: model_props.crate(paint).write(props / "crate.glb"))

    def tall(now):
        red, _, blue = now.mean("crate", height=1.6, reach=0.015)
        return blue > 1.3 * red

    shows("taller", tall, lambda: model_props.crate(paint, 2.0).write(props / "crate.glb"))
    # Rules measure a model by its constant, which the next build of the game carries.
    start = time.monotonic()
    record["reload"] = mcp.tool("reload")
    record["reload"]["seconds"] = round(time.monotonic() - start, 2)
    art = (game / "src/art.rs").read_text()
    assert '"props/crate", [-0.5, 0.0, -0.5], [0.5, 2.0, 0.5]' in art, art[:1500]
    try:
        after = models()
    except AssertionError:  # On the web the page before the reload may still hold the connection.
        time.sleep(1)
        after = models()
    assert after["shown"] == 1020, after
    said = stderr.read_text()
    record["notes"] = [line for line in said.splitlines() if "props/cup" in line]
    assert len(record["notes"]) == 1 and "clearcoat" in record["notes"][0], record["notes"]
    assert mcp.tool("stop")["stopped"]
    (output / "record.json").write_text(json.dumps(record, indent=1) + "\n")
    return record


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=("offscreen", "chrome-webgpu"))
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--work", type=Path)
    arguments = parser.parse_args()
    output = arguments.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="thrum-sdk-models-", dir="/private/tmp") as made:
        work = arguments.work.resolve() if arguments.work else Path(made)
        work.mkdir(parents=True, exist_ok=True)
        log = output / "build.log"
        kept = work / "tool.json"
        if kept.is_file():
            tool, changed, dropped = json.loads(kept.read_text())
            env = {key: value for key, value in os.environ.items() if key not in dropped} | changed
        else:
            tool, env = tool_for(work, log)
            # The file keeps what the tool needs changed, and nothing else the caller's shell holds.
            changed = {key: value for key, value in env.items() if os.environ.get(key) != value}
            dropped = [key for key in os.environ if key not in env]
            kept.write_text(json.dumps([str(tool), changed, dropped]))
        game = work / "props"
        shutil.rmtree(game, ignore_errors=True)
        # A cooked file is not cooked again, and what it lacks is not told again.
        shutil.rmtree(Path(env["CARGO_TARGET_DIR"]) / "sdk/props", ignore_errors=True)
        run(log, [tool, "new", game, "--template", "top-down"], work, env)
        for stem in ("lib", "rules"):
            shutil.copyfile(FIXTURE / f"{stem}.rs.in", game / "src" / f"{stem}.rs")
        model_props.write(game / "assets/props")
        run(log, ["cargo", "generate-lockfile", "--offline"], game, env)
        pin_bindgen(game / "Cargo.lock")
        name = arguments.target
        record = serve(tool, game, env, output, name,
                       lambda mcp: drive(mcp, game, output, name, output / f"{name}-stderr.log"))
        # The same file stops a new start by name.
        unsound().write(game / "assets/props/door.glb")
        refused = run(log, [tool, "shot", output / "unsound.png"], game, env, expect=1)
        assert "door.glb:1:1: T0619" in refused, refused[-2000:]
        model_props.door().write(game / "assets/props/door.glb")
        # A name with no file is a compile error that offers the nearest.
        rules = game / "src/rules.rs"
        rules.write_text(rules.read_text().replace("props::CRATE,", "props::CRAET,", 1))
        refused = run(log, [tool, "check"], game, env, expect=1)
        assert "CRAET" in refused and "`CRATE`" in refused, refused[-2000:]
        (output / "missing.txt").write_text(refused)
    print(f"twenty props on {name}: {json.dumps(record['crowd']['after'])}, a texture after "
          f"{record['texture shows after']} s and a new size after {record['taller shows after']} s")


if __name__ == "__main__":
    main()
