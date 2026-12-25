#!/usr/bin/env python3
"""What an agent waits for, and what it reads, while it makes a 3D game through `thrum mcp`.

It makes the `3d` and `first-person` templates and a copy of `examples/dale` as games of their own,
starts each as an agent does, and times every kind of call from outside: the start, a saved rule and
a saved look until the picture that shows them, a setting, a step with a read, a picture alone, ten
pictures along a path, and a turn that is played again after a save. Beside each time stands what
came back: the bytes of its JSON, and the pictures with their bytes and what they cost a model that
reads them. It stops when a save that shows nowhere is told as a difference. The game's digest at two
ticks says whether two builds of the engine play it the same.

    python3 scripts/device_lock.py gpu -- python3 scripts/agent_bench.py --tool target/debug/thrum
    python3 scripts/device_lock.py gpu chrome -- python3 scripts/agent_bench.py --target chrome-webgpu
    python3 scripts/agent_bench.py --compare before.json after.json

`--games` keeps the games between runs, so a second run has no engine and no game to build first. The
load average stands beside each time, because a time from a busy computer says little without it.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

import iteration_bench

ROOT = Path(__file__).resolve().parent.parent
# What a picture costs a model that reads it, in pixels to a token.
PIXELS_A_TOKEN = 750
# And its text, in bytes to a token. JSON is denser than prose.
BYTES_A_TOKEN = 3.5


class Game(iteration_bench.Game):
    """A session that counts what comes back."""

    text = pictures = picture_bytes = tokens = 0

    def forget(self) -> None:
        self.text = self.pictures = self.picture_bytes = self.tokens = 0

    def call(self, name: str, **arguments: Any) -> tuple[dict[str, Any], str]:
        reply, digest = super().call(name, **arguments)
        for item in self.content:
            if item["type"] == "text":
                self.text += len(item["text"].encode())
                self.tokens += round(len(item["text"].encode()) / BYTES_A_TOKEN)
            else:
                width, height = iteration_bench.extent(item)
                self.pictures += 1
                self.picture_bytes += len(item["data"])
                self.tokens += round(width * height / PIXELS_A_TOKEN)
        return reply, digest


class Kind:
    """A game to measure: where it comes from and the words in it that an edit changes."""

    def __init__(self, name: str, walk: dict[str, Any] | None, rule: tuple[str, str, str],
                 look: tuple[str, str, str], setting: tuple[str, list[float]] | None) -> None:
        self.name, self.walk, self.rule, self.look, self.setting = name, walk, rule, look, setting

    def make(self, tool: str, folder: Path, environment: dict[str, str]) -> None:
        template = self.name if self.name != "dale" else "3d-empty"
        subprocess.run([tool, "new", str(folder), "--template", template], cwd=folder.parent,
                       env=environment, stdout=subprocess.DEVNULL, check=True)
        if self.name == "dale":
            example = ROOT / "examples/dale"
            for part in ("src", "assets"):
                shutil.rmtree(folder / part, ignore_errors=True)
                shutil.copytree(example / part, folder / part)
            for tests in folder.glob("tests/*.rs"):
                tests.unlink()
            main = folder / "src/main.rs"
            own = folder.name.replace("-", "_")
            main.write_text(main.read_text(encoding="utf-8").replace("dale::", f"{own}::"),
                            encoding="utf-8")


GO = {"kind": "steer", "x": 0, "y": 1}
KINDS = [
    Kind("3d", {"map": "Walk", "field": "go", "edit": GO},
         ("src/rules.rs", "const HASTE: Num = num(25.0)", "const HASTE: Num = num({:.1f})"),
         ("src/screen.rs", "const SUN: f32 = 16.0", "const SUN: f32 = {:.1f}"),
         ("feel.speed", [3.0, 4.0, 5.0])),
    Kind("first-person", {"map": "Walk", "field": "go", "edit": GO},
         ("src/rules.rs", "const SPEED: Num = num(5.0)", "const SPEED: Num = num({:.1f})"),
         ("src/screen.rs", ".hold_at([0.17,", ".hold_at([0.{:.0f},"), None),
    Kind("dale", None,
         ("src/rules.rs", "(_, 0) => num(1.8)", "(_, 0) => num({:.1f})"),
         ("src/lib.rs", "Sky::clear().sun(55.0, 150.0)\n    };",
          "Sky::clear().sun({:.1f}, 150.0)\n    }};"), None),
]


def measure(options: argparse.Namespace, games: Path) -> list[dict[str, Any]]:
    tool = shutil.which(options.tool)
    if tool is None:
        raise RuntimeError(f"no program {options.tool}; install the tool or pass --tool")
    tool = str(Path(tool).absolute())
    environment = dict(os.environ)
    if options.engine:
        environment["THRUM_HOME"] = str(options.engine.absolute())
    rows: list[dict[str, Any]] = []
    for kind in KINDS:
        if not options.only or kind.name in options.only:
            folder = games / f"loop-{kind.name}"
            try:
                rows += one(options, kind, tool, folder, environment)
            finally:
                for plain in folder.glob("src/*.plain"):
                    shutil.copyfile(plain, plain.with_suffix(""))
    return rows


def one(options: argparse.Namespace, kind: Kind, tool: str, folder: Path,
        environment: dict[str, str]) -> list[dict[str, Any]]:
    """Every step of the loop in one game."""
    rows: list[dict[str, Any]] = []
    if not folder.exists():
        kind.make(tool, folder, environment)
    source = {name: folder / name for name in {kind.rule[0], kind.look[0]}}
    # Each file as it was, to edit from and to put back.
    plain = {name: path.with_suffix(".rs.plain") for name, path in source.items()}
    for name, path in source.items():
        if not plain[name].exists():
            shutil.copyfile(path, plain[name])

    def row(what: str, calls: Callable[[], dict[str, Any] | None]) -> None:
        game.forget()
        started = time.monotonic()
        stages = calls() or {}
        seconds = time.monotonic() - started
        rows.append({"game": kind.name, "target": options.target, "what": what, "seconds": seconds,
                     "load": os.getloadavg()[0], "stages_ms": stages, "text": game.text,
                     "pictures": game.pictures, "picture_bytes": game.picture_bytes,
                     "tokens": game.tokens})
        parts = " ".join(f"{name.removesuffix('_ms')} {ms:.0f}" for name, ms in stages.items())
        print(f"{kind.name:<13}{what:<22}{seconds:7.3f} s  load {os.getloadavg()[0]:5.1f}"
              f"{game.text:8} B json{game.pictures:3} pictures{game.picture_bytes:10} B  {parts}",
              flush=True)

    game = Game(tool, folder, environment)

    def start() -> dict[str, Any]:
        reply, _ = game.call("start", target=options.target)
        before = time.monotonic()
        game.call("picture", step=1)
        return {**reply.get("step_ms", {}), "picture_ms": (time.monotonic() - before) * 1000}

    # The first start builds the game, and perhaps the engine.
    row("first start", start)
    game.close()
    game = Game(tool, folder, environment)
    row("start", start)

    # The same ticks give the same world on every build that plays the same.
    game.call("time", operation="step", ticks=59)
    digests = [status_digest(game)]
    if kind.walk:
        game.call("input", seat=0, ticks=60, **kind.walk)
    game.call("time", operation="step", ticks=60)
    digests.append(status_digest(game))
    rows.append({"game": kind.name, "target": options.target, "what": "digests", "digests": digests})
    print(f"{kind.name:<13}plays to {' '.join(digests)}", flush=True)

    where = who(game, kind)

    def save(edit: tuple[str, str, str], number: float) -> None:
        name, old, new = edit
        text = source[name].read_text(encoding="utf-8")
        now = plain[name].read_text(encoding="utf-8")
        assert old in now, f"{kind.name}: {old} is no longer in {name}"
        text = now.replace(old, new.format(number))
        source[name].write_text(text, encoding="utf-8")

    def shown(step: int) -> Callable[[], dict[str, Any]]:
        def calls() -> dict[str, Any]:
            reply, _ = game.call("reload")
            before = time.monotonic()
            game.call("picture", step=step)
            return {**reply.get("step_ms", {}), "picture_ms": (time.monotonic() - before) * 1000}
        return calls

    # The first save finds nothing of the last one to use again.
    save(kind.rule, 7.0)
    row("first rule edit", shown(1))
    for count in range(options.runs):
        save(kind.rule, 8.0 + count + time.time() % 1)
        row("rule edit", shown(1))
    for count in range(options.runs):
        save(kind.look, 11.0 + count)
        row("look edit", shown(0))

    def turn() -> dict[str, Any]:
        reply, _ = game.call("experiment")
        return (reply.get("reload") or {}).get("step_ms", {})

    plan: dict[str, Any] = {"frames": [30]}
    if kind.walk:
        plan["actions"] = [{**kind.walk, "ticks": 30}]
    game.call("experiment", **plan)
    for count in range(options.runs):
        save(kind.rule, 20.0 + count + time.time() % 1)
        row("rule edit, turn again", turn)

    def before_and_after() -> dict[str, Any]:
        """I saved this: show me how it was and how it is, and say what is different."""
        if not options.by_hand:
            reply, _ = game.call("experiment", frames=[0])
            return (reply.get("reload") or {}).get("step_ms", {})
        game.call("picture")
        reply, _ = game.call("reload")
        game.call("picture")
        return dict(reply.get("step_ms", {}))

    for count in range(options.runs):
        # From a tick that no experiment has seen, so that nothing is known of how it was.
        game.call("time", operation="step", ticks=1)
        save(kind.look, 21.0 + count)
        row("saved: what differs", before_and_after)

    def nothing() -> dict[str, Any]:
        """The same call after a save that shows nowhere, in the middle of a stride."""
        reply, _ = game.call("experiment", frames=[0])
        sample = reply["samples"][0]
        if sample["picture"]["changed"] or sample["world"]:
            raise RuntimeError(f"{kind.name}: a save that shows nowhere was told as {sample}")
        return (reply.get("reload") or {}).get("step_ms", {})

    for count in range(0 if options.by_hand else options.runs):
        if kind.walk:
            game.call("input", seat=0, ticks=33, **kind.walk)
        game.call("time", operation="step", ticks=35)
        with source[kind.look[0]].open("a", encoding="utf-8") as text:
            text.write(f"\npub fn unused_{count}() {{}}\n")
        row("saved: nothing shows", nothing)

    if kind.setting:
        key, values = kind.setting

        def setting(value: float) -> Callable[[], None]:
            def calls() -> None:
                game.call("settings", operation="set", key=key, value=value)
                game.call("picture", step=1)
            return calls
        for count in range(options.runs):
            row("setting", setting(values[count % len(values)]))

    def step() -> None:
        game.call("time", operation="step", ticks=1)
        game.call("entity", entity=where, components=["Transform3d"])

    def path() -> None:
        for _ in range(10):
            game.call("picture", step=6)

    def read() -> None:
        game.call("entity", entity=where)

    for what, calls, times in [
        ("step and read", step, options.runs * 2), ("read", read, options.runs),
        ("status", lambda: game.call("status") and None, options.runs),
        ("picture", lambda: game.call("picture") and None, options.runs * 2),
        ("ten along a path", path, max(1, options.runs // 2)),
    ]:
        for _ in range(times):
            row(what, calls)
    game.close()
    return rows


def status_digest(game: Game) -> str:
    reply, _ = game.call("status")
    found = re.search(r'"digest":\s*"([0-9a-f]+)"', json.dumps(reply))
    return found.group(1) if found else "none"


def who(game: Game, kind: Kind) -> str:
    """The entity that moves."""
    component = {"3d": "Hero", "first-person": "Walker", "dale": "Runner"}[kind.name]
    reply, _ = game.call("entities", group={"by": "component", "name": component}, limit=1)
    return str(reply["result"][0]["entity"])


def medians(rows: list[dict[str, Any]]) -> dict[tuple[str, str], dict[str, Any]]:
    out: dict[tuple[str, str], dict[str, Any]] = {}
    for key in dict.fromkeys((row["game"], row["what"]) for row in rows if "seconds" in row):
        same = [row for row in rows if (row["game"], row["what"]) == key]
        out[key] = {name: statistics.median(row[name] for row in same)
                    for name in ("seconds", "text", "picture_bytes", "tokens")}
        out[key]["load"] = (min(row["load"] for row in same), max(row["load"] for row in same))
    return out


def compare(before: Path, after: Path) -> None:
    old, new = (json.loads(path.read_text(encoding="utf-8")) for path in (before, after))
    a, b = medians(old), medians(new)
    print(f"{'':<36}{'seconds':>16}{'load':>18}{'json bytes':>16}{'tokens':>16}")
    for key in a:
        if key in b:
            x, y = a[key], b[key]
            print(f"{key[0]:<13}{key[1]:<23}{x['seconds']:7.3f} {y['seconds']:8.3f}"
                  f"{x['load'][0]:9.0f}-{x['load'][1]:.0f} {y['load'][0]:.0f}-{y['load'][1]:.0f}"
                  f"{x['text']:9.0f}{y['text']:7.0f}{x['tokens']:9.0f}{y['tokens']:7.0f}")
    for row in old:
        for other in new:
            if "digests" in row and "digests" in other and row["game"] == other["game"]:
                same = "plays the same" if row["digests"] == other["digests"] else "PLAYS DIFFERENTLY"
                print(f"{row['game']:<13}{same}: {' '.join(row['digests'])}")


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--tool", default="thrum", help="the thrum program (default: on PATH)")
    parser.add_argument("--target", default="offscreen", choices=["offscreen", "chrome-webgpu"])
    parser.add_argument("--only", action="append", choices=[kind.name for kind in KINDS])
    parser.add_argument("--runs", type=int, default=4, help="edits of each kind")
    parser.add_argument("--by-hand", action="store_true",
                        help="see a save before and after in three calls, for a tool that needs them")
    parser.add_argument("--games", type=Path, help="a folder that keeps the games between runs")
    parser.add_argument("--engine", type=Path, help="as THRUM_HOME: where the compiled engine is")
    parser.add_argument("--json", type=Path, help="also write the rows here")
    parser.add_argument("--compare", type=Path, nargs=2, metavar=("BEFORE", "AFTER"),
                        help="only put two such files side by side")
    options = parser.parse_args()
    if options.compare:
        compare(*options.compare)
        return 0
    if options.runs < 1:
        parser.error("--runs starts at 1")
    with tempfile.TemporaryDirectory(prefix="thrum-agent-") as name:
        games = (options.games or Path(name)).resolve()
        games.mkdir(parents=True, exist_ok=True)
        try:
            rows = measure(options, games)
        except (RuntimeError, subprocess.CalledProcessError) as error:
            print(error, file=sys.stderr)
            return 1
    print()
    for (game, what), row in medians(rows).items():
        print(f"{game:<13}{what:<22} median {row['seconds']:7.3f} s   load {row['load'][0]:.0f} to"
              f" {row['load'][1]:.0f}   about {row['tokens']:.0f} tokens")
    if options.json:
        options.json.write_text(json.dumps(rows, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
