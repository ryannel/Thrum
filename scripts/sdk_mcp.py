#!/usr/bin/env python3
"""Drive the installed Thrum authoring tool by MCP stdio on each real target."""
import argparse
import base64
from contextlib import nullcontext
import json
import os
from pathlib import Path
import selectors
import shutil
import signal
import subprocess
import tempfile
import time

import background_launch
import lease_build
from run_v1_showcase import read_png
from sdk_outside_game import ROOT, installed, process, run
from sdk_tools_page import wake_display
from transport_link import stop

EVIDENCE = ROOT / ".orchestrate/evidence/GAME-SDK/WP32"
FIXTURE = ROOT / "tests/fixtures/game-sdk/mcp"


class Mcp:
    def __init__(self, process, transcript):
        self.process = process
        self.transcript = transcript
        self.serial = 0
        self.buffer = bytearray()

    def record(self, direction, message):
        def trim(value):
            if isinstance(value, list):
                return [trim(item) for item in value]
            if isinstance(value, dict):
                return {key: ("[PNG in evidence]" if key == "data" and value.get("type") == "image"
                              else trim(item)) for key, item in value.items()}
            return value
        self.transcript.write(json.dumps({direction: trim(message)}) + "\n")
        self.transcript.flush()

    def request(self, method, params=None, notify=False):
        request = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            request["params"] = params
        if not notify:
            self.serial += 1
            request["id"] = self.serial
        self.record("send", request)
        self.process.stdin.write(json.dumps(request).encode() + b"\n")
        self.process.stdin.flush()
        if notify:
            return None
        with selectors.DefaultSelector() as ready:
            ready.register(self.process.stdout, selectors.EVENT_READ)
            end = time.monotonic() + (720 if params and params.get("name") == "start" else 45)
            while b"\n" not in self.buffer:
                remaining = end - time.monotonic()
                if remaining <= 0 or not ready.select(remaining):
                    raise RuntimeError(f"MCP timeout for {request}")
                data = os.read(self.process.stdout.fileno(), 65536)
                if not data:
                    raise RuntimeError(f"MCP stdout closed for {request}")
                self.buffer.extend(data)
        index = self.buffer.index(b"\n")
        reply = json.loads(self.buffer[:index])
        del self.buffer[:index+1]
        self.record("receive", reply)
        assert reply["id"] == self.serial and "error" not in reply, reply
        return reply["result"]

    def tool(self, tool, /, refused=False, **arguments):
        reply = self.request("tools/call", {"name": tool, "arguments": arguments})
        assert reply["isError"] == refused, (tool, reply)
        if tool == "picture":
            data = next(row["data"] for row in reply["content"] if row["type"] == "image")
            return reply["structuredContent"], base64.b64decode(data, validate=True)
        return reply["structuredContent"]

    def start(self, target):
        """Greet the tool and start its game on a target."""
        self.request("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                    "clientInfo": {"name": "sdk-proof", "version": "1"}})
        self.request("notifications/initialized", notify=True)
        return self.tool("start", target=target)


def serve(tool, game, env, output, body):
    """Run `body` with an `Mcp` on `thrum mcp` in a game's folder, for a target that opens no window."""
    with (output / "mcp-stderr.log").open("w") as stderr, (output / "transcript.jsonl").open("w") as transcript:
        child = subprocess.Popen([tool, "mcp"], cwd=game, env=env, stdin=subprocess.PIPE,
                                 stdout=subprocess.PIPE, stderr=stderr, start_new_session=True)
        try:
            body(Mcp(child, transcript))
            child.stdin.close()
            assert child.wait(timeout=30) == 0
        finally:
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGTERM)
                child.wait(timeout=10)


def position(read):
    point = read["result"]["components"]["Transform2d"]["position"]
    return [point["x"], point["y"]]


def ship_pixels(path, extent):
    width, height, stride, pixels = read_png(path)
    assert [width, height] == extent
    # The template ship contains high-valued white and blue paint. The night
    # background and the camera's bars stay well below this blue threshold.
    values = [(i % width, i // width) for i in range(width * height)
              if pixels[i * stride + 2] > 170]
    assert len(values) >= 32, len(values)
    xs, ys = zip(*values)
    return ((min(xs) + max(xs) + 1) / 2, (min(ys) + max(ys) + 1) / 2)


def drive(mcp, game, output, target):
    assert mcp.request("initialize", {"protocolVersion": "2025-11-25",
                                      "capabilities": {}, "clientInfo": {"name": "sdk-proof", "version": "1"}})["protocolVersion"] == "2025-11-25"
    mcp.request("notifications/initialized", notify=True)
    names = {tool["name"] for tool in mcp.request("tools/list")["tools"]}
    assert {"start", "stop", "check", "entities", "resource", "settings", "input",
            "time", "picture", "profile", "log"} <= names
    started = mcp.tool("start", target=target)
    session = started["session"]
    start_status = started["status"]
    assert start_status["result"]["paused"], started
    assert mcp.tool("status")["tick"] == start_status["tick"]
    rows = mcp.tool("entities", group={"by": "component", "name": "Transform2d"},
                    components=["Transform2d"], limit=1)
    ship = rows["result"][0]["entity"]
    args = {"entity": ship, "components": ["Transform2d"]}
    reads = {}
    pictures = []
    baseline = None
    profile_events = []

    def remember(row):
        reads[row["tick"]] = row
        return row

    def read():
        return remember(mcp.tool("entity", **args))

    def capture(label):
        result, png = mcp.tool("picture")
        frame = result["result"]
        assert result["session"] == session and result["tick"] == frame["newer_tick"]
        assert 0.0 <= frame["fraction"] <= 1.0
        if target == "offscreen":
            assert frame["fraction"] == 1.0, frame
        if pictures:
            assert frame["submission"] > pictures[-1]["reply"]["result"]["submission"]
        path = output / f"{label}.png"
        path.write_bytes(png)
        record = {"image": path.name, "reply": result}
        pictures.append(record)
        (output / "pictures.json").write_text(json.dumps(pictures, indent=2) + "\n")
        return record

    def drain(timeout=0):
        events = mcp.tool("events", wait_ms=timeout)["events"]
        for event in events:
            if event.get("event") == "entity":
                remember(event)
            elif event.get("event") in ("frame", "profile"):
                profile_events.append(event)
        return events

    def verify(record, at_least):
        nonlocal baseline
        frame = record["reply"]["result"]
        newer, older, fraction = frame["newer_tick"], frame["older_tick"], frame["fraction"]
        assert newer >= at_least, (frame, at_least)
        assert newer in reads and older in reads, (frame, sorted(reads))
        new = position(reads[newer])
        old = position(reads.get(older, reads[newer]))
        point = [a + (b - a) * fraction for a, b in zip(old, new)]
        extent = frame["extent"]
        scale = min(extent[0] / 24, extent[1] / 18)
        pixel = ship_pixels(output / record["image"], extent)
        projected = (extent[0] / 2 + point[0] * scale, extent[1] / 2 - point[1] * scale)
        if baseline is None:
            assert abs(pixel[0] - projected[0]) <= 3, (pixel, projected)
            assert abs(pixel[1] - projected[1]) <= 0.6 * scale, (pixel, projected)
            baseline = tuple((observed - expected) / scale for observed, expected in zip(pixel, projected))
        expected = tuple(value + offset * scale for value, offset in zip(projected, baseline))
        assert all(abs(a - b) <= 3 for a, b in zip(pixel, expected)), (frame, pixel, expected)
        record["sample"] = {"reads": [reads.get(older), reads[newer]],
                            "expected_screen_center": expected, "observed_screen_center": pixel}
        (output / "pictures.json").write_text(json.dumps(pictures, indent=2) + "\n")

    first = read()
    assert first["tick"] == rows["tick"] and position(first) == [0, -6], first
    watch = mcp.tool("watch_entity", **args)["id"]
    first_picture = capture("first")
    verify(first_picture, first["tick"])

    mcp.tool("input", seat=0, map="Pilot", field="steer", edit={"kind": "steer", "x": 1}, ticks=50)
    profile = mcp.tool("profile", operation="start")["id"]
    stepped = mcp.tool("time", operation="step", ticks=4)
    second = read()
    assert stepped["tick"] == second["tick"] == first["tick"] + 4
    assert position(second)[0] > position(first)[0] + 1
    second_picture = capture("stepped")
    drain()
    verify(second_picture, second["tick"])
    assert second_picture["reply"]["result"]["newer_tick"] == second["tick"]

    def counters():
        return mcp.tool("resource", name="Clock")

    status = mcp.tool("status")
    before = counters()
    assert status["result"]["paused"] and 0 < before["result"]["left"] < 10, before
    assert before["tick"] == second["tick"]
    edit = mcp.tool("edit", operation="component", entity=ship, name="Transform2d",
                    field=["position", "x"], value=-7)
    edited = read()
    changed = counters()
    after_status = mcp.tool("status")
    assert edit["tick"] == edited["tick"] == changed["tick"] == before["tick"] + 1
    assert position(edited) == [-7, -6]
    assert changed["result"]["marked"] == before["result"]["marked"] + 1
    for field in ("ordinary", "left", "timer"):
        assert changed["result"][field] == before["result"][field], field
    assert after_status["result"]["game_tick"] == status["result"]["game_tick"]
    edit_picture = capture("edited")
    drain()
    verify(edit_picture, edit["tick"])
    assert edit_picture["reply"]["result"]["newer_tick"] == edit["tick"]

    settings = mcp.tool("settings", operation="list")["result"]["controls"]
    setting, = [control for control in settings if control.get("label") == "Ship speed"]
    assert setting["owner"] == "shared" and setting["value"] == 1, setting
    assert setting.get("min") == 1 and setting.get("max") == 2, setting
    setting_reply = mcp.tool("settings", operation="set", key=setting["key"], value=1.5)
    setting_read = counters()
    assert setting_read["tick"] == setting_reply["tick"] and setting_read["result"]["speed"] == 1.5

    if target != "offscreen":
        mcp.tool("time", operation="resume")
        resumed = False
        for index in range(10):
            candidate = capture(f"running-{index}")
            drain()
            frame = candidate["reply"]["result"]
            verify(candidate, setting_reply["tick"])
            if frame["fraction"] < 1 and frame["older_tick"] < frame["newer_tick"]:
                if position(reads[frame["older_tick"]]) != position(reads[frame["newer_tick"]]):
                    resumed = True
                    break
        assert resumed, "no moving picture had an interpolation fraction under one"
        mcp.tool("time", operation="pause")

    mcp.tool("time", operation="step", ticks=1)
    for _ in range(4):
        drain(800)
        kinds = {row.get("event") for row in profile_events if row.get("id") == profile}
        if {"frame", "profile"} <= kinds:
            break
    frames = [row["result"]["frame"] for row in profile_events if row.get("event") == "frame"]
    rules = [row["result"]["rules"] for row in profile_events if row.get("event") == "profile"]
    assert any(frame["rows"] for frame in frames), frames
    assert any(any("ordinary" in rule["rule"] for rule in group) for group in rules), rules
    mcp.tool("profile", operation="stop", subscription=profile)
    mcp.tool("unsubscribe", subscription=watch)

    mcp.tool("edit", operation="resource", name="Clock", field=["refuse"], value=True)
    before_refusal = mcp.tool("status")
    refusal = mcp.tool("time", operation="step", ticks=1, refused=True)
    assert refusal["tick"] == before_refusal["tick"]
    assert "planned refusal" in refusal["error"]
    logged, = mcp.tool("log")["errors"]
    assert logged["error_code"] == refusal["error_code"] and logged["error"] == refusal["error"]
    assert mcp.tool("log")["errors"] == []

    source = game / "src/rules.rs"
    source.write_text(source.read_text().replace("    clock.ordinary += 1;",
                       "    let _planted = 2.0_f32 * 8.0;\n    clock.ordinary += 1;"))
    checked = mcp.tool("check", refused=True)
    assert not checked["success"], checked
    float_finding, = [finding for finding in checked["findings"]
                      if finding["code"] == "clippy::float_arithmetic"]
    assert float_finding["span"]["file"].endswith("src/rules.rs")
    assert float_finding["span"]["line"] and float_finding["suggestion"]
    assert mcp.tool("stop")["stopped"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=("offscreen", "mac-metal", "chrome-webgpu"))
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    output = (args.output or EVIDENCE / args.target).resolve()
    run_target(args.target, output)


def run_target(target, output):
    output.mkdir(parents=True, exist_ok=True)
    # Native build diagnostics may embed the build directory. Keep it
    # outside the source checkout, as the installed tool proof requires.
    with tempfile.TemporaryDirectory(prefix="thrum-sdk-mcp-", dir="/private/tmp") as work:
        work = Path(work)
        build_log = output / "build.log"
        tool, revision, env, wasm = installed(work, build_log)
        (output / "revision.txt").write_text(revision + "\n")
        env["CARGO_TARGET_DIR"] = str(Path(env["CARGO_TARGET_DIR"]).with_name("mcp"))
        tools_path = [env["PATH"]]
        if wasm:
            tools_path.append(str(Path(wasm).parent))
        env["PATH"] = os.pathsep.join([*tools_path, "/usr/bin", "/bin"])
        game = work / f"starboard-{os.getpid()}"
        run(build_log, [tool, "new", game, "--template", "2d"], work, env)
        for stem in ("lib", "rules"):
            shutil.copyfile(FIXTURE / f"{stem}.rs.in", game / "src" / f"{stem}.rs")
        display = nullcontext()
        if target != "offscreen":
            console = work / "console"
            run(build_log, ["/usr/bin/swiftc", ROOT / "scripts/sdk_tools_page_key.swift",
                            "-o", console], work)
            wake_display(build_log, console)
            display = process(build_log, ["/usr/bin/caffeinate", "-di", "-w", str(os.getpid())], work, env)
        native = target == "mac-metal"
        builds = output / "lease-builds.jsonl"
        builds.unlink(missing_ok=True)
        if native:
            # MCP's start builds the game the way `thrum run` does (development build, Mac target):
            # build it before the lease, and the start's own build is then fresh.
            lease_build.prebuild([tool, "run"], game, env, builds)
        # Native MCP launches are always accessory windows in the installed SDK.
        # An inherited attended override must not leave those windows without a lease.
        # The lease starts after the tool, game and console helper are built.
        with background_launch.native_entry(existing=not native, force_background=native), \
                display, (output / "tool-stderr.log").open("w") as stderr, \
                (output / "transcript.jsonl").open("w") as transcript:
            env = background_launch.with_lease(env)
            if native:
                env = lease_build.guard(env, builds)
            leased = target == "mac-metal" and background_launch.display_metadata(env)
            child = subprocess.Popen([tool, "mcp"], cwd=game, env=env, stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, stderr=stderr, start_new_session=not leased)
            try:
                drive(Mcp(child, transcript), game, output, target)
                child.stdin.close()
                assert child.wait(timeout=10) == 0
            finally:
                if child.poll() is None:
                    if leased:
                        stop(child)
                    else:
                        os.killpg(child.pid, signal.SIGTERM)
                        child.wait(timeout=10)
        if native:
            summary = lease_build.check_lease(builds)
            assert summary["first_builds_in_lease"], "MCP's start ran no guarded build"
            (output / "lease-builds.json").write_text(json.dumps(summary, indent=2) + "\n")


if __name__ == "__main__":
    main()
