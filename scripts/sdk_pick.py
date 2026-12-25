#!/usr/bin/env python3
"""Ask a running game what its pixels are, offscreen on Metal or in Chrome, through `thrum mcp`.

`sdk_pick.py <offscreen|chrome-webgpu|person> --output FOLDER [--work FOLDER]` makes the fixture games with this
checkout's tool, which put one of everything into a 3D scene and a 2D one, and asks for a pixel of each: a skinned
walker, a cut-out leaf and the hole beside it, a turning mill, smoke before a box, the ground's soil and its grass, a
decal, a trail, a line, a lamp's glow, the interface, a tile, a sprite and see-through shapes. The line of
Rust in each answer must be the one the fixture marks with a name. `person` moves a mouse over the game's
page instead, picks three moving things, reads the tools page beside it and films both. It opens no window:
Chrome runs headless. Run it inside `lock gpu` (offscreen) or `lock "gpu chrome"`. `--work` keeps the game.
"""
import argparse
from contextlib import nullcontext
import json
import math
import os
from pathlib import Path
import signal
import statistics
import subprocess
import sys
import tempfile
import time

import model_props
from run_v1_showcase import read_png
from sdk_outside_game import ROOT
from sdk_session import serve, started

FIXTURE = ROOT / "tests/fixtures/game-sdk/pick"
TOOL = ROOT / "target/debug/thrum"
EYE, TARGET, FOV = (0.0, 2.2, 9.0), (0.0, 1.0, 0.0), math.radians(45.0)


def seen(point, extent):
    """Where the yard's camera shows a world point, in pixels from the top left."""
    ahead = [t - e for t, e in zip(TARGET, EYE)]
    length = math.hypot(*ahead)
    ahead = [a / length for a in ahead]
    up = (0.0, -ahead[2], ahead[1])
    away = [p - e for p, e in zip(point, EYE)]
    scale = extent[1] / 2 / math.tan(FOV / 2) / sum(a * b for a, b in zip(away, ahead))
    return [int(extent[0] / 2 + away[0] * scale),
            int(extent[1] / 2 - sum(a * b for a, b in zip(away, up)) * scale)]


def laid(x, y, extent):
    """Where the board's camera, which shows exactly 24 by 18 units, has a place."""
    scale = min(extent[0] / 24, extent[1] / 18)
    return [int(extent[0] / 2 + x * scale), int(extent[1] / 2 - y * scale)]


def marked(name):
    """The file and line of the fixture that end in a name."""
    for stem in ("yard", "board"):
        for number, line in enumerate((FIXTURE / f"{stem}.rs.in").read_text().splitlines(), 1):
            if line.endswith(f"// @{name}"):
                yield {"file": f"src/rules/{stem}.rs", "line": number}


class Scene:
    def __init__(self, mcp, output, label):
        self.mcp, self.output, self.label = mcp, output, label
        self.record, self.took, self.wrong = {}, [], []

    def check(self, right, *what):
        """Keep what is wrong, so that one run tells everything."""
        if not right:
            self.wrong.append(f"{self.label}: {' '.join(map(str, what))[:900]}")
        return right

    def picture(self, **arguments):
        reply, png = self.mcp.tool("picture", **arguments)
        path = self.output / f"{self.label}.png"
        path.write_bytes(png)
        self.extent = reply["result"]["extent"]
        self.colours = read_png(path)

    def colour(self, at):
        width, _, stride, pixels = self.colours
        return list(pixels[(at[1] * width + at[0]) * stride:][:3])

    def pixel(self, name, at):
        started = time.monotonic()
        answer = self.mcp.tool("pixel", x=at[0], y=at[1])["result"]["identity"]
        self.took.append(time.monotonic() - started)
        self.record[name] = {"at": at, "answer": answer}
        (self.output / f"{self.label}.json").write_text(json.dumps(self.record, indent=1) + "\n")
        self.check(answer["known"], name, answer)
        return answer

    def expect(self, name, at, line=None, depth=0, **fields):
        """The thing `depth` places from the front at a pixel, and what must be true of it."""
        answer = self.pixel(name, at)
        things = answer["things"]
        if self.check(len(things) > depth, name, answer):
            thing = things[depth]
            self.check(not line or thing.get("made") in marked(line), name, "is of another line", answer)
            for field, value in fields.items():
                self.check(thing.get(field) == value, name, "has another", field, "than", value, answer)
        return answer


    def carried(self, game, names, edit):
        """Save an edit of the scene's rules, and find again what these pixels had, with its line and its files."""
        rules = game / f"src/rules/{self.label}.rs"
        before = {name: self.record[name] for name in names}
        written = rules.read_text()
        assert written.count(edit[0]) == 1, edit
        rules.write_text("//! Three lines more\n//! stand above all\n//! that was there.\n" + written.replace(*edit))
        try:
            reply = self.mcp.tool("reload")
            self.check(reply["world"] == "kept" and "code" in reply["reloaded"], "reload", reply)
            self.picture()
            for name, then in before.items():
                was = then["answer"]["things"][0]
                now = self.pixel(f"{name} after a reload", then["at"])["things"][0]
                for field in ("kind", "entity", "prefab", "asset", "file", "mesh", "material", "piece"):
                    self.check(now.get(field) == was.get(field), name, "lost its", field, now)
                self.check(now["made"] == dict(was["made"], before_reload=True), name, "was of", was["made"], now)
        finally:
            rules.write_text(written)


def position(mcp, component, transform):
    row, = mcp.tool("entities", group={"by": "component", "name": component},
                    components=[transform], limit=2)["result"]
    at = row["components"][transform]["position"]
    return row["entity"], [at[axis] for axis in "xyz" if axis in at]


def the_yard(mcp, output, game):
    yard = Scene(mcp, output, "yard")
    # Smoke rises, and a trail grows, from one picture to the next.
    for _ in range(4):
        yard.picture(step=15)
    extent = yard.extent
    walker, (x, _, z) = position(mcp, "Walker", "Transform3d")
    person = {"kind": "model", "entity": walker, "prefab": "walker", "file": "assets/person.glb"}
    cloak = yard.expect("cloak", seen((x, 1.0, z), extent), "walker", **person)
    yard.check("loak" in cloak["things"][0].get("mesh", ""), cloak)
    head = yard.expect("head", seen((x, 1.6, z), extent), "walker", **person)
    yard.check(head["things"][0].get("mesh") != cloak["things"][0].get("mesh"), head)

    # The box round somebody who walks is as they stand, for whoever points to see.
    frame = left, top, right, bottom = head["things"][0]["box"]
    tall = seen((x, 0, z), extent)[1] - seen((x, 1.8, z), extent)[1]
    yard.check(right - left < bottom - top < tall * 1.3, tall, head)
    # The cloak flies behind, and the box is round it too.
    worn = 0
    for step in range(40):
        at = seen((x - 0.7 + step % 10 * 0.155, 0.6 + step // 10 * 0.2, z), extent)
        front = yard.pixel(f"round {step}", at)["things"][0]
        if front.get("entity") == walker:
            worn += "loak" in front["mesh"]
            yard.check(left <= at[0] <= right and top <= at[1] <= bottom, at, "is outside", head["things"][0], front)
    yard.check(worn > 3, worn, "pixels of the cloak")

    # A card of leaves is only there where its picture is green, and the wall shows through the rest.
    left, top = seen((-3.45, 1.25, 0), extent)
    # Above the blades.
    right, bottom = seen((-2.55, 0.65, 0), extent)
    found, leaf = {"leaf": 0, "wall": 0}, None
    for step in range(48):
        at = [left + (right - left) * (step % 8) // 7, top + (bottom - top) * (step // 8) // 5]
        near = [yard.colour([at[0] + a, at[1] + b]) for a in (-2, 0, 2) for b in (-2, 0, 2)]
        green = all(g > r * 1.15 for r, g, _ in near)
        red = all(r > g * 1.6 for r, g, _ in near)
        if green or red:
            name = "leaf" if green else "wall"
            answer = yard.pixel(f"{name} {step}", at)
            front = answer["things"][0]
            expected = ("model", "assets/props/shrub.glb") if green else ("shape", None)
            yard.check((front["kind"], front.get("file")) == expected, name, yard.colour(at), answer)
            yard.check(front["made"] in marked("shrub" if green else "wall"), name, answer)
            found[name] += 1
            leaf = f"leaf {step}" if green else leaf
    yard.check(min(found.values()) >= 3, found)

    yard.expect("mill", seen((-1, 0.8, 0.4), extent), "mill", kind="model", file="assets/props/mill.glb")
    smoke = yard.pixel("smoke", seen((1, 0.95, 0.65), extent))
    kinds = [thing["kind"] for thing in smoke["things"]]
    yard.check("particles" in kinds and kinds[-1] == "shape", smoke)
    puff = smoke["things"][kinds.index("particles")]
    yard.check(puff["made"] in marked("smoke") and puff["asset"] == "effects/smoke", smoke)
    yard.check(smoke["things"][-1]["made"] in marked("chimney"), smoke)
    # Blades that the wind moves stand on the ground's soil, and between them is the ground.
    found = set()
    for step in range(24):
        name = f"soil {step}"
        front = yard.pixel(name, seen((-0.6 + step * 0.06, 0, 4.4), extent))["things"][0]
        yard.check(front["made"] in marked("ground") and front["soil"] == "thrum/grass", name, front)
        found.add(front["kind"])
        if len(found) == 2:
            break
    yard.check(found == {"grass", "ground"}, found)
    # Behind the blades on its near bank.
    ponds = {row: yard.pixel(f"pond {row}", seen((4.6, -0.1, 1.9 - row * 0.15), extent)) for row in range(8)}
    ponds = {row: answer["things"][0] for row, answer in ponds.items() if answer["things"][0]["kind"] == "water"}
    pond = f"pond {next(iter(ponds), 0)}"
    ponds = list(ponds.values())
    yard.check(ponds and ponds[0]["water"] == "lake" and ponds[0]["made"] in marked("pond"), "pond", ponds)
    glow = yard.pixel("glow", seen((2.4, 0, 0.6), extent))
    yard.check(glow["lit_by"][0]["prefab"] == "lantern", glow)
    yard.expect("lantern", seen((3, 1.65, 0), extent), "lantern", kind="model", prefab="lantern")
    # A mark on the wall, and the wall in the hole of it.
    yard.expect("decal", seen((-2.81, 1.6, -0.8), extent), "decal", kind="decal")
    yard.expect("hole", seen((-3, 1.6, -0.8), extent), "wall", kind="shape")
    _, at = position(mcp, "Ball", "Transform3d")
    yard.expect("ball", seen(at, extent), "ball", kind="shape", shape="sphere")
    yard.expect("line", seen((-2.5, 2.9, 0), extent), "line", kind="line")
    yard.expect("late", seen((-1, 3, 0.2), extent), "late", kind="shape")
    title, = [row for row in mcp.tool("screen")["result"]["rows"] if row.get("text") == "Yard 1"]
    left, top, width, height = title["at"]
    words = yard.pixel("title", [int(left + width / 2), int(top + height / 2)])
    yard.check(words["things"][0]["kind"] == "interface" and words["things"][0]["made"] in marked("title"), words)

    # What the agent marks is there for the person, and a moment of the trace answers as the game did.
    yard.check(mcp.tool("pixel", entity=walker, show=True)["result"]["identity"]["things"][0]["entity"] == walker)
    yard.label = "yard-marked"
    # The first picture after it has the frame, in the agent's colour, and its letters are looked through.
    orange = lambda: sum(r > 200 and 90 < g < 200 and b < 110 for r, g, b in (
        yard.colour([column, row]) for row in range(extent[1]) for column in range(extent[0])))
    yard.picture()
    marked_pixels = orange()
    left, top, right, bottom = frame
    places = [[int(left) + 6 + step * 9, int(top) - 14] for step in range(12)]
    places += [[int(left) - 2, int(top + bottom) // 2], [int(right) + 1, int(top + bottom) // 2]]
    painted = [yard.colour(at) for at in places]
    under = [yard.pixel(f"mark {index}", at)["things"] for index, at in enumerate(places)]
    mcp.tool("pixel", show=True)
    yard.label = "yard-unmarked"
    yard.picture()
    yard.check(marked_pixels > orange() + 200, marked_pixels, "pixels in the colour of a mark")
    changed = sum(max(abs(a - b) for a, b in zip(was, yard.colour(at))) > 20 for was, at in zip(painted, places))
    yard.check(changed > 8, "only", changed, "of", places, "were under the mark")
    bare = 0
    for index, at in enumerate(places):
        both = [under[index], yard.pixel(f"mark {index}", at)["things"]]
        # A page under load thins its meadow from one picture to the next, so a blade may be gone.
        blades = any(thing["kind"] == "grass" for things in both for thing in things)
        yard.check(blades or both[0] == both[1], at, "is another thing under a mark", *both)
        yard.check(all(thing["kind"] != "interface" for thing in both[0]), at, "found the mark", both[0])
        bare += not blades
    yard.check(bare > 2, "only", bare, "of", places, "were clear of the grass")
    yard.label = "yard"
    tick = mcp.tool("status")["tick"]
    mcp.tool("time", operation="step", ticks=30)
    then = mcp.tool("trace_input", tick=tick, x=seen((x, 1.0, z), (960, 540))[0], y=seen((x, 1.0, z), (960, 540))[1])
    (output / "trace.json").write_text(json.dumps(then, indent=1) + "\n")
    past = then["result"]["pixel"]["identity"]["things"][0]
    yard.check(past["entity"] == walker and past.get("mesh") == cloak["things"][0].get("mesh"), past)

    # A save keeps the world, and what stands in it is known as before.
    yard.picture()
    _, at = position(mcp, "Ball", "Transform3d")
    kept = {"cloak": seen((position(mcp, "Walker", "Transform3d")[1][0], 1.0, z), extent), "ball": seen(at, extent)}
    kept |= {name: yard.record[name]["at"] for name in ("mill", "hole", "lantern")}
    kept |= {"shrub": yard.record[leaf]["at"], "pond": yard.record[pond]["at"]}
    for name, at in kept.items():
        yard.pixel(name, at)
    yard.carried(game, kept, ("num(2.5));", "num(2.4));"))
    return yard


def the_board(mcp, output, game):
    board = Scene(mcp, output, "board")
    for _ in range(5):
        board.picture(step=10)
    extent = board.extent
    ship, (x, y) = position(mcp, "Ship", "Transform2d")
    board.expect("ship", laid(x, y, extent), "ship", kind="sprite", entity=ship, prefab="ship",
                 file="assets/ship/ship.png")
    board.expect("ring", laid(x + 1.6, y, extent), "ring", kind="shape", shape="ring")
    tile = board.expect("tile", laid(-1.5, -5.5, extent), "tiles", kind="tile")
    board.check(tile["things"][0]["asset"] == "marks/block", tile)
    front = board.expect("pane", laid(-6.5, 3, extent), "pane", kind="shape", shape="circle")
    board.check(0.45 < front["things"][0]["covers"] < 0.55, front)
    board.check(front["things"][1]["made"] in marked("card"), front)
    glow = board.pixel("lamp", laid(6, 4, extent))
    board.check(glow["things"][-1]["kind"] == "background", glow)
    board.check(glow["lit_by"][0]["made"] in marked("lamp"), glow)
    board.carried(game, ("ship", "tile"), ("* num(3.0)", "* num(2.9)"))
    return board


def make(work, env, scene):
    """The fixture game with one of its two scenes: a game is 2D or 3D throughout."""
    game = work / scene
    if not game.exists():
        subprocess.run([TOOL, "new", game, "--template", "3d" if scene == "yard" else "2d"], env=env, check=True)
    source, assets = game / "src", game / "assets"
    for old in source.glob("*.rs"):
        if old.name not in ("art.rs", "main.rs"):
            old.unlink()
    (source / "rules").mkdir(exist_ok=True)
    for name, path in (("lib", "lib.rs"), ("rules", "rules.rs"), (scene, f"rules/{scene}.rs")):
        (source / path).write_text((FIXTURE / f"{name}.rs.in").read_text().replace("SCENE", scene))
    for folder in ("props", "effects", "marks"):
        (assets / folder).mkdir(exist_ok=True)
    (assets / "marks/marks.png").write_bytes(model_props.png(32, lambda x, y: (
        (240, 220, 90, 255 if y < 16 and 4 < math.hypot(x - 7.5, y - 7.5) < 7.5 else 0) if x < 16
        else (120, 130, 150, 255 if y < 16 else 0))))
    (assets / "marks/marks.sheet.ron").write_text(
        'Sheet(\n    grid: (16, 16),\n    unit: 16.0,\n    origin: Center,\n    frames: ["ring"],\n'
        '    tiles: {"block": Tile(fill: 1)},\n)\n')
    if scene == "yard":
        for prop in (model_props.shrub, model_props.mill, model_props.lamp):
            prop().write(assets / "props" / f"{prop.__name__}.glb")
        (assets / "effects/smoke.effect.ron").write_text(
            "Effect3d(\n    look: Puff, rate: 30.0, from: Sphere(0.1), life: (1.0, 1.4), speed: (0.4, 0.8),\n"
            "    cone: 40.0, size: [(0.0, 0.3), (1.0, 0.7)],\n"
            "    color: [(0.0, (0.7, 0.7, 0.7, 0.4)), (1.0, (0.7, 0.7, 0.7, 0.2))],\n)\n")
    else:
        (assets / "content/floors").mkdir(parents=True, exist_ok=True)
        (assets / "content/floors/blocks.ron").write_text('Floor(tiles: ["####", "    "])\n')
        (assets / "effects/sparks.effect.ron").write_text(
            "Effect(\n    rate: 60.0, from: Circle(0.15), life: (0.25, 0.45), speed: (1.5, 4.0),\n"
            "    size: [(0.0, 0.4), (1.0, 0.1)],\n)\n")
    with (work / f"{scene}-check.log").open("w") as log:
        checked = subprocess.run([TOOL, "check", "--cook"], cwd=game, env=env, stdout=log, stderr=log)
    if checked.returncode:
        sys.exit(f"the fixture game does not pass its check: {work / f'{scene}-check.log'}")
    return game


def person(game, env, output):
    """Run the page and the tools beside it, let the driver point, and join its frames into a film."""
    marker = game / "target/.thrum-tools"
    marker.unlink(missing_ok=True)
    env = dict(env, THRUM_BROWSER="/usr/bin/true")
    log = output / "game.log"
    with log.open("w") as sink:
        running = subprocess.Popen([TOOL, "run", "--web"], cwd=game, env=env, stdout=sink, stderr=sink,
                                   start_new_session=True)
    try:
        until, play = time.monotonic() + 1800, None
        while not (play and marker.is_file()):
            assert running.poll() is None and time.monotonic() < until, log.read_text()[-3000:]
            play = next((line.split("=", 1)[1] for line in log.read_text().splitlines()
                         if line.startswith("THRUM_GAME_URL=")), None)
            time.sleep(0.2)
        with tempfile.TemporaryDirectory(prefix="thrum-sdk-pick-chrome-", ignore_cleanup_errors=True) as profile:
            subprocess.run(["node", ROOT / "scripts/sdk_pick_person.mjs", marker.read_text() + "/", play, output, profile],
                           check=True)
    finally:
        os.killpg(running.pid, signal.SIGTERM)
        running.wait(timeout=20)
    frames = json.loads((output / "person.json").read_text())["frames"]
    rate = f"{len(frames) / (frames[-1] / 1000):.3f}"
    sides = [argument for side in (0, 1) for argument in ("-framerate", rate, "-i", output / f"frame-{side}-%04d.jpg")]
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", *sides, "-filter_complex", "[0]scale=1280:720[game];[game][1]hstack", "-pix_fmt", "yuv420p",
                    output / "person.mp4"], check=True)
    for frame in output.glob("frame-*.jpg"):
        frame.unlink()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=("offscreen", "chrome-webgpu", "person"))
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--work", type=Path)
    parser.add_argument("--make", action="store_true", help="make the game and stop before it runs")
    parser.add_argument("--scenes", nargs="+", default=["yard", "board"], choices=("yard", "board"))
    arguments = parser.parse_args()
    output = arguments.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ)
    kept = arguments.work and arguments.work.resolve()
    if kept:
        kept.mkdir(parents=True, exist_ok=True)
    with nullcontext(kept) if kept else tempfile.TemporaryDirectory(prefix="thrum-sdk-pick-") as work:
        games = {scene: make(Path(work), env, scene) for scene in arguments.scenes}
        if arguments.make:
            return
        if arguments.target == "person":
            return person(games["yard"], env, output)
        took, wrong = [], []
        for scene, game in games.items():
            def drive(mcp, game=game, ask={"yard": the_yard, "board": the_board}[scene]):
                started(mcp, arguments.target)
                asked = ask(mcp, output, game)
                took.extend(asked.took)
                wrong.extend(asked.wrong)
                assert mcp.tool("log")["errors"] == []
                assert mcp.tool("stop")["stopped"]
            serve(TOOL, game, env, output, f"{arguments.target}-{scene}", drive)
    print(f"{len(took)} pixels named on {arguments.target}; the middle one took "
          f"{statistics.median(took) * 1000:.0f} ms from question to answer, at a load of {os.getloadavg()[0]:.0f}")
    if wrong:
        sys.exit("\n".join(wrong))


if __name__ == "__main__":
    main()
