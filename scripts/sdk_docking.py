#!/usr/bin/env python3
"""Replay a long port turn in a new 2D game. Run from a scratch directory on a Mac."""

import argparse
import base64
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
from time import perf_counter

FIXTURE = Path(__file__).resolve().parents[1] / "tests/fixtures/game-sdk/narrows"

FRAMES = [1, 3, 5, 6, 7, 8, 11, 13, 16, 24]


def short_turn():
    def wheel(at, direction, duration):
        return dict(at=at, seat=0, map="Pilot", field="wheel", ticks=duration,
                    edit=dict(kind="steer", x=direction))

    return dict(frames=FRAMES,
                actions=[wheel(0, -1, 5), wheel(11, 1, 2)], read=dict(resource="Helm"))


class Pilot:
    def __init__(self, process, out):
        self.process, self.out, self.serial = process, out, 0
        # The pictures of each turn by its name, and by their tick in it.
        self.shown = {}
        self.rpc("initialize", dict(protocolVersion="2025-11-25", capabilities={},
                                   clientInfo=dict(name="narrows", version="1")))
        self.rpc("notifications/initialized", {}, notify=True)
        print("Starting offscreen. The first launch builds the game.", flush=True)
        started = perf_counter()
        self.call("start", target="offscreen")
        print(f"Ready in {perf_counter() - started:.2f} s. Casting off.", flush=True)
        self.call("input", map="Pilot", seat=0, field="cast_off", ticks=1, edit=dict(kind="press"))
        self.call("time", operation="step", ticks=20)

    def rpc(self, method, params, notify=False):
        self.serial += 1
        message = dict(jsonrpc="2.0", method=method, params=params)
        if not notify:
            message["id"] = self.serial
        self.process.stdin.write(json.dumps(message) + "\n")
        self.process.stdin.flush()
        if not notify:
            line = self.process.stdout.readline()
            if not line:
                raise RuntimeError("The thrum mcp process exited. Check its diagnostics above.")
            reply = json.loads(line)
            if "error" in reply or reply.get("id") != self.serial:
                raise RuntimeError(reply)
            return reply["result"]

    def call(self, tool, reject=False, **args):
        reply = self.rpc("tools/call", dict(name=tool, arguments=args))
        if reply.get("isError", False) != reject:
            raise RuntimeError(reply["content"][0]["text"][:1500])
        images = [base64.b64decode(item["data"]) for item in reply["content"] if item["type"] == "image"]
        return reply["structuredContent"], images

    def record_turn(self):
        mark, _ = self.call("time", operation="mark")
        # Give the live pilot a long port hold and a short starboard correction.
        for direction, duration, steps in [(-1, 8, 11), (1, 2, 13)]:
            self.call("input", map="Pilot", seat=0, field="wheel", ticks=duration,
                      edit=dict(kind="steer", x=direction))
            self.call("time", operation="step", ticks=steps)
        trace, _ = self.call("trace_input", tick=mark["tick"] + 1, ticks=24)
        plan = trace["result"].get("experiment")
        if not plan:
            raise RuntimeError("The live turn needs a CLI that returns experiment plans from trace_input.")
        back, _ = self.call("time", operation="rewind", mark=mark["result"]["mark"])
        if trace["result"]["start"] != dict(tick=back["tick"], digest=back["result"]["digest"]):
            raise RuntimeError("The rewind did not return to the recorded approach.")
        plan.update(frames=FRAMES, read=dict(resource="Helm"))
        (self.out / "turn.json").write_text(json.dumps(plan, indent=2) + "\n")
        return plan

    def turn(self, name, **args):
        started = perf_counter()
        meta, images = self.call("experiment", label=name, **args)
        elapsed = perf_counter() - started
        (self.out / f"{name}.json").write_text(json.dumps(meta, indent=2) + "\n")
        shown = self.shown[name] = {}
        for sample in meta["samples"]:
            # A picture that is the same as in the turn this is compared with is not sent again.
            if "image" in sample:
                png = images[sample["image"]]
            else:
                png = self.shown[meta["comparison"]["label"]][sample["offset"]]
            shown[sample["offset"]] = png
            (self.out / f"{name}-{sample['offset']:02}.png").write_bytes(png)
        if name.startswith("cap"):
            if meta["comparison"] != dict(label="brake", same_actions=True):
                raise RuntimeError("The steering inputs changed between trials.")
            if meta["reload"]["compiled_units"] != int(name == "cap12"):
                raise RuntimeError(f"Unexpected build for {name}. Check turns/{name}.json.")
        last = meta["samples"][-1]["state"]
        result = "docked" if last["phase"] == 2 else "missed"
        units = meta["reload"]["compiled_units"]
        print(f"{name}  {result} at {last['offset']:+} cm   {elapsed:.2f} s for the turn   "
              f"compiled units {units}", flush=True)
        return [(s["offset"], s["state"], hashlib.sha256(shown[s["offset"]]).hexdigest())
                for s in meta["samples"]]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--thrum", type=Path, help="Path to the Thrum CLI, defaults to thrum on PATH")
    args = parser.parse_args()
    cli = str(args.thrum.resolve()) if args.thrum else "thrum"
    game, out = Path("narrows"), Path("turns")
    if any(p.exists() or p.is_symlink() for p in (game, out)):
        parser.error("Use a folder without narrows or turns. This example creates both.")
    subprocess.run([cli, "new", "narrows", "--template", "2d"], check=True)
    out.mkdir()
    for folder in ("assets", "src"):
        shutil.copytree(FIXTURE / folder, game / folder, dirs_exist_ok=True)
    chart = game / "assets/content/channels/inlet.ron"
    rules = game / "src/rules.rs"
    selected, channel = rules.read_text(), chart.read_text()
    field = "channel.steering_speed"
    if selected.count(field) != 1 or channel.count("steering_speed: 10") != 1:
        raise RuntimeError("The example needs one steering speed setting in the channel and rules.")

    # Start with the hull's 40 cm/tick maximum. Connect the new setting
    # in Rust, then tune the limit without compiling again.
    rules.write_text(selected.replace(field, "40"))
    chart.write_text(channel.replace("steering_speed: 10", "steering_speed: 12"))
    turns = {}
    for launch in (1, 2):
        with subprocess.Popen([cli, "mcp"], cwd=game, text=True,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as stream:
            try:
                pilot = Pilot(stream, out)
                if launch == 1:
                    plan = pilot.record_turn()
                    turns["brake"] = pilot.turn("brake", pin=True, **plan)
                    _, running = pilot.call("picture")
                    rules.write_text(selected.replace(field, "brake"))
                    error, held = pilot.call("experiment", reject=True)
                    if error["error_code"] != "E0425" or not held or held != running:
                        raise RuntimeError("The typo should leave the last good picture intact.")
                    (out / "refused.png").write_bytes(held[0])
                    (out / "refused.json").write_text(json.dumps(error, indent=2) + "\n")
                    print("E0425 kept the previous picture. Repairing the edit.", flush=True)
                    rules.write_text(selected)
                    turns["cap12"] = pilot.turn("cap12")
                    for limit in (8, 10):
                        chart.write_text(channel.replace("steering_speed: 10", f"steering_speed: {limit}"))
                        turns[f"cap{limit}"] = pilot.turn(f"cap{limit}")
                    short = pilot.turn("short", **short_turn())
                else:
                    turns["restarted"] = pilot.turn("restarted", **plan)
                    usual = pilot.turn("short-restart", **short_turn())
                    if turns["restarted"] != turns["cap10"] or usual != short:
                        raise RuntimeError("Restart changed a sampled picture or reading.")
                pilot.call("stop")
            finally:
                stream.stdin.close()
    outcomes = [trial[-1][1]["phase"] for trial in (turns["brake"], turns["cap10"], short)]
    if outcomes != [3, 2, 2]:
        raise RuntimeError("Expected the first turn to miss and both final turns to dock.")
    if chart.read_text() != channel or rules.read_text() != selected:
        raise RuntimeError("The selected source or channel changed on disk.")
    data = json.dumps(turns, separators=(",", ":")).replace("<", r"\u003c")
    html = (FIXTURE / "review.html").read_text().replace("__TURNS__", data)
    (out / "index.html").write_text(html)
    print("Both holds survived restart. Open turns/index.html to compare the 400 ms turn.")


if __name__ == "__main__":
    main()
