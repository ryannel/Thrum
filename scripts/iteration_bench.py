#!/usr/bin/env python3
"""How long an installed `thrum` takes to show a new game and a saved change.

It makes games with `thrum new`, drives them off-screen through `thrum mcp`, and times each wait
from outside, as an agent has it: from `thrum new` to a new game's first picture, from a closed file
to the picture that shows it, and both again for a game that was closed and is opened by another
process. The compiled engine is the run's own, so its first game meets an empty Mac and the next ones a
Mac that has built the engine once.

    python3 scripts/iteration_bench.py
    python3 scripts/iteration_bench.py --busy 12 --json target/busy.json

`--busy` runs compilers beside the measurements, as other builds would. The load average beside each
time says how busy the computer really was: read a time only together with it.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

LIB = """mod art;
mod rules;

use thrum::prelude::*;

pub fn game() -> Game {
    Game::new("Starboard").add(rules_module!(crate::rules)).scene(play)
}

fn play(scene: &mut Scene) {
    scene.background(Color::NIGHT);
    scene.camera(Camera2d::exactly(24.0, 18.0));
    scene.shader(ShaderAsset::new("tint"));
    scene.players().spawn(rules::ship).control(rules::steer);
    scene.each_frame(paint);
}

fn paint(ships: Query<'_, Entity, With<Transform2d>>, mut shown: Shown<'_, Sprite>) {
    let tint = Color::rgb(1.0, FRAME, 1.0);
    for ship in &ships {
        shown.of(ship).tint(tint);
    }
}
"""

LOOK = """fn shade_sprite(sample: SpriteSample) -> vec4<f32> {
    return vec4<f32>(sample.color.rgb * vec3<f32>(LOOK, 1.0, 1.0), sample.color.a);
}
"""


def extent(picture: dict[str, Any]) -> tuple[int, int]:
    """How wide and high a PNG in a reply is, from its header."""
    header = base64.b64decode(picture["data"][:32])
    return int.from_bytes(header[16:20], "big"), int.from_bytes(header[20:24], "big")


class Game:
    """One `thrum mcp` session in a game's folder."""

    # What the last reply shows an agent.
    content: list[dict[str, Any]] = []

    def __init__(self, tool: str, folder: Path, environment: dict[str, str]) -> None:
        self.log = open(f"{folder}.log", "w", encoding="utf-8")
        self.process = subprocess.Popen(
            [tool, "mcp"], cwd=folder, env=environment, text=True,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.log,
        )

    def call(self, name: str, **arguments: Any) -> tuple[dict[str, Any], str]:
        """Return a tool's reply, and the digest of the last picture in it."""
        assert self.process.stdin and self.process.stdout
        request = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                   "params": {"name": name, "arguments": arguments}}
        self.process.stdin.write(json.dumps(request) + "\n")
        self.process.stdin.flush()
        line = self.process.stdout.readline()
        if not line:
            raise RuntimeError(f"thrum mcp ended during {name}; its log is {self.log.name}")
        reply = json.loads(line)
        result = reply.get("result", reply)
        content = self.content = result.get("content", [])
        if "error" in reply or result.get("isError"):
            text = " ".join(item.get("text", "") for item in content)
            raise RuntimeError(f"{name} was refused: {text or reply}")
        pictures = [item["data"] for item in content if item["type"] == "image"]
        digest = hashlib.sha256(base64.b64decode(pictures[-1])).hexdigest() if pictures else ""
        return result.get("structuredContent") or {}, digest

    def close(self) -> None:
        assert self.process.stdin
        self.process.stdin.close()
        self.process.wait(30)
        self.log.close()


def busy(count: int, folder: Path, stop: threading.Event) -> list[threading.Thread]:
    """Keep `count` compilers running until `stop`."""
    source = folder / "busy.rs"
    source.write_text(
        "\n".join(
            f"pub fn f{n}(v: &mut Vec<u64>) {{ v.sort(); v.iter_mut().for_each(|x| *x ^= {n}); "
            f'println!("{{:?}}", v.iter().rev().map(|x| x.to_string()).collect::<Vec<_>>()); }}'
            for n in range(400)
        ),
        encoding="utf-8",
    )

    def compile_again(n: int) -> None:
        while not stop.is_set():
            subprocess.run(
                ["rustc", "--crate-type=lib", "--edition=2024", "-O", "-Awarnings",
                 "-o", str(folder / f"busy{n}.rlib"), str(source)],
                stderr=subprocess.DEVNULL, check=True,
            )

    threads = [threading.Thread(target=compile_again, args=[n], daemon=True) for n in range(count)]
    for thread in threads:
        thread.start()
    return threads


def measure(options: argparse.Namespace, scratch: Path) -> list[dict[str, Any]]:
    tool = shutil.which(options.tool)
    if tool is None:
        raise RuntimeError(f"no program {options.tool}; install the tool or pass --tool")
    tool = str(Path(tool).resolve())
    engine = options.engine or scratch / "engine"
    environment = dict(os.environ, THRUM_HOME=str(engine.absolute()))
    empty = not engine.exists()
    rows: list[dict[str, Any]] = []

    def row(what: str, seconds: float, stages: dict[str, float], how: str = "") -> None:
        rows.append({"what": what, "seconds": seconds, "load": os.getloadavg()[0],
                     "stages_ms": stages, "how": how})
        parts = " ".join(f"{name.removesuffix('_ms')} {ms:.0f}" for name, ms in stages.items())
        print(f"{what:<20} {seconds:7.2f} s   load {os.getloadavg()[0]:5.1f}   {parts} {how}",
              flush=True)

    def new(name: str, what: str) -> tuple[Path, Game]:
        folder = scratch / name
        started = time.monotonic()
        subprocess.run([tool, "new", str(folder), "--template", "2d"], cwd=scratch,
                       env=environment, stdout=subprocess.DEVNULL, check=True)
        made = time.monotonic()
        game = Game(tool, folder, environment)
        reply, _ = game.call("start", target="offscreen")
        ready = time.monotonic()
        game.call("picture", step=1)
        shown = time.monotonic()
        stages = {"new_ms": (made - started) * 1000, **reply.get("step_ms", {}),
                  "picture_ms": (shown - ready) * 1000}
        row(what, shown - started, stages)
        return folder, game

    if empty:
        new("first", "new game, empty Mac")[1].close()
    for count in range(options.new):
        folder, game = new(f"next{count}", "new game")
        if count + 1 < options.new:
            game.close()

    # The last of those games gets something of each kind to change.
    rules, lib = folder / "src/rules.rs", folder / "src/lib.rs"
    look = folder / "assets/tint.wgsl"
    speed = "pilot.steer * Num::from(9) *"
    rule = rules.read_text(encoding="utf-8")
    assert speed in rule, "the 2D template's steering rule changed"
    edits: list[tuple[str, Path, Callable[[int], str]]] = [
        ("rule edit", rules, lambda n: rule.replace(speed, f"Num::from({n}) *")),
        ("frame edit", lib, lambda n: LIB.replace("FRAME", f"{0.95 - n * 0.03:.2f}")),
        ("look edit", look, lambda n: LOOK.replace("LOOK", f"{0.9 - n * 0.05:.2f}")),
    ]
    for _, path, text in edits:
        path.write_text(text(1), encoding="utf-8")
    game.call("reload")
    _, before = game.call("picture", step=1)

    def edit(what: str, path: Path, text: str, before: str) -> str:
        """Save one change, and return the digest of the picture that shows it."""
        path.write_text(text, encoding="utf-8")
        started = time.monotonic()
        reply, _ = game.call("reload")
        # A rule shows once it has run; the rest shows in the same moment of the game.
        _, picture = game.call("picture", step=1 if path == rules else 0)
        seconds = time.monotonic() - started
        if picture == before:
            raise RuntimeError(f"the picture did not show the {what}")
        # It says how only when it was not the usual way.
        loaded = (reply.get("handoff") or {}).get("loaded_by") or {"way": "memory"}
        checked = reply.get("rules_checked_by")
        how = [reply.get("compiled_by"), checked and f"rules by {checked}", loaded.get("way")]
        row(what, seconds, reply.get("step_ms", {}), ", ".join(filter(None, how)))
        return picture

    for what, path, text in edits:
        for count in range(options.runs):
            before = edit(what, path, text(count + 2), before)

    # A new process has only what the last one left in the game's folder.
    for count in range(options.reopened):
        game.close()
        started = time.monotonic()
        game = Game(tool, folder, environment)
        reply, _ = game.call("start", target="offscreen")
        _, before = game.call("picture", step=1)
        row("reopened game", time.monotonic() - started, reply.get("step_ms", {}))
        edit("its first rule edit", rules, edits[0][2](options.runs + 2 + count), before)
    game.close()
    return rows


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--tool", default="thrum", help="the thrum program (default: on PATH)")
    parser.add_argument("--new", type=int, default=3, help="new games after the first")
    parser.add_argument("--runs", type=int, default=5, help="edits of each kind")
    parser.add_argument("--reopened", type=int, default=2, help="times to reopen the last game")
    parser.add_argument("--busy", type=int, default=0, help="compilers to run beside them")
    parser.add_argument("--engine", type=Path, help="a folder that keeps the compiled engine between runs")
    parser.add_argument("--json", type=Path, help="also write the rows here")
    options = parser.parse_args()
    if options.new < 1 or options.runs < 1:
        parser.error("--new and --runs start at 1")
    with tempfile.TemporaryDirectory(prefix="thrum-iteration-") as name:
        scratch, stop = Path(name).resolve(), threading.Event()
        threads = busy(options.busy, scratch, stop)
        try:
            rows = measure(options, scratch)
        except (RuntimeError, subprocess.CalledProcessError) as error:
            print(error, file=sys.stderr)
            return 1
        finally:
            stop.set()
            for thread in threads:
                thread.join()
    print()
    for what in dict.fromkeys(row["what"] for row in rows):
        times = sorted(row["seconds"] for row in rows if row["what"] == what)
        loads = [row["load"] for row in rows if row["what"] == what]
        print(f"{what:<20} median {statistics.median(times):6.2f} s, worst {times[-1]:6.2f} s"
              f"   load {min(loads):.0f} to {max(loads):.0f} on {os.cpu_count()} cores")
    if options.json:
        options.json.write_text(json.dumps(rows, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
