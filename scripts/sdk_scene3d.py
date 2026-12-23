#!/usr/bin/env python3
"""Look at a small 3D game of the public SDK through the installed tool, offscreen Metal or Chrome.

`sdk_scene3d.py <offscreen|chrome-webgpu> --output FOLDER` installs the tool from this checkout's
HEAD, makes the fixture game and drives it by MCP: a followed character, a look first spawned at
tick 90 or so, a frame function's offset, an input and an edit, each read back from the entities and from
the pixels of a submitted picture. It opens no window: Chrome runs headless. Run it inside
`lock gpu` (offscreen) or `lock chrome` (chrome-webgpu).
"""
import argparse
import json
import math
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile

from run_v1_showcase import read_png
from sdk_mcp import Mcp
from sdk_outside_game import ROOT, installed, run

FIXTURE = ROOT / "tests/fixtures/game-sdk/scene3d"
# Ticks before the rules plant the post.
EARLY = 80
# The fixture camera: this far above and behind the character, looking at it.
OFFSET = (0.0, 3.0, 9.0)
FOV = math.radians(40.0)
BINDGEN = {"wasm-bindgen", "js-sys", "web-sys", "wasm-bindgen-futures", "wasm-bindgen-macro",
           "wasm-bindgen-macro-support", "wasm-bindgen-shared"}


def pixel(point, character, extent):
    """Where the fixture's camera shows a world point, in pixels from the top left."""
    eye = [c + o for c, o in zip(character, OFFSET)]
    back = [o / math.hypot(*OFFSET) for o in OFFSET]
    up = (0.0, back[2], -back[1])
    away = [p - e for p, e in zip(point, eye)]
    depth = -sum(a * b for a, b in zip(away, back))
    scale = extent[1] / 2 / math.tan(FOV / 2) / depth
    return (extent[0] / 2 + away[0] * scale,
            extent[1] / 2 - sum(a * b for a, b in zip(away, up)) * scale)


def hue(path, extent, at):
    """The colour that leads by far in a 5 by 5 patch, or none."""
    width, height, stride, pixels = read_png(path)
    assert [width, height] == extent, (width, height, extent)
    patch = [pixels[(y * width + x) * stride:][:3]
             for y in range(int(at[1]) - 2, int(at[1]) + 3) for x in range(int(at[0]) - 2, int(at[0]) + 3)]
    mean = [sum(p[c] for p in patch) / len(patch) for c in range(3)]
    lead, second = sorted(mean, reverse=True)[:2]
    names = ("red", "green", "blue")
    return names[mean.index(lead)] if lead > 60 and lead > 1.35 * second else f"none {mean}"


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


def serve(tool, game, env, output, target):
    with (output / f"{target}-stderr.log").open("w") as stderr, \
            (output / f"{target}-transcript.jsonl").open("w") as transcript:
        child = subprocess.Popen([tool, "mcp"], cwd=game, env=env, stdin=subprocess.PIPE,
                                 stdout=subprocess.PIPE, stderr=stderr, start_new_session=True)
        try:
            drive(Mcp(child, transcript), output, target)
            child.stdin.close()
            assert child.wait(timeout=30) == 0
        finally:
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGTERM)
                child.wait(timeout=10)


def drive(mcp, output, target):
    assert mcp.request("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                      "clientInfo": {"name": "scene3d", "version": "1"}})
    mcp.request("notifications/initialized", notify=True)
    record = {"start": mcp.tool("start", target=target)}

    def models():
        """Each entity that shows a model: its position and the model."""
        rows = mcp.tool("entities", group={"by": "component", "name": "Model"},
                        components=["Transform3d", "Model"], limit=10)["result"]
        return [(row["entity"], [row["components"]["Transform3d"]["position"][axis] for axis in "xyz"],
                 row["components"]["Model"]) for row in rows]

    def picture(label, seen, **arguments):
        """Take a picture and check the colour at each world point, given where the hero stands."""
        reply, png = mcp.tool("picture", **arguments)
        path = output / f"{label}.png"
        path.write_bytes(png)
        extent = reply["result"]["extent"]
        hero = next(at for _, at, model in models() if model["solid"]["$variant"] == "Capsule")
        found = {str(point): hue(path, extent, pixel(point, hero, extent)) for point, _ in seen}
        record[label] = {"reply": reply, "hero": hero, "found": found}
        (output / "record.json").write_text(json.dumps(record, indent=1) + "\n")
        for point, colour in seen:
            assert found[str(point)] == colour, (label, point, colour, found)
        return reply

    post = (2.0, 1.0, 0.0)
    picture("first", [((0.0, 0.0, 0.0), "red"), (post, "green")])
    assert [model["solid"]["$variant"] for _, _, model in models()] == ["Capsule"]
    mcp.tool("time", operation="step", ticks=EARLY)
    # Every picture is green there until the post stands in the world, and blue from that very tick,
    # a metre above where the world has it.
    planted = []
    for index in range(20):
        reply, png = mcp.tool("picture", step=1)
        (output / "late.png").write_bytes(png)
        planted = [row for row in models() if row[2]["solid"]["$variant"] == "Cuboid"]
        extent = reply["result"]["extent"]
        colour = hue(output / "late.png", extent, pixel(post, (0.0, 0.0, 0.0), extent))
        assert colour == ("blue" if planted else "green"), (index, colour, planted)
        if planted:
            break
    entity, at, model = planted[0]
    red, green, blue, _ = model["material"]["color"]["0"]
    assert at == [2.0, 0.0, 0.0] and blue > 2 * max(red, green), (at, model)

    # The camera goes with the character.
    mcp.tool("input", seat=0, map="Walk", field="go", edit={"kind": "steer", "x": -1}, ticks=60)
    mcp.tool("time", operation="step", ticks=60)
    hero = next(at for _, at, model in models() if model["solid"]["$variant"] == "Capsule")
    assert hero[0] < -4, hero
    picture("walked", [(tuple(hero), "red"), ((-0.0, -1.0, 0.0), "green")])

    # The status says what each part of the look became on this device, and why when it differs.
    look = mcp.tool("status")["result"]["look"]
    record["look"] = look
    parts = {part["part"]: part for part in look["parts"]}
    assert parts.pop("edges")["chosen"] in ("MetalFX", "TAAU"), look
    assert parts["reflections"]["chosen"] != "off", look
    assert all(part["why"] or part["asked"] == part["chosen"] for part in parts.values()), look
    assert look["lamps"] == {"shown": 0, "left_out": 0, "most": 64}, look

    # An agent moves, turns and recolours what it sees.
    for name, field, value in (("Transform3d", ["position", "x"], -2.0),
                               ("Transform3d", ["rotation"], {"turn": 45.0}),
                               ("Model", ["material", "metal"], False)):
        mcp.tool("edit", operation="component", entity=entity, name=name, field=field, value=value)
    turned = mcp.tool("entity", entity=entity, components=["Transform3d"])
    assert abs(turned["result"]["components"]["Transform3d"]["rotation"]["turn"] - 45.0) < 0.1, turned
    costs = picture("edited", [((-2.0, 1.0, 0.0), "blue")], costs=True, step=1)["costs"]
    record["costs"] = costs
    assert costs["host"]["tick"]["ns"] > 0, costs
    (output / "record.json").write_text(json.dumps(record, indent=1) + "\n")
    assert mcp.tool("log")["errors"] == []
    assert mcp.tool("stop")["stopped"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=("offscreen", "chrome-webgpu"))
    parser.add_argument("--output", type=Path, required=True)
    arguments = parser.parse_args()
    output = arguments.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="thrum-sdk-scene3d-", dir="/private/tmp") as work:
        work = Path(work)
        log = output / "build.log"
        log.unlink(missing_ok=True)
        tool, _, env, wasm = installed(work, log)
        paths = [env["PATH"]] + ([str(Path(wasm).parent)] if wasm else [])
        env["PATH"] = os.pathsep.join([*paths, "/usr/bin", "/bin"])
        game = work / "yard"
        run(log, [tool, "new", game, "--template", "top-down"], work, env)
        for stem in ("lib", "rules"):
            shutil.copyfile(FIXTURE / f"{stem}.rs.in", game / "src" / f"{stem}.rs")
        run(log, ["cargo", "generate-lockfile", "--offline"], game, env)
        pin_bindgen(game / "Cargo.lock")
        serve(tool, game, env, output, arguments.target)
    print(f"3D scene on {arguments.target}: looks, camera, input and edits read back from {output}")


if __name__ == "__main__":
    main()
