#!/usr/bin/env python3
"""Prove the unattended launch policy using actual AppKit windows and submitted Metal frames."""

import argparse
import datetime
from contextlib import ExitStack, contextmanager
import hashlib
import json
import os
import plistlib
import re
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time

import background_launch
import session_sockets as sockets
import session_windowed
import covered_window
import statistics
from sim2d_conformance import ROOT, identity

EVIDENCE = ROOT / ".orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP6"
BOUNDED_EVIDENCE = ROOT / ".orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP9/bounded"
SCRATCH = ROOT / "tmp/wp6-background-windows"


def wait(test, label, seconds=30):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if result := test():
            return result
        time.sleep(0.025)
    raise RuntimeError(f"Timed out waiting for {label}")


def clean_env(**settings):
    env = {key: value for key, value in os.environ.items()
           if not key.startswith("THRUM_") and key != "ORCHESTRATE_ROLE"}
    return dict(env, **settings)


@contextmanager
def process(args, log, *, env=None, owned=False):
    with log.open("w") as stream:
        proc = subprocess.Popen([str(arg) for arg in args], cwd=ROOT, env=env, stdout=stream,
                                stderr=subprocess.STDOUT, start_new_session=not owned)
        try:
            yield proc
        finally:
            if proc.poll() is None:
                (os.kill if owned else os.killpg)(proc.pid, signal.SIGTERM)
                try:
                    proc.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    (os.kill if owned else os.killpg)(proc.pid, signal.SIGKILL)
                    proc.wait(timeout=5)


def screens(observer):
    return json.loads(subprocess.check_output([observer, "screens"], text=True))["displays"]


def observer_binary(stage):
    observer = stage / "observe"
    subprocess.run(["/usr/bin/swiftc", ROOT / "scripts/background_windows_observer.swift",
                    "-o", observer], cwd=ROOT, check=True)
    return observer


def await_observer(log):
    return wait(lambda: log.events("ready"), "AppKit workspace observer before spawn")[0]


def check_no_activation(log, pids):
    ready = log.events("ready")[0]
    assert ready["front"] not in pids and ready["pid"] not in pids
    activations = log.events("activation")
    assert not [row for row in activations if row["pid"] in (set(pids) | {ready["pid"]})], activations
    samples = log.events("stack")
    assert samples, "window-server samples missing"
    assert all(row["front"] not in (set(pids) | {ready["pid"]}) and not row["witness_key"] and not row["cover_key"] and not row["probe_key"]
               for row in samples)
    # Owner app changes are allowed. The only prohibited activation belongs to
    # a launched PID or the nonactivating observer/witness itself.


def check_stack(log, receipts):
    ready = log.events("ready")[0]
    assert ready["number"] != 0
    expected = {(row["pid"], row["number"]): row for row in receipts}
    saw = set()
    for sample in log.events("stack"):
        numbers = [(row["pid"], row["number"]) for row in sample["windows"]]
        witness = (ready["pid"], ready["number"])
        for identity in expected.keys() & set(numbers):
            assert witness in numbers, ("witness missing while the game was ordered", sample)
            assert numbers.index(witness) < numbers.index(identity), ("game above witness", sample)
            assert sample["windows"][numbers.index(identity)]["layer"] == 0, sample
            saw.add(identity)
    assert saw == expected.keys(), ("ordered windows missing from window-server list", expected.keys() - saw)
    return expected


def check_game(log, pid, *, controls=False, draw=True, settled=True, multiple=False):
    rows = log.read()
    if multiple:
        rows = [row for row in rows if row["pid"] == pid]
    assert rows and all(row["pid"] == pid for row in rows), rows
    def events(event):
        return [row for row in rows if row["event"] == event]
    kinds = ["game"] + (["settled"] if settled else []) + (["first_submission"] if draw else [])
    assert all(events(kind) for kind in kinds), rows
    # The game runs as an accessory app (policy 1). AppKit can report prohibited (2) for a moment; neither
    # can activate or take focus. Only a regular app (0) could.
    assert not any(row["active"] or row["key"] or row["event"] == "became_key" or row["policy"] not in (1, 2)
                   for row in rows), rows
    assert all(row["ordered"] and row["level"] == 0 for row in events("game")), rows
    panels = events("controls")
    assert bool(panels) == controls, rows
    if controls:
        assert all(panel["ordered"] and panel["level"] == 0
                   and panel["display"] == events("game")[0]["display"] for panel in panels)
    return events("game") + panels


def display_for(observer, receipt):
    return next(row for row in screens(observer) if row["id"] == receipt["display_id"])


def area_bounds(screen, rect):
    """A run area in AppKit coordinates less what the menu bar covers: where thrum-app places a window."""
    fx, fy, fw, fh = screen["frame"]
    vx, vy, vw, vh = screen["visible"]
    x, y, w, h = rect
    left, right = max(fx + x, vx), min(fx + x + w, vx + vw)
    top, bottom = min(fy + fh - y, vy + vh), max(fy + fh - y - h, vy)
    return [left, bottom, right - left, top - bottom]


def inside(frame, bounds):
    x, y, w, h = frame
    bx, by, bw, bh = bounds
    return bx <= x and x + w <= bx + bw and by <= y and y + h <= by + bh


def area_argument(lease):
    return ",".join(str(value) for value in lease["area_rect"])


def check_in_area(windows, screen, lease):
    """Every receipt's window lies on the shared display, wholly inside its lease's run area."""
    bounds = area_bounds(screen, lease["area_rect"])
    for row in windows:
        assert row["display"] == lease["display_id"], row
        assert inside(row["frame"], bounds), ("window outside its run area", row["frame"], bounds, lease["area"])
    return bounds


def area_released(lease, pgid):
    """The host's report that a lease's area is no longer held by its run, or None while it is."""
    status = background_launch.host_status()
    if status is None:
        return {"host": "exited"}
    row = status["areas"][lease["area"] - 1]
    if row["state"] == "free" or row["pgid"] != pgid:
        return {**row, "host_pid": status["host_pid"], "time": time.monotonic()}
    return None


def check_physical_cover(log, submissions, physical):
    ready = log.events("ready")[0]
    cover, probe = ready["physical_cover"], ready["physical_probe"]
    # The observer logs every state change, not identical snapshots.
    stacks = log.events("stack")
    start = min(row["time"] for row in submissions)
    end = max(row["time"] for row in submissions)
    before = [row for row in stacks if row["time"] <= start]
    assert before and cover and probe
    main_screen = next(row for row in ready["displays"] if row["main"])
    px, py, pw, ph = physical["frame"]
    quartz = [px, main_screen["frame"][3] - py - ph, pw, ph]
    for sample in [before[-1], *(row for row in stacks if start < row["time"] <= end)]:
        ordered = [row["number"] for row in sample["windows"]]
        assert ordered.index(cover) < ordered.index(probe), sample
        assert not sample["cover_key"] and not sample["probe_key"] and not sample["probe_visible"], sample
        bounds = sample["windows"][ordered.index(cover)]["bounds"]
        assert [bounds["X"], bounds["Y"], bounds["Width"], bounds["Height"]] == quartz, bounds


def native(stage, output, observer, program, physical):
    workspace = output / "workspace.jsonl"
    log = sockets.Log(workspace)
    game_logs = {}
    starts = {}
    with background_launch.virtual_display(clean_env()) as (env, receipt):
        screen = display_for(observer, receipt)
        env.update(THRUM_BACKGROUND_CONTROLS="1", THRUM_FRAMES="360")
        with process([observer, "physical-cover", screen["index"]], workspace):
            await_observer(log)
            with ExitStack() as children:
                peers = []
                for name, x in (("left", 32), ("right", 180)):
                    journal = output / f"{name}.window.jsonl"
                    game_logs[name] = sockets.Log(journal)
                    arguments = [program, "window-host", stage / f"{name}.session.jsonl",
                                 stage / f"{name}.control", 3600, x]
                    child = children.enter_context(process(arguments, output / f"{name}.log",
                                                           env=dict(env, THRUM_WINDOW_REPORT=str(journal)), owned=True))
                    peers.append(child)
                    starts[name] = child.pid
                wait(lambda: any(
                    {row["pid"] for row in stack["windows"]} >= set(starts.values())
                    for stack in log.events("stack")), "both game PIDs ordered concurrently")
                for child in peers:
                    assert child.wait(timeout=45) == 0, child.pid
            time.sleep(0.3)
            check_no_activation(log, list(starts.values()))
            windows = []
            submissions = []
            for journal, child in zip(game_logs.values(), peers, strict=True):
                windows.extend(check_game(journal, child.pid, controls=True))
                submissions.extend(journal.events("first_submission"))
            assert all(row["wants_focus"] and row["wants_top"] for row in windows if row["event"] == "game")
            assert all(row["display"] == screen["id"] for row in windows + submissions)
            area = check_in_area(windows + submissions, screen, receipt)
            games = [row for row in windows if row["event"] == "game"]
            assert max(row["frame"][0] for row in games) < min(row["frame"][0] + row["frame"][2] for row in games)
            check_stack(log, windows)
            check_physical_cover(log, submissions, physical)
    # The area is free once the run's windows are gone and the lease has ended.
    freed = wait(lambda: area_released(receipt, os.getpgrp()), "the native run's area freed")
    return {"pids": starts, "windows": windows, "submissions": submissions, "screen": screen,
            "physical_screen": physical, "lease": receipt, "area_bounds": area, "area_freed": freed}


def display_fixture(output):
    env = clean_env()
    fixtures = ["cargo", "test", "--offline", "--locked", "-p", "thrum-app", "--lib",
                "background::tests"]
    with (output / "fixture.log").open("w") as stream:
        subprocess.run(fixtures, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT, check=True,
                       env=dict(env, CARGO_PROFILE_TEST_DEBUG="0", CARGO_INCREMENTAL="0"))


def displays(output, observer, program, target_id):
    env = clean_env(ORCHESTRATE_ROLE="build")
    arms = {}
    for arm in ("name", "index", "unknown", "invalid-index"):
        all_screens = screens(observer)
        screen = next(row for row in all_screens if row["id"] == target_id)
        dest = output / arm
        dest.mkdir()
        path = dest / "window.jsonl"
        workspace = dest / "workspace.jsonl"
        log = sockets.Log(workspace)
        with process([observer, "observe", screen["index"]], workspace):
            all_screens = await_observer(log)["displays"]
            screen = next(row for row in all_screens if row["id"] == target_id)
            selector = {
                "name": screen["name"], "index": str(screen["index"]),
                "unknown": "Unattached Thrum test display", "invalid-index": "0",
            }[arm]
            arms[arm] = {"selector": selector, "expected": screen, "screens": all_screens}
            args = [program, "window-host", dest / "session.jsonl", dest / "control", 3600]
            game_log = dest / "process.log"
            with process(args, game_log, env=dict(env, THRUM_DISPLAY=selector, THRUM_WINDOW_REPORT=str(path))) as probe:
                pid = probe.pid
                if arm in {"name", "index"} and screen.get("shared"):
                    # A window on the shared display needs its lease's run area, which a name or index lacks.
                    assert probe.wait(timeout=20) != 0 and not path.exists()
                    assert "without a run area" in game_log.read_text(), game_log.read_text()
                elif arm in {"name", "index"}:
                    journal = sockets.Log(path)
                    wait(lambda: journal.events("settled"), f"actual window on the display selected by {arm}")
                    row = check_game(journal, pid, draw=False)[0]
                    assert row["display"] == screen["id"] and row["screen"] == screen["frame"], row
                    x, y, w, h = row["frame"]
                    vx, vy, vw, vh = screen["visible"]
                    assert x >= vx and y >= vy and x + w <= vx + vw and y + h <= vy + vh, row
                else:
                    assert probe.wait(timeout=20) != 0 and not path.exists()
                    answer = game_log.read_text()
                    for option in all_screens:
                        assert f"{option['name']} (ID {option['id']})" in answer, answer
            time.sleep(0.2)
            check_no_activation(log, [pid])
            if arm.startswith(("unknown", "invalid")) or screen.get("shared"):
                assert not any(win["pid"] == pid for entry in log.events("stack") for win in entry["windows"])
    return arms


def match(output, observer):
    leases = {}
    for arm, observer_mode in (("covered", "cover"), ("exposed", "witness")):
        dest = output / arm
        dest.mkdir()
        summary = dest / "match.json"
        workspace = dest / "workspace.jsonl"
        log = sockets.Log(workspace)
        with background_launch.virtual_display(clean_env()) as (env, lease), ExitStack() as witness:
            screen = display_for(observer, lease)
            leases[arm] = lease
            witness.enter_context(process([observer, observer_mode, screen["index"], area_argument(lease)],
                                          workspace))
            await_observer(log)
            path = dest / "command.log"
            command = [sys.executable, ROOT / "scripts/session_match.py", "windowed", "--target",
                       "mac-metal", "--output", summary]
            with process(command, path, env=env, owned=True) as run:
                rc = run.wait(timeout=210)
            time.sleep(0.3)
            if arm == "covered":
                assert rc != 0 and not summary.exists(), path
                record = next(json.loads(row) for row in path.read_text().splitlines()
                              if row.startswith('{"result": "deferred"'))
                assert not record["host_started"] and record["peer"] == "client", record
                assert record["window"]["display"] == screen["id"] and not record["window"]["visible"]
                scratch = Path(record["records"])
                pids = record["pids"]
                shutil.copyfile(scratch / "host.jsonl", dest / "host-lobby.jsonl")
                receipts = []
                for name, old in (("host", scratch / "host.window.jsonl"),
                                  ("client", scratch / "player-0/peer.window.jsonl")):
                    if name in pids:
                        saved = dest / f"{name}.window.jsonl"
                        shutil.copyfile(old, saved)
                        receipts.extend(check_game(sockets.Log(saved), pids[name],
                                                   draw=(name == "host" and record["peer"] == "client")))
                (dest / "deferral.json").write_text(json.dumps(record, indent=2))
                check_no_activation(log, list(pids.values()))
                assert all(row["display"] == screen["id"] for row in receipts), receipts
                check_in_area(receipts, screen, lease)
                check_stack(log, receipts)
            else:
                assert rc == 0 and summary.exists(), path
                record = json.loads(summary.read_text())
                assert record["result"] == "pass" and record["committed_ticks_per_peer"] == 3600, record
                assert min(record[peer]["frames"] for peer in ("host", "client")) >= 600, record
                raw = Path(record["raw_records"])
                authority = sockets.Log(raw / "host.jsonl")
                replica = sockets.Log(raw / "client.jsonl")
                assert [(r["tick"], r["digest"]) for r in authority.events("digest")] == [
                    (r["tick"], r["digest"]) for r in replica.events("digest")]
                pids = record["window_pids"]
                assert set(pids) == {"host", "client"} and pids["host"] != pids["client"]
                assert pids["host"] == authority.events("host")[0]["pid"]
                check_no_activation(log, list(pids.values()))
                receipts = [row for name, pid in pids.items()
                            for row in check_game(sockets.Log(raw / f"{name}.window.jsonl"), pid)]
                assert all(row["display"] == screen["id"] for row in receipts), receipts
                check_in_area(receipts, screen, lease)
                check_stack(log, receipts)
            exited = record["children"] if arm == "covered" else pids.values()
            for pid in exited:
                assert subprocess.run(["/bin/kill", "-0", str(pid)], capture_output=True).returncode, pid
        # Each arm's area is free once its run's windows are gone.
        leases[arm]["area_freed"] = wait(lambda: area_released(lease, os.getpgrp()), f"{arm} area freed")
    # Both runs leased the one shared display.
    assert leases["covered"]["display_id"] == leases["exposed"]["display_id"], leases
    assert leases["covered"]["uuid"] == leases["exposed"]["uuid"], leases
    return {"displays": leases, "deferral": "covered/deferral.json", "match": "exposed/match.json"}


def launch_services(stage, output, observer, env, screen):
    bundle = stage / "LaunchSettings.app"
    binary = bundle / "Contents/MacOS/LaunchSettings"
    binary.parent.mkdir(parents=True)
    shutil.copyfile(observer, binary)
    binary.chmod(0o755)
    (bundle / "Contents/Info.plist").write_bytes(plistlib.dumps({
        "CFBundleIdentifier": f"org.thrum.launch-settings.{os.getpid()}",
        "CFBundleExecutable": binary.name, "CFBundlePackageType": "APPL", "LSUIElement": True,
    }))
    subprocess.run(["/usr/bin/codesign", "--force", "--sign", "-", bundle], capture_output=True, check=True)
    js = ROOT / "scripts/background_launch.mjs"
    commands = {}
    pids = []
    for mode in ("python", "node"):
        record = output / f"launch-services-{mode}.json"
        if mode == "python":
            command = background_launch.open_background(str(bundle), "settings", str(record), base=env)
        else:
            args = subprocess.check_output(
                ["node", "--input-type=module", "-e",
                 f'import {{openBackground}} from {json.dumps(js.as_uri())}; '
                 'console.log(JSON.stringify(openBackground(...process.argv.slice(1))))',
                 str(bundle), "settings", str(record)], env=env, text=True)
            command = ["/usr/bin/open", *json.loads(args)]
        subprocess.run(command, env=env, timeout=20, check=True)
        loaded = json.loads(record.read_text())
        assert loaded["THRUM_BACKGROUND"] == "1"
        assert loaded["THRUM_DISPLAY"] == screen["name"]
        assert loaded[background_launch.VIRTUAL_ID] == str(screen["id"])
        pids.append(int(loaded["pid"]))
        commands[mode] = command
    return commands, pids


def command_display(path):
    receipts = [row for line in path.read_text().splitlines() if line.startswith("{")
                for row in [json.loads(line)] if row.get("result") in {"ready", "released"}]
    assert len(receipts) == 2, receipts
    ready, released = receipts
    assert ready["display_id"] == released["display_id"] and released["freed"], receipts
    return ready


def physical_refusals(output, lease_env):
    results = []
    for mode in ("extent", "output-scale", "output-scale-mode", "fullscreen-motion"):
        for label, env in (("clean", clean_env()),
                           ("role-default", clean_env(ORCHESTRATE_ROLE="build")),
                           ("leased", lease_env),
                           ("leased-with-attended-flag", dict(lease_env, THRUM_BACKGROUND="0"))):
            path = output / f"refused-{mode}-{label}"
            result = subprocess.run(
                [sys.executable, ROOT / "scripts/apple_presentation.py", mode, "--target", "mac-metal",
                 "--output", path], env=env, capture_output=True, text=True, timeout=12)
            assert result.returncode == 75 and not path.exists(), result
            assert "requires an attended built-in display" in result.stderr, result
            results.append({"command": mode, "admission": label, "exit": result.returncode,
                            "message": result.stderr.strip()})
    deliberate = background_launch.physical_panel("Mac extent", clean_env(
        THRUM_BACKGROUND="0", ORCHESTRATE_ROLE="build", THRUM_DISPLAY="2"))
    assert deliberate["THRUM_REQUIRE_BUILTIN_DISPLAY"] == "1"
    assert deliberate["THRUM_BACKGROUND"] == "0" and "THRUM_DISPLAY" not in deliberate
    return results


def presentation_dispatch(output, observer):
    # Exercise the CLI and the real display allocator without repeating the
    # full GPU timing comparisons in the Chrome-locked launcher check.
    probe = """
import subprocess
import sys
from unittest.mock import patch
import apple_presentation
import background_launch

mode, target = sys.argv[1:]
sys.argv = ["apple_presentation.py", mode, "--target", "mac-metal", "--output", target]
def measure(*args, **kwargs):
    lease = background_launch.display_metadata()
    assert lease and lease["display_id"] in background_launch.online_displays()
    return {"entered_window_measurement": True}
hook = {"governor": "apple_governor_proof.mac_governor",
        "paired": "apple_paired_proof.mac_paired"}[mode]
# The display host, not the lease, confirms a fresh AppKit client sees the display.
with patch(hook, side_effect=measure) as called:
    apple_presentation.main()
    called.assert_called_once()

"""
    results = {}
    for mode in ("governor", "paired"):
        dest = output / f"{mode}-dispatch"
        driver = output / f"{mode}-dispatch.log"
        env = clean_env(PYTHONPATH=str(ROOT / "scripts"))
        with process([sys.executable, "-c", probe, mode, dest], driver, env=env) as run:
            assert run.wait(timeout=45) == 0, driver
        lease = command_display(driver)
        report = json.loads((dest / f"{mode}.json").read_text())
        assert report["entered_window_measurement"] and report["display_id"] == lease["display_id"]
        assert report["display_name"] == lease["name"] and report["refresh_timing"] == "simulated"
        # command_display asserted the host reported the run's area freed.
        results[mode] = str((dest / f"{mode}.json").relative_to(output))
    return results


def standalone_mcp(output, observer, physical):
    sdk = output / "standalone-mcp"
    journal = output / "standalone-mcp-window.jsonl"
    workspace = sockets.Log(output / "standalone-mcp-workspace.jsonl")
    driver = output / "standalone-mcp-driver.log"
    env = clean_env(THRUM_WINDOW_REPORT=str(journal))
    command = [sys.executable, ROOT / "scripts/sdk_mcp.py", "mac-metal", "--output"]
    denied_output = output / "standalone-mcp-denied"
    denied = subprocess.run([*command, denied_output], capture_output=True, text=True, timeout=30,
                            env=dict(env, THRUM_BACKGROUND="0", THRUM_VIRTUAL_DISPLAY_FAULT="api"))
    assert denied.returncode == 75 and not denied_output.exists() and not journal.exists(), denied
    (output / "standalone-mcp-denied.log").write_text(denied.stderr)
    with process([observer, "observe", physical["index"]], workspace.path):
        await_observer(workspace)
        with process([*command, sdk], driver, env=env) as run:
            assert run.wait(timeout=1200) == 0, driver
        lease = command_display(driver)
        rows = sockets.Log(journal)
        games = rows.events("game")
        assert len(games) == 1 and games[0]["display"] == lease["display_id"], games
        check_game(rows, games[0]["pid"], draw=False)
        check_no_activation(workspace, [games[0]["pid"]])
    pictures = json.loads((sdk / "pictures.json").read_text())
    assert len(pictures) >= 3 and all((sdk / item["image"]).stat().st_size for item in pictures)
    return {"lease": lease, "window": games[0], "pictures": "standalone-mcp/pictures.json",
            "attended_override_refused": "standalone-mcp-denied.log"}


def sdk_release_entrypoint(output):
    # The full release proof builds independent registry consumers. At this
    # boundary check its public CLI and make the Mac mode reach display admission
    # before doing package work. Its native placement and steering are proved
    # by the full mac-metal run.
    cli = [sys.executable, ROOT / "scripts/sdk_publish_ready.py"]
    help_result = subprocess.run([*cli, "--help"], env=clean_env(), capture_output=True,
                                 text=True, timeout=15, check=True)
    for mode in ("mac-metal", "package", "docs", "chrome-webgpu"):
        assert mode in help_result.stdout, help_result.stdout
    (output / "sdk-release-help.log").write_text(help_result.stdout)
    denied_output = output / "sdk-release-denied"
    driver = output / "sdk-release-denied.log"
    with process([*cli, "mac-metal", "--output", denied_output], driver,
                 env=clean_env(THRUM_VIRTUAL_DISPLAY_FAULT="api")) as run:
        assert run.wait(timeout=30) == 75 and not denied_output.exists(), driver
    check_display_deferral(driver, "api", "resolve CGVirtualDisplay API")
    return {"modes": "sdk-release-help.log", "display_deferral": driver.name}


def launchers(stage, output, observer, physical):
    workspace = output / "workspace.jsonl"
    log = sockets.Log(workspace)
    env = clean_env()
    assert not background_launch.requested(env), "owner defaults must stay interactive"
    attended = background_launch.attended(env, built_in=True)
    assert attended["THRUM_BACKGROUND"] == "0" and "THRUM_DISPLAY" not in attended
    assert attended["THRUM_REQUIRE_BUILTIN_DISPLAY"] == "1"
    with background_launch.virtual_display(env) as (env, lease):
        screen = display_for(observer, lease)
        refusals = physical_refusals(output, env)
        for label, display, expected in (("physical", physical["id"], 0), ("virtual", screen["id"], 75)):
            path = output / label
            qualified = subprocess.run([sys.executable, ROOT / "scripts/qualify_mac_m2.py",
                                        "--output", path, "--preflight-display", str(display)],
                                       env=clean_env(), capture_output=True, text=True)
            assert qualified.returncode == expected, qualified
            assert json.loads((path / "display-eligibility.json").read_text())["eligible"] == (expected == 0)
        with process([observer, "observe", screen["index"]], workspace):
            await_observer(log)
            launch_args, pids = launch_services(stage, output, observer, env, screen)
            sdk = output / "sdk"
            with process([sys.executable, ROOT / "scripts/sdk_tools_page.py", "mac-metal",
                          "--background-smoke", "--output", sdk], output / "sdk-driver.log", env=env, owned=True) as run:
                assert run.wait(timeout=1200) == 0, "SDK smoke failed; see sdk-driver.log"
            observed = json.loads((sdk / "launches.json").read_text())
            assert len(observed) == 2 and "--headless=new" in observed[1]["args"], observed
            assert "--user-data-dir=" in observed[1]["args"], observed
            restart = json.loads((sdk / "restart.json").read_text())
            assert restart["pid"] != observed[0]["pid"] and "/game-1 " in restart["args"], restart
            mcp = json.loads((sdk / "mcp-launch.json").read_text())
            pids.extend(row["pid"] for row in [*observed, restart, mcp])
            time.sleep(0.3)
            check_no_activation(log, pids)
        for child in (observed[0], restart):
            # A replacement is stopped once its first real submission has
            # proven placement. It need not outlive the later occlusion timer.
            windows = check_game(sockets.Log(sdk / "window.jsonl"), child["pid"],
                                 settled=child is observed[0], multiple=True)
            assert windows[0]["display"] == screen["id"], windows
        mcp_windows = check_game(sockets.Log(sdk / "mcp-window.jsonl"), mcp["pid"], draw=False)
        assert mcp_windows[0]["display"] == screen["id"], mcp_windows
        input_record = json.loads((sdk / "native-input.record.json").read_text())
        assert [row["step"]["code"] for row in input_record["steps"]] == ["F1"] * 3, input_record
        click = json.loads((sdk / "background-input.json").read_text())
        assert click["f1Opened"].startswith("http://127.0.0.1:") and click["click"], click
        result = {"screen": screen, "lease": lease, "launch_services": launch_args, "sdk_children": [*observed, restart, mcp],
                "sdk_input": "sdk/background-input.json", "owner": "interactive",
                "attended": {"THRUM_BACKGROUND": "0", "THRUM_REQUIRE_BUILTIN_DISPLAY": "1"}}
    return {**result, "physical_refusals": refusals,
            "presentation_dispatch": presentation_dispatch(output, observer),
            "entrypoints": window_entrypoints(stage, output, observer),
            "sdk_release": sdk_release_entrypoint(output),
            "standalone_mcp": standalone_mcp(output, observer, physical)}


def window_entrypoints(stage, output, observer):
    entries = [
        ("window-check", "game_ui.py", ["window", "--target", "mac-metal"], "summary.json"),
        ("window-capture", "apple_presentation.py", ["extent", "--target", "mac-metal", "--window-only"],
         "extent.json"),
    ]
    outputs = {label: window_entrypoint(stage, output, label, script, args, summary)
               for label, script, args, summary in entries}
    # Both runs leased the one shared display. It has one 2x mode, so no caller chooses a 1x display.
    assert outputs["window-check"]["display"]["display_id"] == outputs["window-capture"]["display"]["display_id"]
    return outputs


def window_entrypoint(stage, output, label, script, args, summary, *, env=None, screen=None):
    # Runtime transition capture uses a raw spool. Only the compact join,
    # hashes and checked traces belong in the shared evidence folder.
    capture = label.startswith("window-capture")
    path = (stage if capture else output) / label
    stdout = output / f"{label}.log"
    settings = ({"CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_INCREMENTAL": "0"}
                if label == "window-check" else {})
    command = [sys.executable, ROOT / "scripts" / script, *args, "--output", path]
    with process(command, stdout, env=clean_env(**settings) if env is None else env,
                 owned=env is not None) as run:
        assert run.wait(timeout=900) == 0, stdout
    ready = command_display(stdout) if screen is None else {"display_id": screen["id"], "name": screen["name"]}
    record = json.loads((path / summary).read_text())
    assert record["display_id"] == ready["display_id"] and record["refresh_timing"] == "simulated"
    journals = sorted(path.glob("*/window.jsonl"))
    assert journals, path
    for journal in journals:
        rows = sockets.Log(journal)
        submissions = rows.events("first_submission")
        assert submissions and submissions[0]["display"] == ready["display_id"], journal
        # A bounded capture can finish on the first successful readback,
        # before the occlusion admission timer used by the match.
        check_game(rows, submissions[0]["pid"], settled=False)
    if capture:
        for arm in record["rows"]:
            if screen is not None:
                assert arm["window"]["scale"] == screen["scale"], arm
                assert arm["window"]["monitor_backing"] == screen["frame"][2:], arm
                assert arm["window"]["points"] == arm["window"]["backing"] == [640, 360], arm
            raw = path / arm["arm"] / "submitted.rgba"
            assert raw.stat().st_size == 4 * arm["window"]["backing"][0] * arm["window"]["backing"][1]
            with raw.open("rb") as stream:
                assert hashlib.file_digest(stream, "sha256").hexdigest() == arm["rgba_sha256"]
            raw.unlink()
        shutil.copytree(path, output / label)
    return {"command": list(map(str, command)), "display": ready, "screen": screen,
            "summary": summary, "overrides": settings}


def live_pid(pid):
    # kill -0 alone also accepts a dead, unreaped zombie.
    state = subprocess.run(["/bin/ps", "-o", "stat=", "-p", str(pid)],
                           capture_output=True, encoding="utf-8", errors="replace", check=False).stdout.strip()
    return bool(state and not state.startswith("Z"))


def wrapper(program, output, *, release=None):
    command = [program, "window-host", output / "game.jsonl", output / "control", 3600]
    if release is not None:
        # Keep a real game drawing until the outside observer has seen its
        # neighbor disappear. The supervisor then returns normally with the
        # live game still in the lease group, so the wrapper must drain it.
        supervise = """
from pathlib import Path
import subprocess
import sys
import time

release, *command = sys.argv[1:]
game = subprocess.Popen(command)
while not Path(release).exists():
    if game.poll() is not None:
        sys.exit(f"leased neighbor exited before release: {game.returncode}")
    time.sleep(.025)
if game.poll() is not None:
    sys.exit(f"leased neighbor was not alive at release: {game.returncode}")
"""
        command = [sys.executable, "-c", supervise, release, *command]
    return [sys.executable, ROOT / "scripts/background_launch.py", "--record", output / "lease.json", "--", *command]


def observed_in_area(sample, window, lease):
    """The outside observer saw the window wholly inside its lease's run area of the shared display."""
    display = next((row["bounds"] for row in sample["display_bounds"] if row["id"] == lease["display_id"]), None)
    if display is None:
        return False
    x, y, width, height = lease["area_rect"]
    area = [display[0] + x, display[1] + y, width, height]
    for row in sample["windows"]:
        if row["pid"] == window["pid"] and row["number"] == window["number"]:
            bounds = row["bounds"]
            return inside([bounds["X"], bounds["Y"], bounds["Width"], bounds["Height"]], area)
    return False


def ready_row(lines):
    rows = [json.loads(row) for row in lines if row.startswith("{") and row.endswith("}")]
    return next((row for row in rows if row.get("result") == "ready"), None)


def live_wrapper(run, output, log):
    wait(lambda: (output / "lease.json").exists(), "allocated run display")
    assert run.poll() is None
    lease = json.loads((output / "lease.json").read_text())
    journal = sockets.Log(output / "window.jsonl")
    window = wait(lambda: journal.events("first_submission"), "ordinary game submitted")[0]
    assert window["display"] == lease["display_id"] and window["pid"] != run.pid
    def on_display():
        return next((sample for sample in log.events("stack")
                     if observed_in_area(sample, window, lease)), None)
    return lease, window, wait(on_display, "outside WindowServer observer saw the live run window in its area")


def interrupted_match(output, log):
    output.mkdir()
    driver = output / "launcher.log"
    summary = output / "match.json"
    command = [sys.executable, ROOT / "scripts/session_match.py", "windowed", "--target", "mac-metal",
               "--output", summary]
    with process(command, driver, env=clean_env()) as run:
        def active_match():
            if run.poll() is not None:
                raise RuntimeError(f"windowed match exited before SIGKILL proof: {driver}")
            lines = driver.read_text().splitlines()
            lease = ready_row(lines)
            stage = next((Path(row.split(" in ", 1)[1]) for row in lines
                          if row.startswith("Windowed mac-metal steady in ")), None)
            if not (lease and stage):
                return None
            match = stage / "match"
            windows = [sockets.Log(match / path).events("first_submission") for path in
                       ("host.window.jsonl", "player-0/peer.window.jsonl")]
            if all(windows) and sockets.Log(match / "host.jsonl").events("start"):
                return lease, match, [rows[0] for rows in windows]
            return None

        lease, match, windows = wait(active_match, "both visible peers and active play", seconds=1200)
        display = lease["display_id"]
        relay = sockets.Log(match / "player-0/relay-start.jsonl").read()[0]
        pids = {window["pid"] for window in windows} | {relay["pid"]}
        assert len(pids) == 3 and all(window["display"] == display for window in windows)
        try:
            groups = {pid: os.getpgid(pid) for pid in pids}
            assert all(live_pid(pid) for pid in pids)
            before = wait(lambda: next((row for row in log.events("stack") if all(
                observed_in_area(row, window, lease) for window in windows)), None),
                "outside observer saw both live match windows in their area")
            killed = time.monotonic()
            run.kill()
            assert run.wait(timeout=6) == -signal.SIGKILL
            empty = wait(lambda: next((row for row in log.events("stack")
                if row["time"] >= killed and display in row["online"] and not any(
                    win["pid"] in pids or win["group"] == run.pid for win in row["windows"])), None),
                "all match windows gone", seconds=10)
            gone = wait(lambda: area_released(lease, run.pid), "match area freed", seconds=10)
            wait(lambda: not any(live_pid(pid) for pid in pids | {lease["helper_pid"]}),
                 "both peers, relay and display helper exited", seconds=10)
            assert set(groups.values()) == {run.pid}, groups
            assert not summary.exists()
            for name in ("host.window.jsonl", "player-0/peer.window.jsonl", "player-0/relay-start.jsonl"):
                shutil.copy2(match / name, output)
            shutil.rmtree(match.parent)
            return {"lease": lease, "windows": windows, "relay": relay, "groups": groups,
                    "before": before, "windows_gone": empty, "area_freed": gone,
                    "remaining_processes": [], "published_match": False}
        finally:
            # A failed proof must not leave the escaped relay it just detected.
            pid = relay["pid"]
            args = subprocess.run(["/bin/ps", "-ww", "-o", "command=", "-p", str(pid)],
                                  capture_output=True, encoding="utf-8", errors="replace", check=False).stdout
            if live_pid(pid) and "scripts/transport_relay.py" in args and str(match / "player-0") in args:
                os.kill(pid, signal.SIGTERM)
                wait(lambda: not live_pid(pid), "failed proof relay cleanup", seconds=5)


def interrupted_sdk_windows(output, log, program):
    output.mkdir()
    driver = output / "launcher.log"
    # Both SDK call forms share native_process. Use a Metal game from this
    # checkout and adapt only its command line and PID witness to that boundary.
    launcher = """
import os
from pathlib import Path
import signal
import sys
from contextlib import ExitStack
import background_launch
from sdk_crowd_match import native_process

program, output = map(Path, sys.argv[1:])
shim = '''
import os
from pathlib import Path
import sys
program, journal, control, x = sys.argv[1:5]
witness = Path(sys.argv[-1])
witness.write_text(f"pid {os.getpid()}" + chr(10))
os.execv(program, [program, "window-host", journal, control, "3600", x])
'''
with background_launch.native_entry(), ExitStack() as stack:
    for label, x, prefix in (("run", "32", ""), ("direct", "180", "thrum-")):
        command = [sys.executable, "-c", shim, program, output / f"{label}.game.jsonl",
                   output / f"{label}.control", x]
        native_process(stack, output / f"{label}.log", Path.cwd(),
                       dict(os.environ, THRUM_WINDOW_REPORT=str(output / f"{label}.window.jsonl")),
                       output / label, command, flag_prefix=prefix)
    (output / "ready").touch()
    signal.pause()
"""
    env = clean_env(PYTHONPATH=str(ROOT / "scripts"), THRUM_FRAMES="3600")
    with process([sys.executable, "-c", launcher, program, output], driver, env=env) as run:
        def sdk_windows():
            assert run.poll() is None, driver
            journals = [sockets.Log(output / f"{label}.window.jsonl").events("first_submission")
                        for label in ("run", "direct")]
            if (output / "ready").exists() and all(journals):
                return [events[0] for events in journals]

        windows = wait(sdk_windows, "both SDK subprocesses submitted on Metal")
        lease = ready_row(driver.read_text().splitlines())
        display = lease["display_id"]
        pids = {window["pid"] for window in windows}
        groups = {pid: os.getpgid(pid) for pid in pids}
        for pid, group in groups.items():
            if group != run.pid:
                # Close an escaped test window while its display is still available.
                os.kill(pid, signal.SIGTERM)
                wait(lambda: not live_pid(pid), "escaped SDK game cleanup", seconds=5)
        assert len(pids) == 2 and set(groups.values()) == {run.pid}, groups
        assert all(window["display"] == display for window in windows), windows
        before = wait(lambda: next((row for row in log.events("stack") if all(
            observed_in_area(row, window, lease) for window in windows)), None),
            "outside observer saw both SDK windows in their area")
        killed = time.monotonic()
        run.kill()
        assert run.wait(timeout=6) == -signal.SIGKILL
        empty = wait(lambda: next((row for row in log.events("stack")
            if row["time"] >= killed and display in row["online"] and not any(
                win["pid"] in pids or win["group"] == run.pid for win in row["windows"])), None),
            "SDK windows gone", seconds=10)
        gone = wait(lambda: area_released(lease, run.pid), "SDK area freed", seconds=10)
        wait(lambda: not any(live_pid(pid) for pid in pids | {lease["helper_pid"]}),
             "SDK games and display helper exited", seconds=10)
        return {"lease": lease, "windows": windows, "groups": groups,
                "before": before, "windows_gone": empty, "area_freed": gone,
                "remaining_processes": []}


def lifetime(output, observer, program, physical):
    # This separate process group owns a display that is already online when
    # the check starts observing. Let it end normally during the check.
    release = output / "release-preexisting"
    driver = output / "preexisting-lease.log"
    receipt = output / "preexisting-lease.json"
    launcher = [sys.executable, ROOT / "scripts/background_launch.py", "--record", receipt,
                "--", sys.executable, "-c",
                "from pathlib import Path; import sys, time\n"
                "while not Path(sys.argv[1]).exists(): time.sleep(.025)", release]
    with process(launcher, driver, env=clean_env()) as previous:
        lease = wait(lambda: json.loads(receipt.read_text()) if receipt.is_file() else None,
                     "independent lease before lifetime observer")
        return lifetime_observed(output, observer, program, physical, previous, lease, release)


def lifetime_observed(output, observer, program, physical, previous, lease, release):
    records = {}
    env = clean_env(THRUM_FRAMES="3600")
    log = sockets.Log(output / "workspace.jsonl")
    with process([observer, "lifetime", physical["index"]], log.path):
        baseline_screens = await_observer(log)["displays"]
        independent = lease["display_id"]
        temporary = {row["id"] for row in baseline_screens if row["temporary"]}
        assert independent in temporary, (lease, baseline_screens)
        persistent = {row["id"]: row for row in baseline_screens if row["id"] not in temporary}
        main = next(row["id"] for row in persistent.values() if row["main"])
        assert physical["id"] in persistent
        before_release = wait(lambda: next((row for row in log.events("stack")
                                            if independent in row["online"]), None),
                              "pre-existing lease online at observer startup")
        release.touch()
        assert previous.wait(timeout=20) == 0
        after_release = wait(lambda: area_released(lease, previous.pid),
                             "independent lease's area freed without affecting the check")
        for arm in ("normal", "game-crash", "launcher-kill"):
            dest = output / arm
            dest.mkdir()
            with process(wrapper(program, dest), dest / "launcher.log",
                         env=dict(env, THRUM_WINDOW_REPORT=str(dest / "window.jsonl"),
                                  THRUM_FRAMES="150" if arm == "normal" else "3600")) as run:
                lease, window, before = live_wrapper(run, dest, log)
                display = lease["display_id"]
                peer = None
                if arm == "launcher-kill":
                    concurrent = output / "concurrent"
                    concurrent.mkdir()
                    release_peer = concurrent / "release"
                    with process(wrapper(program, concurrent, release=release_peer), concurrent / "launcher.log",
                                 env=clean_env(THRUM_WINDOW_REPORT=str(concurrent / "window.jsonl"))) as other:
                        peer, peer_window, peer_before = live_wrapper(other, concurrent, log)
                        # The neighbor shares the display in another run area.
                        assert peer["display_id"] == display and peer["area"] != lease["area"], (peer, lease)
                        killed = time.monotonic()
                        run.kill()
                        assert run.wait(timeout=6) == -signal.SIGKILL
                        def empty_with_display():
                            return next((row for row in log.events("stack") if row["time"] >= killed
                                         and display in row["online"] and not any(
                                             win["pid"] == window["pid"] or win["group"] == run.pid for win in row["windows"])), None)
                        empty = wait(empty_with_display, "all run windows gone", seconds=10)
                        def freed_with_neighbor():
                            freed = area_released(lease, run.pid)
                            # The observer logs changes only, so the latest sample, which may be the
                            # windows-gone one itself, is the current state: the neighbor must be in it.
                            latest = log.events("stack")[-1]
                            sample = freed and latest["time"] >= empty["time"] and \
                                observed_in_area(latest, peer_window, peer) and latest
                            return sample and {"freed": freed, "neighbor": sample}
                        gone = wait(freed_with_neighbor, "run area freed with neighbor still live", seconds=10)
                        assert other.poll() is None
                        release_peer.touch()
                        assert other.wait(timeout=20) == 0
                        wait(lambda: not live_pid(peer["helper_pid"]) and not live_pid(peer_window["pid"]) and
                             area_released(peer, other.pid), "neighbor teardown")
                    records[arm] = {"before": before, "windows_gone": empty, "area_freed": gone,
                                    "other": peer, "other_before": peer_before}
                else:
                    if arm == "game-crash":
                        os.kill(window["pid"], signal.SIGKILL)
                    assert run.wait(timeout=20) == (137 if arm == "game-crash" else 0)
                    records[arm] = {"before": before}
                records[arm]["area_freed"] = wait(
                    lambda: not live_pid(lease["helper_pid"]) and not live_pid(window["pid"]) and
                    area_released(lease, run.pid), f"{arm} teardown", seconds=10)
                records[arm].update(lease=lease, game=window)
        full_match = interrupted_match(output / "windowed-match-kill", log)
        sdk = interrupted_sdk_windows(output / "sdk-window-kill", log, program)
        def persistent_bounds(sample):
            return {row["id"]: row["bounds"] for row in sample["display_bounds"] if row["id"] in persistent}

        original = persistent_bounds(before_release)
        assert original.keys() == persistent.keys(), before_release
        for row in log.events("stack"):
            assert row["main"] == main and persistent_bounds(row) == original, row
        check_no_activation(log, [record["game"]["pid"] for record in records.values()] + [peer_window["pid"]]
                            + [window["pid"] for run in (full_match, sdk) for window in run["windows"]])
    after = {row["id"]: row for row in screens(observer)}
    for display, screen in persistent.items():
        assert display in after and all(after[display][key] == screen[key]
                                        for key in ("frame", "scale", "builtin", "main")), (screen, after)
    return {"before": baseline_screens, "after": list(after.values()), "runs": records,
            "persistent_bounds": original,
            "preexisting_release": {"lease": lease, "before": before_release, "after": after_release},
            "windowed_match": full_match, "sdk_windows": sdk}


# WP9: a hung game ignores SIGTERM and never exits by itself. The disposition
# survives exec, so the real game binary keeps it.
HUNG_GAME = """
import os, signal, sys
signal.signal(signal.SIGTERM, signal.SIG_IGN)
os.execv(sys.argv[1], sys.argv[1:])
"""
BOUNDED_LIMIT = 12
BOUNDED_GRACE = 30


def helper_assertions(pid):
    """Lines of `pmset -g assertions` owned by this process."""
    listing = subprocess.run(["/usr/bin/pmset", "-g", "assertions"], capture_output=True, encoding="utf-8",
                             errors="replace", check=True).stdout
    return [line.strip() for line in listing.splitlines() if line.strip().startswith(f"pid {pid}(")]


def bounded_run(arm, dest, observer, program, log, check):
    """One leased ordinary game window, ended by its limit, its run's death, a stop or itself."""
    dest.mkdir()
    game = [program, "window-host", dest / "game.jsonl", dest / "control", 3600]
    if arm != "ordinary":
        game = [sys.executable, "-c", HUNG_GAME, *game]
    limit = [] if arm in ("ordinary", "parent-killed") else ["--limit", str(BOUNDED_LIMIT)]
    launcher = [sys.executable, ROOT / "scripts/background_launch.py", "--record", dest / "lease.json",
                *limit, "--", *game]
    env = clean_env(THRUM_WINDOW_REPORT=str(dest / "window.jsonl"),
                    THRUM_FRAMES="150" if arm == "ordinary" else "100000")
    record = {"arm": arm}
    if arm == "parent-killed":
        # The launching run is a parent process the check kills; the launcher stays alive.
        parent = """
import subprocess, sys, time
launcher = subprocess.Popen(sys.argv[2:], stdout=open(sys.argv[1], "w"), stderr=subprocess.STDOUT)
print(launcher.pid, flush=True)
time.sleep(100000)
"""
        run = subprocess.Popen([sys.executable, "-c", parent, dest / "launcher.log", *map(str, launcher)],
                               cwd=ROOT, env=env, stdout=subprocess.PIPE, text=True, start_new_session=True)
        launcher_pid = int(run.stdout.readline())
    else:
        run = subprocess.Popen([str(arg) for arg in launcher], cwd=ROOT, env=env,
                               stdout=(dest / "launcher.log").open("w"), stderr=subprocess.STDOUT,
                               start_new_session=True)
        launcher_pid = run.pid
    try:
        wait(lambda: (dest / "lease.json").exists(), f"{arm} leased run area", seconds=120)
        lease = json.loads((dest / "lease.json").read_text())
        display = lease["display_id"]
        journal = sockets.Log(dest / "window.jsonl")
        window = wait(lambda: journal.events("first_submission"), f"{arm} game submitted", seconds=40)[0]
        assert window["display"] == display, (window, lease)
        before = wait(lambda: next((sample for sample in log.events("stack")
                                    if observed_in_area(sample, window, lease)), None),
                      f"outside observer saw the {arm} window in its run area")
        check.note(dest, arm)
        check.pids["game"].add(window["pid"])
        check.pids["launcher"].add(launcher_pid)
        game_pid = window["pid"]
        record.update(lease=lease, window=window, before=before, launcher_pid=launcher_pid,
                      assertions_during=helper_assertions(lease["helper_pid"]))
        if lease.get("sleep_assertion"):
            assert record["assertions_during"], ("helper took no assertion", lease)
        if arm != "ordinary":
            # A hung game survives SIGTERM.
            os.kill(game_pid, signal.SIGTERM)
            time.sleep(1)
            assert live_pid(game_pid), f"{arm} game did not ignore SIGTERM"
        if arm == "parent-killed":
            run.kill()
            run.wait(timeout=5)
            end = time.time()
            assert live_pid(launcher_pid), "the launcher must outlive its parent"
            record["parent_killed_at"] = end
        else:
            if arm == "launcher-stopped":
                os.kill(launcher_pid, signal.SIGSTOP)
                record["launcher_stopped_at"] = time.time()
            end = lease["lease_deadline"]
        if arm == "ordinary":
            assert run.wait(timeout=60) == 0, "ordinary game's status not returned"
            end = time.time()
        else:
            # Within 30 s of the limit or the parent's death, the run is over.
            def ended():
                gone = not any(live_pid(pid) for pid in (game_pid, launcher_pid, lease["helper_pid"]))
                return gone and time.time()
            finished = wait(ended, f"{arm} game, launcher and helper gone",
                            seconds=max(1, end + BOUNDED_GRACE - time.time()))
            assert finished <= end + BOUNDED_GRACE, (arm, finished - end)
            record["ended_after_s"] = round(finished - end, 3)
            if run.poll() is None:
                run.wait(timeout=5)
            if arm != "parent-killed":
                assert run.returncode == background_launch.LEASE_ENDED_EXIT, (arm, run.returncode)
        wait(lambda: not any(live_pid(pid) for pid in (game_pid, launcher_pid, lease["helper_pid"])),
             f"{arm} processes gone", seconds=BOUNDED_GRACE)
        # The observer logs each change, so its latest sample is the current window list.
        time.sleep(0.5)
        after = log.events("stack")[-1]
        assert not any(win["pid"] == game_pid or win["group"] == launcher_pid for win in after["windows"]), after
        assert not helper_assertions(lease["helper_pid"]), lease
        rows = [json.loads(line) for line in (dest / "launcher.log").read_text().splitlines()
                if line.startswith("{")]
        release = rows[-1]
        assert release["display_id"] == display and release["result"] == "released", rows
        if arm == "ordinary":
            assert release["reason"] == "launcher", release
        else:
            expected = "run_gone" if arm == "parent-killed" else "limit"
            assert release["reason"] == expected, release
            assert f"lease ended: {expected}" in (dest / "launcher.log").read_text()
        assert release["area"] == lease["area"] and release["freed"] is True, release
        # The hold is released: the host reports the area free, a new lease is granted one at once, and
        # the shared display is the one display of ours online.
        freed = wait(lambda: area_released(lease, launcher_pid), f"{arm} area freed", seconds=BOUNDED_GRACE)
        ready, rows = check.quick(dest / "next", f"{arm}-next")
        assert not any(row.get("result") == "waiting" for row in rows), rows
        shared = [row["id"] for row in screens(observer) if row.get("shared")]
        assert len(shared) <= 1 and set(shared) <= {display}, (shared, display)
        record.update(release=release, after=after, area_freed=freed, shared_online=shared,
                      next_lease={"area": ready["area"], "display_id": ready["display_id"], "waited": False})
        return record
    finally:
        for pid in (launcher_pid, run.pid):
            if live_pid(pid):
                os.kill(pid, signal.SIGCONT)
                os.kill(pid, signal.SIGKILL)


def bounded(output, observer, program, stage):
    """WP9.2 on the shared display: four leases ended by their limit, their run's death, a stop or
    themselves. Runs on whatever display host is running and never kills, stops or waits for it."""
    check = Shared(output, observer, program, stage)
    foreign = foreign_helpers()
    assert not foreign, ("virtual-display helpers from another checkout are running", foreign)
    # A leased window presents nothing while the panel sleeps, and a sleeping panel leaves the display
    # list. Wake it once, briefly, as the shared arm does; the leases hold it awake for their lives only.
    awake_at_start = panel_awake(observer)
    if not awake_at_start:
        wake_panel(observer)
    initial = screens(observer)
    screen_sharing = any(row["name"] == background_launch.SCREEN_SHARING_DISPLAY_NAME for row in initial)
    result = {"session": "screen_sharing" if screen_sharing else "local", "initial_screens": initial,
              "panel_awake_at_start": awake_at_start, "queries": check.queries}
    log = sockets.Log(output / "workspace.jsonl")
    runs = {}
    try:
        with process([observer, "lifetime", 1], log.path):
            await_observer(log)
            for arm in ("limit", "parent-killed", "launcher-stopped", "ordinary"):
                check.query(arm)
                runs[arm] = bounded_run(arm, output / arm, observer, program, log, check)
            time.sleep(1)
    except Unhealthy as unhealthy:
        result.update(result="unhealthy_mac", reason=str(unhealthy), runs=runs)
        (output / "result.json").write_text(json.dumps(result, indent=2) + "\n")
        raise SystemExit(f"unhealthy Mac: {unhealthy}; see {output}")
    # Displays other than the shared display keep their IDs and arrangement whenever it is online.
    shared_ids = {lease["display_id"] for lease in check.leases}
    assert len(shared_ids) == 1 and len({lease["uuid"] for lease in check.leases}) == 1, check.leases
    leased = [row for row in log.events("stack") if shared_ids & set(row["online"])]
    assert leased, "no window-server sample while the shared display was online"
    def owner_displays(row):
        return {entry["id"]: entry["bounds"] for entry in row["display_bounds"] if entry["id"] not in shared_ids}
    original = owner_displays(leased[0])
    for row in leased:
        assert owner_displays(row) == original, (row, original)
    # Nothing of the check remains, and nothing it ran holds an assertion.
    ours = set().union(*(pids for kind, pids in check.pids.items() if kind != "host"))
    assert not [pid for pid in ours if live_pid(pid)], {k: [p for p in v if live_pid(p)] for k, v in check.pids.items()}
    assert not owned_assertions(ours), owned_assertions(ours)
    after = screens(observer)
    shared = [row["id"] for row in after if row.get("shared")]
    assert len(shared) <= 1 and set(shared) <= shared_ids, (shared, shared_ids)
    result.update(after_screens=after, owner_displays=original, runs=runs, leases=check.leases,
                  pids={k: sorted(v) for k, v in check.pids.items()})
    return result


def check_display_deferral(log, fault, operation):
    rows = [json.loads(line) for line in log.read_text().splitlines() if line.startswith("{")]
    row = rows[0]
    assert row["result"] == "deferred" and row["operation"] == operation and row["macOS"] and row["remedy"], row
    # The lease's helper answers a simulated fault before the display host is asked: no area, no display.
    assert len(rows) == 1 and "display_id" not in row and "area" not in row, rows
    return rows


def unavailable(output, observer, physical):
    # Check each failed launch's own display. A concurrent run can unplug its
    # display while the observer is running.
    log = sockets.Log(output / "workspace.jsonl")
    records = {}
    # Build the capture entry point's binary first: its deferral is timed, and a clean checkout's
    # first release build of the game would otherwise run inside that wait.
    import apple_presentation
    apple_presentation.mac_binary(**apple_presentation.WINDOW_BUILDS.get("extent", {}))
    with process([observer, "lifetime", physical["index"]], log.path):
        await_observer(log)
        wait(lambda: log.events("stack"), "window server sample before fault injection")
        for fault, operation in (("api", "resolve CGVirtualDisplay API"), ("mode", "applySettings")):
            dest = output / fault
            dest.mkdir()
            env = clean_env(THRUM_VIRTUAL_DISPLAY_FAULT=fault, THRUM_WINDOW_REPORT=str(dest / "window.jsonl"))
            before = time.monotonic()
            groups = []
            direct = [sys.executable, ROOT / "scripts/background_launch.py", "--record", dest / "lease.json", "--",
                      sys.executable, ROOT / "scripts/session_match.py", "windowed", "--output", dest / "match.json"]
            with process(direct, dest / "launcher.log", env=env) as run:
                groups.append(run.pid)
                assert run.wait(timeout=30) == 75
            after = time.monotonic()
            rows = check_display_deferral(dest / "launcher.log", fault, operation)
            assert sorted(path.name for path in dest.iterdir()) == ["launcher.log"]
            tools = {}
            for name, command, summary in (
                ("match", ["session_match.py", "windowed", "--target", "mac-metal"], "match.json"),
                ("capture", ["apple_presentation.py", "extent", "--target", "mac-metal", "--window-only"], "capture"),
            ):
                target = dest / summary
                command = [sys.executable, ROOT / "scripts" / command[0], *command[1:], "--output", target]
                with process(command, dest / f"{name}.log", env=env) as run:
                    groups.append(run.pid)
                    assert run.wait(timeout=30) == 75
                assert not target.exists() or (target.is_dir() and not list(target.iterdir())), target
                tools[name] = check_display_deferral(dest / f"{name}.log", fault, operation)
            assert not (dest / "window.jsonl").exists()
            # No faulted run reached the display host.
            assert not [row for row in host_events("granted", since=time.time() - 120) if row["pgid"] in groups]
            assert not any(win["group"] in groups or win["pid"] in groups
                           for sample in log.events("stack") for win in sample["windows"])
            records[fault] = {"deferral": rows[0], "cleanup": rows[1:],
                              "start": before, "end": after, "entrypoints": tools,
                              "launcher_groups": groups}
    return records


# WP10: the shared virtual display. macOS keeps a ColorSync profile and a WindowServer UUID
# mapping entry for every display identity it has seen, and an arrangement for every set of
# displays seen online together. The shared display has one identity, so none of them may grow.
SHARED_EVIDENCE = ROOT / ".orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP10/shared"
PROFILES = Path("/Library/ColorSync/Profiles/Displays")
WINDOWSERVER_DISPLAYS = Path("/Library/Preferences/com.apple.windowserver.displays.plist")
SEQUENTIAL_LEASES = 20
SUBMIT_SECONDS = 5
KILL_GRACE = 30


class Unhealthy(Exception):
    """A display-list query did not answer within the host's limit: create nothing further."""


def display_records():
    """Profile file names, UUID mapping entries (each as the set of strings it holds) and arrangements."""
    with WINDOWSERVER_DISPLAYS.open("rb") as stream:
        plist = plistlib.load(stream)
    mapping = plist.get("DisplayUUIDMappings_v3", {}).get("UUIDEntryMap", {})
    configs = plist.get("DisplayAnyUserSets", {}).get("Configs", [])

    def strings(value):
        if isinstance(value, str):
            yield value
        elif isinstance(value, (list, tuple)):
            for item in value:
                yield from strings(item)
        elif isinstance(value, dict):
            for key, item in value.items():
                yield key
                yield from strings(item)

    return {
        "profiles": sorted(path.name for path in PROFILES.iterdir()),
        "mappings": [set(strings({key: entry})) for key, entry in mapping.items()],
        "arrangements": [frozenset(row.get("UUID") for row in config.get("DisplayConfig", []) if row.get("UUID"))
                         for config in configs],
    }


def record_counts(records):
    return {"profiles": len(records["profiles"]), "uuid_mapping_entries": len(records["mappings"]),
            "arrangements": len(records["arrangements"])}


def foreign_helpers():
    """`virtual-display` processes that are not this checkout's leases or the per-user display host's."""
    listing = subprocess.run(["/bin/ps", "-axww", "-o", "pid=,command="], capture_output=True, encoding="utf-8",
                             errors="replace", check=True).stdout
    allowed = (str(ROOT / "tmp/virtual-display") + "/", str(background_launch.state_directory()) + "/")
    found = []
    for line in listing.splitlines():
        pid, _, command = line.strip().partition(" ")
        program = command.split(" ", 1)[0]
        if Path(program).name == "virtual-display" and not program.startswith(allowed):
            found.append({"pid": int(pid), "command": command})
    return found


def host_events(event=None, since=0):
    path = background_launch._host_module().paths(background_launch.state_directory())["log"]
    rows = [json.loads(line) for line in path.read_text().splitlines() if line.strip()] if path.exists() else []
    return [row for row in rows if row["time"] >= since and (event is None or row["event"] == event)]


def owned_assertions(pids):
    listing = subprocess.run(["/usr/bin/pmset", "-g", "assertions"], capture_output=True, encoding="utf-8",
                             errors="replace", check=True).stdout
    return [line.strip() for line in listing.splitlines()
            if any(line.strip().startswith(f"pid {pid}(") for pid in pids)]


class Shared:
    """WP10.2's four parts, with a display-list query before each."""

    def __init__(self, output, observer, program, stage):
        self.output, self.observer, self.program = output, observer, program
        self.binary = background_launch._compile_helper(stage)
        self.queries = []
        self.leases = []
        self.pids = {"host": set(), "helper": set(), "game": set(), "launcher": set()}

    def query(self, label):
        seconds, listed = background_launch._host_module().query_displays(self.binary)
        row = {"before": label, "seconds": round(seconds, 3), "answered": listed is not None, "time": time.time()}
        self.queries.append(row)
        print(f"display-list query before {label}: {row['seconds']} s", flush=True)
        if listed is None:
            raise Unhealthy(f"display-list query before {label} did not answer within "
                            f"{background_launch._host_module().QUERY_TIMEOUT:g} s")
        return listed

    def lease_command(self, dest, *command):
        dest.mkdir(parents=True, exist_ok=True)
        return [sys.executable, ROOT / "scripts/background_launch.py", "--record", dest / "lease.json", "--",
                *command]

    def note(self, dest, label):
        rows = [json.loads(line) for line in (dest / "launcher.log").read_text().splitlines()
                if line.startswith("{")]
        ready = next(row for row in rows if row.get("result") == "ready")
        self.pids["host"].add(ready["host_pid"])
        self.pids["helper"].add(ready["helper_pid"])
        lease = {"label": label, "display_id": ready["display_id"], "uuid": ready["uuid"], "area": ready["area"],
                 "area_rect": ready["area_rect"], "host_pid": ready["host_pid"],
                 "waited": any(row.get("result") == "waiting" for row in rows)}
        self.leases.append(lease)
        return ready, rows

    def quick(self, dest, label):
        """One lease around a command that exits at once."""
        with process(self.lease_command(dest, "/usr/bin/true"), dest / "launcher.log", env=clean_env()) as run:
            self.pids["launcher"].add(run.pid)
            rc = run.wait(timeout=120)
        assert rc == 0, (label, rc, (dest / "launcher.log").read_text()[-2000:])
        ready, rows = self.note(dest, label)
        release = rows[-1]
        assert release["result"] == "released" and release["freed"] and release["area"] == ready["area"], rows
        return ready, rows

    def part1(self):
        dest = self.output / "part1"
        ready, rows = self.quick(dest, "part1")
        return {"ready": ready, "released": rows[-1]}

    def part2(self):
        runs = []
        for index in range(SEQUENTIAL_LEASES):
            ready, rows = self.quick(self.output / "part2" / f"lease-{index + 1:02}", f"part2-{index + 1}")
            runs.append({"display_id": ready["display_id"], "uuid": ready["uuid"], "area": ready["area"],
                         "host_pid": ready["host_pid"]})
        assert len({run["display_id"] for run in runs}) == 1, runs
        assert len({run["host_pid"] for run in runs}) == 1, runs
        return {"leases": runs, "creations": creation_count()}

    def window_lease(self, dest, frames, release=None):
        env = clean_env(THRUM_WINDOW_REPORT=str(dest / "window.jsonl"), THRUM_FRAMES=str(frames))
        dest.mkdir(parents=True, exist_ok=True)
        return process(wrapper(self.program, dest, release=release), dest / "launcher.log", env=env)

    def window_seen(self, dest, log):
        """(lease receipt, first submission, sample) once the outside observer sees the window in its area."""
        if not (dest / "lease.json").exists():
            return None
        lease = json.loads((dest / "lease.json").read_text())
        window = sockets.Log(dest / "window.jsonl").events("first_submission")
        if not window:
            return None
        window = window[0]
        sample = next((row for row in log.events("stack") if observed_in_area(row, window, lease)), None)
        return sample and (lease, window, sample)

    def check_window(self, dest, log, lease, window, screen, run_pid):
        """Inside its area on the shared display whenever observed, never focused, and submitting there."""
        rows = sockets.Log(dest / "window.jsonl")
        receipts = check_game(rows, window["pid"], settled=False)
        check_in_area(receipts + rows.events("first_submission"), screen, lease)
        # A window the observer lists before AppKit has sized it (0x0) occupies no area yet.
        seen = [row for row in log.events("stack")
                if any(win["pid"] == window["pid"] and win["number"] == window["number"]
                       and win["bounds"]["Width"] and win["bounds"]["Height"] for win in row["windows"])]
        assert seen and all(observed_in_area(row, window, lease) for row in seen), dest
        assert not any(row["front"] in (window["pid"], run_pid) for row in log.events("stack")), dest
        frames = sockets.Log(dest / "game.jsonl").events("frame")
        return frames

    def part3(self, log):
        areas = len(background_launch._host_module().AREAS)
        screen = None
        count = areas + 1
        frames = 60 * (SUBMIT_SECONDS + 2)
        status = []
        with ExitStack() as stack:
            runs = []
            for index in range(count):
                dest = self.output / "part3" / f"window-{index + 1}"
                run = stack.enter_context(self.window_lease(dest, frames))
                self.pids["launcher"].add(run.pid)
                runs.append((dest, run))
            deadline = time.monotonic() + 300
            while any(run.poll() is None for _, run in runs):
                assert time.monotonic() < deadline, "part 3 leases did not finish"
                if (row := background_launch.host_status()) is not None:
                    status.append({"time": time.time(), "areas": row["areas"], "waiting": row["waiting"]})
                    if screen is None and any(area["state"] == "held" for area in row["areas"]):
                        screen = next((entry for entry in screens(self.observer) if entry.get("shared")), None)
                time.sleep(.1)
            for dest, run in runs:
                assert run.returncode == 0, (dest.name, run.returncode, (dest / "launcher.log").read_text()[-2000:])
        held = [sum(area["state"] != "free" for area in row["areas"]) for row in status]
        assert held and max(held) <= areas, held
        assert screen is not None, "the shared display was never listed while leases held it"
        results = []
        for dest, run in runs:
            ready, rows = self.note(dest, f"part3-{dest.name}")
            lease = json.loads((dest / "lease.json").read_text())
            window = sockets.Log(dest / "window.jsonl").events("first_submission")[0]
            self.pids["game"].add(window["pid"])
            submitted = self.check_window(dest, log, lease, window, screen, run.pid)
            span = (submitted[-1]["wall_us"] - submitted[0]["wall_us"]) / 1e6 if submitted else 0
            assert span >= SUBMIT_SECONDS, (dest.name, span, len(submitted))
            results.append({"lease": dest.name, "area": lease["area"], "display_id": lease["display_id"],
                            "pgid": run.pid, "waited": any(row.get("result") == "waiting" for row in rows),
                            "frames": len(submitted), "submitting_s": round(span, 2)})
        assert sum(result["waited"] for result in results) >= 1, results
        # Leases held together hold different areas: the host's grants and frees, by run.
        pgids = {result["pgid"] for result in results}
        spans = {}
        for row in host_events(since=status[0]["time"] - 60 if status else 0):
            if row.get("pgid") in pgids and row["event"] in ("granted", "freed"):
                spans.setdefault(row["pgid"], {})[row["event"]] = (row["time"], row["area"])
        for a in pgids:
            for b in pgids - {a}:
                (start_a, area_a), (end_a, _) = spans[a]["granted"], spans[a]["freed"]
                (start_b, area_b), (end_b, _) = spans[b]["granted"], spans[b]["freed"]
                if start_a < end_b and start_b < end_a:
                    assert area_a != area_b, (a, b, spans)
        check_no_activation(log, list(self.pids["game"]))
        return {"areas": areas, "leases": results, "most_held_at_once": max(held), "host_samples": len(status),
                "shared_screen": screen}

    def kill_run(self, label, log, bystander, how):
        dest = self.output / "part4" / label
        with self.window_lease(dest, 100000) as run:
            self.pids["launcher"].add(run.pid)
            lease, window, _ = wait(lambda: self.window_seen(dest, log), f"{label} window in its area", seconds=120)
            self.note(dest, f"part4-{label}")
            self.pids["game"].add(window["pid"])
            killed = time.time()
            killed_mono = time.monotonic()
            os.kill(run.pid if how == "launcher" else lease["helper_pid"], signal.SIGKILL)
            gone = wait(lambda: not any(live_pid(pid) for pid in (window["pid"], lease["helper_pid"], run.pid)) and
                        not any(win["pid"] == window["pid"] or win["group"] == run.pid
                                for win in (log.events("stack") or [{"windows": []}])[-1]["windows"]),
                        f"{label} processes and windows gone", seconds=KILL_GRACE)
            freed = wait(lambda: area_released(lease, run.pid), f"{label} area freed", seconds=KILL_GRACE)
            within = round(time.monotonic() - killed_mono, 2)
            assert within <= KILL_GRACE, within
        after = self.output / "part4" / f"{label}-next"
        ready, rows = self.quick(after, f"part4-{label}-next")
        assert not any(row.get("result") == "waiting" for row in rows), rows
        # The bystander stayed in its area and kept submitting.
        b_lease, b_window, b_dest, b_run = bystander
        assert b_run.poll() is None, "the bystander's run ended"
        latest = wait(lambda: next((row for row in reversed(log.events("stack"))
                                    if row["time"] > killed_mono and observed_in_area(row, b_window, b_lease)), None),
                      "bystander still in its area after the kill")
        frames = wait(lambda: [row for row in sockets.Log(b_dest / "game.jsonl").events("frame")
                               if row["wall_us"] / 1e6 > killed + 1], "bystander still submitting")
        return {"lease": lease, "killed": how, "gone_within_s": within, "area_freed": freed,
                "next_lease_area": ready["area"], "next_waited": False, "bystander_frames_after": len(frames),
                "bystander_sample": latest["time"], "process_check": bool(gone)}

    def part4(self, log):
        dest = self.output / "part4" / "bystander"
        release = dest / "release"
        dest.mkdir(parents=True)
        result = {}
        with self.window_lease(dest, 100000, release=release) as run:
            self.pids["launcher"].add(run.pid)
            lease, window, _ = wait(lambda: self.window_seen(dest, log), "bystander window in its area", seconds=120)
            self.note(dest, "part4-bystander")
            self.pids["game"].add(window["pid"])
            bystander = (lease, window, dest, run)
            result["launcher_kill"] = self.kill_run("launcher-kill", log, bystander, "launcher")
            result["helper_kill"] = self.kill_run("helper-kill", log, bystander, "helper")
            # The host is never killed or stopped here: what happens when it dies is proved with its
            # allocation faked (scripts/test_background_launch.py SharedDisplayTests.test_07).
            release.touch()
            code = run.wait(timeout=KILL_GRACE)
            assert code == 0, (code, (dest / "launcher.log").read_text()[-2000:])
        return result


def shared(output, observer, program, stage):
    initial = screens(observer)
    screen_sharing = any(row["name"] == background_launch.SCREEN_SHARING_DISPLAY_NAME for row in initial)
    check = Shared(output, observer, program, stage)
    result = {"session": "screen_sharing" if screen_sharing else "local", "initial_screens": initial,
              "queries": check.queries}
    foreign = foreign_helpers()
    assert not foreign, ("virtual-display helpers from another checkout are running", foreign)
    # A leased window presents nothing while the panel sleeps (WP9), and a sleeping panel leaves the
    # display list. Wake it once, briefly, so the check starts from the owner's real displays; the
    # leases then hold it awake for their lives only.
    result["panel_awake_at_start"] = json.loads(subprocess.check_output([observer, "console"], text=True))["awake"]
    if not result["panel_awake_at_start"]:
        wake_panel(observer)
        initial = screens(observer)
        result["initial_screens"] = initial
    before = display_records()
    result["counts_before"] = record_counts(before)
    log = sockets.Log(output / "workspace.jsonl")
    try:
        with process([observer, "lifetime", 1], log.path):
            await_observer(log)
            check.query("part 1")
            result["part1"] = check.part1()
            check.query("part 2")
            result["part2"] = check.part2()
            check.query("part 3")
            result["part3"] = check.part3(log)
            check.query("part 4")
            result["part4"] = check.part4(log)
            # The owner's displays, as they stand whenever the shared display is online. A lease holds
            # the panel awake; between leases a sleeping panel can leave the list, and macOS may list a
            # placeholder with a new ID each time it sleeps, which is not one of the owner's displays.
            shared_ids = {lease["display_id"] for lease in check.leases}
            leased = [row for row in log.events("stack") if shared_ids & set(row["online"])]
            assert leased, "no window-server sample while the shared display was online"
            def owner_displays(row):
                return {entry["id"]: entry["bounds"] for entry in row["display_bounds"] if entry["id"] not in shared_ids}
            original = owner_displays(leased[0])
            for row in leased:
                assert owner_displays(row) == original and row["main"] == leased[0]["main"], (row, original)
            result["between_lease_display_sets"] = sorted({tuple(sorted(row["online"])) for row in log.events("stack")
                                                           if not shared_ids & set(row["online"])})
            time.sleep(2)
    except Unhealthy as unhealthy:
        result.update(result="unhealthy_mac", reason=str(unhealthy))
        (output / "result.json").write_text(json.dumps(result, indent=2) + "\n")
        raise SystemExit(f"unhealthy Mac: {unhealthy}; see {output}")
    # Nothing of the check remains but the host, which keeps the display and holds no assertion.
    ours = set().union(*(pids for kind, pids in check.pids.items() if kind != "host"))
    assert not [pid for pid in ours if live_pid(pid)], {k: [p for p in v if live_pid(p)] for k, v in check.pids.items()}
    assert not owned_assertions(ours | check.pids["host"]), owned_assertions(ours | check.pids["host"])
    status = background_launch.host_status()
    assert status is not None and status["host_pid"] in check.pids["host"], status
    after = screens(observer)
    shared_after = [row for row in after if row.get("shared")]
    assert [row["id"] for row in shared_after] == [status["display_id"]], (shared_after, status)
    # Once the last lease ends the panel may sleep again, and while it sleeps macOS can list a
    # placeholder in its place that a short wake does not restore; an owner display that is listed must
    # keep its bounds, and one that is not is recorded.
    result["owner_displays_not_listed_after"] = sorted(set(original) - {row["id"] for row in after})
    # AppKit frames are y-up from the main display's bottom; window-server bounds are y-down from its top.
    main_height = next(row["frame"][3] for row in after if row["main"])
    after_bounds = {row["id"]: [row["frame"][0], main_height - row["frame"][1] - row["frame"][3],
                                row["frame"][2], row["frame"][3]] for row in after if row["id"] in original}
    assert all(original[display] == bounds for display, bounds in after_bounds.items()), (after_bounds, original)
    assert not [row for row in after if row["builtin"] and row["id"] not in original], (after, original)
    # One display UUID for every lease, the recorded one, with one profile and one mapping entry.
    uuids = {lease["uuid"] for lease in check.leases}
    displays = {lease["display_id"] for lease in check.leases}
    record = background_launch._host_module().paths(background_launch.state_directory())["uuid"].read_text().strip()
    assert uuids == {record}, (uuids, record)
    records = display_records()
    profiles = [name for name in records["profiles"] if record in name]
    mappings = [entry for entry in records["mappings"] if record in entry]
    ours_arrangements = [arrangement for arrangement in records["arrangements"] if record in arrangement]
    assert len(profiles) == 1, profiles
    assert len(mappings) == 1, len(mappings)
    assert len(set(ours_arrangements)) == len(ours_arrangements), [sorted(a) for a in ours_arrangements]
    counts_after = record_counts(records)
    assert counts_after["profiles"] == result["counts_before"]["profiles"], (result["counts_before"], counts_after)
    assert counts_after["uuid_mapping_entries"] == result["counts_before"]["uuid_mapping_entries"], counts_after
    result.update(counts_after=counts_after, uuid=record, display_ids=sorted(displays), profiles=profiles,
                  arrangements_with_uuid=[sorted(a) for a in ours_arrangements], leases=check.leases,
                  areas=len(background_launch._host_module().AREAS), after_screens=after,
                  persistent_bounds=original, pids={k: sorted(v) for k, v in check.pids.items()})
    return result


# WP11: the shared display is kept for the boot, and every creation is counted against a budget. No
# arm kills the display host, stops it or waits for it to exit; each runs on whatever host is running and
# fails when the boot's creation count rose while it ran by more than it may.
KEPT_EVIDENCE = ROOT / ".orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP11/kept"
KEPT_IDLE = 90
KEPT_SEQUENTIAL = 12
SLEEP_SAMPLES = 10
SLEEP_ATTEMPTS = 3
INPUT_IDLE = 60
INPUT_IDLE_WAIT = 15 * 60  # within the gpu lock's 30 minutes


def input_idle_seconds():
    """Seconds since the last keyboard, trackpad or mouse input (IOHIDSystem's HIDIdleTime)."""
    text = subprocess.run(["/usr/sbin/ioreg", "-c", "IOHIDSystem", "-d", "4"], capture_output=True, encoding="utf-8",
                          errors="replace", timeout=30).stdout
    match = re.search(r'"HIDIdleTime" = (\d+)', text)
    return int(match.group(1)) / 1e9 if match else 0.0
# What the power log names as a wake from outside the check: input on the Mac's own keyboard or
# trackpad (or another device), or a user-activity assertion such as another check's caffeinate -u.
OUTSIDE_WAKE = re.compile(r"(TurnedOn|Created) UserIsActive|Display is turned on")


def outside_wakes(since):
    """Power-log lines since ``since`` that turned the display on or declared user activity."""
    lines = []
    for line in subprocess.run(["/usr/bin/pmset", "-g", "log"], capture_output=True, encoding="utf-8",
                               errors="replace", timeout=60).stdout.splitlines():
        try:
            stamp = datetime.datetime.strptime(line[:25], "%Y-%m-%d %H:%M:%S %z")
        except ValueError:
            continue
        if stamp >= since and OUTSIDE_WAKE.search(line) and "Thrum shared display lease" not in line:
            lines.append(" ".join(line.split()))
    # A wake the log shows only as the display turning on has no outside cause.
    return lines if any("UserIsActive" in line for line in lines) else []


def creation_count():
    """The current boot's display creations, from the host's per-user record."""
    host = background_launch._host_module()
    status = host.record_status(background_launch.state_directory())
    assert status["creations"] is not None, ("the display creation record cannot be read", status)
    return status["creations"]


class Refused(Exception):
    """The budget or the load gate would refuse a creation: create nothing."""


def admission(binary):
    """What a lease would meet now, read without creating anything: the running host, or the creation
    budget and the ColorSync reading a new host would check. Raises Refused or Unhealthy."""
    host = background_launch._host_module()
    seconds, listed = host.query_displays(binary)
    gate = host.record_status(background_launch.state_directory())
    row = {"boot": host.boot_id(), "boot_time": host.boot_time(), "creations": creation_count(), "budget": gate["budget"],
           "threshold": gate["threshold"], "held_refusal": gate.get("held_refusal"), "query_s": round(seconds, 3),
           "query_time": time.time()}
    if listed is None:
        raise Unhealthy(json.dumps({**row, "reason": "a display-list query did not answer within "
                                    f"{host.QUERY_TIMEOUT:g} s"}))
    status = background_launch.host_status()
    row["host_running"] = status is not None
    row["host"] = status and {key: status.get(key) for key in ("host_pid", "display_id", "uuid", "checkout", "commit",
                                                              "protocol")}
    try:
        row["reading"] = host.colorsync_reading()
    except host.ReadingUnavailable as unavailable:
        row["reading"] = {"value": None, "unavailable": str(unavailable)}
    if status is None:
        if row["held_refusal"]:
            raise Refused(json.dumps({**row, "reason": "a refusal is held for this boot",
                                      "remedy": row["held_refusal"].get("remedy")}))
        if row["creations"] >= row["budget"]:
            raise Refused(json.dumps({**row, "reason": "display creation budget spent", "remedy": host.REMEDY_RESTART}))
        if row["reading"]["value"] is None or row["reading"]["value"] >= row["threshold"]:
            raise Refused(json.dumps({**row, "reason": "the ColorSync load gate would refuse a creation",
                                      "remedy": host.REMEDY_RESTART}))
    return row


@contextmanager
def creations_bounded(arm, binary, output):
    """The arm may raise the boot's creation count by one, and not at all when a host was running."""
    try:
        before = admission(binary)
    except (Refused, Unhealthy) as refused:
        (output / "refused.json").write_text(str(refused) + "\n")
        raise SystemExit(f"{arm}: created nothing; {refused}")
    (output / "admission.json").write_text(json.dumps(before, indent=2) + "\n")
    yield before
    after = creation_count()
    allowed = 0 if before["host_running"] else 1
    assert after - before["creations"] <= allowed, (arm, "the boot's display creation count rose by",
                                                    after - before["creations"], "allowed", allowed)


def host_children(host_pid):
    listing = subprocess.run(["/bin/ps", "-axo", "pid=,ppid="], capture_output=True, encoding="utf-8",
                             errors="replace", check=True).stdout
    return {int(pid) for pid, ppid in (line.split() for line in listing.splitlines()) if int(ppid) == host_pid}


class Kept(Shared):
    """WP11.2: one boot's display, kept with no lease held, through many leases and a sleeping panel."""

    def window_run(self, dest, label, log, screen):
        frames = 60 * (SUBMIT_SECONDS + 2)
        with self.window_lease(dest, frames) as run:
            self.pids["launcher"].add(run.pid)
            rc = run.wait(timeout=300)
        assert rc == 0, (label, rc, (dest / "launcher.log").read_text()[-2000:])
        ready, _ = self.note(dest, label)
        lease = json.loads((dest / "lease.json").read_text())
        window = sockets.Log(dest / "window.jsonl").events("first_submission")[0]
        self.pids["game"].add(window["pid"])
        submitted = self.check_window(dest, log, lease, window, screen, run.pid)
        span = (submitted[-1]["wall_us"] - submitted[0]["wall_us"]) / 1e6 if submitted else 0
        assert span >= SUBMIT_SECONDS, (label, span, len(submitted))
        return {"label": label, "host_pid": ready["host_pid"], "display_id": ready["display_id"],
                "uuid": ready["uuid"], "area": ready["area"], "frames": len(submitted), "submitting_s": round(span, 2)}


def kept(output, observer, program, stage):
    check = Kept(output, observer, program, stage)
    # A leased window presents nothing while the panel sleeps (WP9), and this check runs unattended.
    # The lead allowed one short wake at the start, only when the panel is asleep (a deviation from
    # WP11.2's "never wakes the display"): no hold and no other wake during the check.
    awake_at_start = panel_awake(observer)
    woke = None
    if not awake_at_start:
        subprocess.run(["/usr/bin/caffeinate", "-u", "-t", "3"], check=True)
        woke = {"time": time.time(), "command": "caffeinate -u -t 3"}
        try:
            wait(lambda: panel_awake(observer), "the panel's wake", seconds=10)
        except RuntimeError:
            raise SystemExit("kept: created nothing; the panel did not wake from one caffeinate -u -t 3")
    initial = screens(observer)
    screen_sharing = any(row["name"] == background_launch.SCREEN_SHARING_DISPLAY_NAME for row in initial)
    foreign = foreign_helpers()
    result = {"session": "screen_sharing" if screen_sharing else "local", "initial_screens": initial,
              "foreign_helpers": foreign, "queries": check.queries, "panel_awake_at_start": awake_at_start,
              "start_wake": woke}
    assert not foreign, ("virtual-display helpers from another checkout are running", foreign)
    try:
        before = admission(check.binary)
    except (Refused, Unhealthy) as refused:
        result.update(result="refused", reason=str(refused))
        (output / "result.json").write_text(json.dumps(result, indent=2) + "\n")
        raise SystemExit(f"kept: created nothing; {refused}")
    result["before"] = before
    check.queries.append({"before": "admission", "seconds": before["query_s"], "answered": True,
                          "time": before["query_time"]})
    records_before = record_counts(display_records())
    result["counts_before"] = records_before
    log = sockets.Log(output / "workspace.jsonl")
    try:
        with process([observer, "lifetime", 1], log.path):
            await_observer(log)
            # Part 1: one lease around a command that exits at once.
            check.query("part 1")
            ready, rows = check.quick(output / "part1", "part1")
            first = {key: ready[key] for key in ("host_pid", "display_id", "uuid", "area", "creations", "budget")}
            result["part1"] = {**first, "released": rows[-1]}
            host_pid, display_id = ready["host_pid"], ready["display_id"]
            # Part 2: no lease held for at least KEPT_IDLE seconds.
            idle_from = time.monotonic()
            while time.monotonic() - idle_from < KEPT_IDLE:
                time.sleep(5)
            check.query("part 2 check")
            status = background_launch.host_status()
            listed = [row for row in screens(observer) if row.get("shared")]
            children = host_children(host_pid)
            held = owned_assertions({host_pid, *children, *check.pids["helper"]})
            assert live_pid(host_pid) and status and status["host_pid"] == host_pid, status
            assert [row["id"] for row in listed] == [display_id], listed
            assert status["display_id"] == display_id and not any(a["state"] != "free" for a in status["areas"])
            assert not held, held
            result["part2"] = {"idle_s": round(time.monotonic() - idle_from, 1), "host_pid": host_pid,
                               "display_id": display_id, "host_children": sorted(children), "assertions": held}
            # Part 3: leases one after another, then one more than the run areas together.
            check.query("part 3")
            screen = listed and next(row for row in screens(observer) if row.get("shared"))
            sequential = []
            for index in range(KEPT_SEQUENTIAL):
                dest = output / "part3" / f"sequential-{index + 1:02}"
                sequential.append(check.window_run(dest, f"part3-sequential-{index + 1}", log, screen))
                if index % 4 == 3:
                    check.query(f"part 3 after {index + 1} leases")
            together = Shared.part3(check, log)
            for run in sequential:
                assert (run["host_pid"], run["display_id"], run["uuid"]) == \
                    (host_pid, display_id, first["uuid"]), (run, first)
            for lease in check.leases:
                assert (lease["host_pid"], lease["display_id"], lease["uuid"]) == \
                    (host_pid, display_id, first["uuid"]), (lease, first)
            check_no_activation(log, list(check.pids["game"]))
            result["part3"] = {"sequential": sequential, "together": together}
            # Part 4: the built-in panel sleeps with no lease held, and the display is kept.
            check.query("part 4")
            panel = [row for row in screens(observer) if row["builtin"]]
            if panel:
                # The check never wakes the panel here. Someone at the Mac, or another check's short wake,
                # can: an attempt woken from outside, as the power log names it, is recorded and repeated.
                attempts = []
                for _ in range(SLEEP_ATTEMPTS):
                    # Never sleep the panel under someone using the Mac: start once its input is idle.
                    idle_wait = time.monotonic()
                    while input_idle_seconds() < INPUT_IDLE:
                        assert time.monotonic() - idle_wait < INPUT_IDLE_WAIT, \
                            ("someone is using the Mac: no idle input for part 4", attempts)
                        time.sleep(5)
                    since = datetime.datetime.now().astimezone().replace(microsecond=0)
                    subprocess.run(["/usr/bin/pmset", "displaysleepnow"], check=True)
                    time.sleep(2)
                    samples = []
                    for _ in range(SLEEP_SAMPLES + 1):
                        samples.append({"time": time.time(), "awake": panel_awake(observer)})
                        time.sleep(1)
                    attempt = {"waited_for_idle_s": round(time.monotonic() - idle_wait, 1), "samples": samples}
                    attempts.append(attempt)
                    if not any(sample["awake"] for sample in samples):
                        break
                    attempt["outside_wakes"] = outside_wakes(since)
                    assert attempt["outside_wakes"], ("the panel woke with no outside cause", attempts)
                    time.sleep(2)
                assert not any(sample["awake"] for sample in samples), attempts
                status = background_launch.host_status()
                assert status and status["host_pid"] == host_pid and status["display_id"] == display_id, status
                assert display_id in background_launch.online_displays()
                result["part4"] = {"applicable": True, "samples": samples, "attempts": attempts, "host_pid": host_pid,
                                   "display_id": display_id}
            else:
                assert screen_sharing, "no built-in panel online outside Screen Sharing"
                result["part4"] = {"applicable": False, "reason": "Screen Sharing connected; no built-in panel online"}
    except Unhealthy as unhealthy:
        result.update(result="unhealthy_mac", reason=str(unhealthy))
        (output / "result.json").write_text(json.dumps(result, indent=2) + "\n")
        raise SystemExit(f"unhealthy Mac: {unhealthy}; see {output}")
    # After part 4.
    after_count = creation_count()
    allowed = 0 if before["host_running"] else 1
    assert after_count - before["creations"] <= allowed, (before["creations"], after_count, allowed)
    status = background_launch.host_status()
    assert status and status["host_pid"] == host_pid and status["display_id"] == display_id, status
    ours = set().union(*(pids for kind, pids in check.pids.items() if kind != "host"))
    assert not [pid for pid in ours if live_pid(pid)], {k: [p for p in v if live_pid(p)] for k, v in check.pids.items()}
    # Displays other than the shared display keep their IDs and arrangement, read from the window server
    # (the panel may be asleep, so the AppKit list is not asked to show it).
    def others(row):
        return {entry["id"]: entry["bounds"] for entry in row["display_bounds"] if entry["id"] != display_id}
    stacks = log.events("stack")
    awake_rows = [row for row in stacks if display_id in row["online"]]
    assert awake_rows, "no window-server sample with the shared display online"
    owner = others(awake_rows[0])
    for row in awake_rows:
        assert all(row_bounds == owner[key] for key, row_bounds in others(row).items() if key in owner), (row, owner)
        assert set(others(row)) <= set(owner) | set(row["online"]), (row, owner)
    records_after = record_counts(display_records())
    assert records_after["profiles"] == records_before["profiles"], (records_before, records_after)
    assert records_after["uuid_mapping_entries"] == records_before["uuid_mapping_entries"], (records_before, records_after)
    host = background_launch._host_module()
    end_reading = host.colorsync_reading()
    assert end_reading["value"] < host.READING_THRESHOLD, end_reading
    result.update(after={"creations": after_count, "host": {key: status.get(key) for key in
                                                            ("host_pid", "display_id", "uuid", "checkout", "commit")},
                         "reading": end_reading, "counts": records_after},
                  leases=check.leases, owner_displays=owner, pids={k: sorted(v) for k, v in check.pids.items()})
    return result


def panel_awake(observer):
    return json.loads(subprocess.check_output([observer, "console"], text=True))["awake"]


def wake_panel(observer):
    """A short wake, no hold (docs/CAPTURE.md): caffeinate -u, then cycle the display if that is not enough."""
    awake = lambda: json.loads(subprocess.check_output([observer, "console"], text=True))["awake"]
    subprocess.run(["/usr/bin/caffeinate", "-u", "-t", "3"], check=True)
    if not awake():
        subprocess.run(["/usr/bin/pmset", "displaysleepnow"], check=True)
        time.sleep(3)
        subprocess.run(["/usr/bin/caffeinate", "-u", "-t", "3"], check=True)
    wait(awake, "the panel's wake", seconds=10)


@contextmanager
def awake(observer, output):
    def is_awake():
        state = json.loads(subprocess.check_output([observer, "console"], text=True))
        return state["awake"]
    subprocess.run(["/usr/bin/caffeinate", "-u", "-t", "3"], check=True)
    try:
        wait(is_awake, "display wake", seconds=3)
    except RuntimeError:
        subprocess.run(["/usr/bin/pmset", "displaysleepnow"], check=True)
        time.sleep(3)
        subprocess.run(["/usr/bin/caffeinate", "-u", "-t", "3"], check=True)
        wait(is_awake, "display wake after cycle", seconds=5)
    with process(["/usr/bin/caffeinate", "-d", "-i"], output / "display-wake.log"):
        yield


COVERED_EVIDENCE = ROOT / ".orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP18"
COVERED_SETTLE_S = 3.0
COVERED_INTERVAL_S = 22.0
# The two arm's games overlap: each is 320 points wide at 2x, 168 points apart.
COVERED_X = (32, 200)
# Window-server points from the main display's top-left: wider and taller than both games' windows.
COVER_RECT = "0,0,760,460"


def coverage(sample, number):
    """Share of the window `number` that windows above it in this window-server sample cover, on a 2-point grid."""
    windows = sample["windows"]
    index = next((i for i, row in enumerate(windows) if row.get("number") == number), None)
    if index is None:
        return None
    target = windows[index]["bounds"]
    above = [row["bounds"] for row in windows[:index] if row.get("alpha", 1) > 0]
    step = 2.0
    total = covered = 0
    y = target["Y"] + step / 2
    while y < target["Y"] + target["Height"]:
        x = target["X"] + step / 2
        while x < target["X"] + target["Width"]:
            total += 1
            if any(b["X"] <= x < b["X"] + b["Width"] and b["Y"] <= y < b["Y"] + b["Height"] for b in above):
                covered += 1
            x += step
        y += step
    return round(covered / total, 4) if total else None


def at(rows, t, key="unix"):
    """The latest row at or before t."""
    found = None
    for row in rows:
        if row[key] <= t:
            found = row
        else:
            break
    return found


def covered_game(dest, label, x, env, *, leased):
    """Start one game; a leased one goes through background_launch.py as every leased run does."""
    dest.mkdir(parents=True)
    (dest / "control").write_text("run\n")
    game = [dest.parents[2] / "match-proof", "window-host", dest / "game.jsonl", dest / "control", 1000000, x]
    env = dict(env, THRUM_WINDOW_REPORT=str(dest / "window.jsonl"), THRUM_PROFILE_OUTPUT=str(dest / "profile"),
               THRUM_REPORT="1")
    if leased:
        command = [sys.executable, ROOT / "scripts/background_launch.py", "--record", dest / "lease.json",
                   "--limit", "300", "--", *game]
    else:
        command = [*game]
        env = dict(env, THRUM_BACKGROUND="1")
    run = subprocess.Popen([str(arg) for arg in command], cwd=ROOT, env=env, stdout=(dest / "game.log").open("w"),
                           stderr=subprocess.STDOUT, start_new_session=True)
    return {"label": label, "dest": dest, "run": run, "journal": sockets.Log(dest / "window.jsonl"), "leased": leased}


def stop_game(game):
    pid = game.get("pid")
    if pid and live_pid(pid):
        os.kill(pid, signal.SIGTERM)
    try:
        game["run"].wait(timeout=30)
    except subprocess.TimeoutExpired:
        os.killpg(game["run"].pid, signal.SIGKILL)
        game["run"].wait(timeout=5)


def profile_rows(dest):
    path = dest / "profile/samples.jsonl"
    if not path.exists():
        return []
    # The game may be writing its last line; only whole lines are records.
    text = path.read_text()
    return [json.loads(line) for line in text[:text.rfind("\n") + 1].splitlines() if line]


def capture(observer, number, path):
    started = time.time()
    exit_code = subprocess.run(["/usr/sbin/screencapture", "-x", "-o", "-l", str(number), path]).returncode
    image = json.loads(subprocess.check_output([observer, "image", path], text=True)) if path.exists() \
        else {"produced": False}
    image.pop("event", None)
    return {**image, "t": round(started, 3), "exit": exit_code, "file": path.name}


def game_figures(game, screen, samples, t0, t1, offset, captures):
    """The figures of one game over [t0, t1] (unix seconds), from its window journal, profile sink and the observer."""
    window = game["window"]
    number = window["number"]
    rows = profile_rows(game["dest"])
    base = next((row for row in rows if row["unix"] >= t0), rows[-1] if rows else None)
    end = at(rows, t1) or base
    span = (t1 - base["unix"]) if end["unix"] < t1 - 1.0 else (end["unix"] - base["unix"])
    delta = lambda key: end[key] - base[key]
    elapsed_offset = base["unix"] - base["elapsed"]
    presents = [t + elapsed_offset for row in rows for t in row["presents"]]
    presents = [t for t in presents if t0 <= t <= t1]
    refresh = screen["refresh_hz"]
    intervals, share = covered_window.present_figures(presents, refresh)
    journal = [dict(row, unix=row["time"] + offset) for row in game["journal"].read()
               if row["event"] in ("game", "settled", "occlusion", "first_submission")]
    frames = {frame["submission"]: frame for row in rows if t0 <= row["unix"] <= t1 + 0.5 for frame in row["frames"]}
    gpu = [sum(ms for _, ms in frame["gpu"]) for frame in frames.values() if frame.get("gpu")]
    cpu = [frame["tick_us"] + frame["extract_us"] + frame["upload_us"] + frame["encode_us"] + frame["render_us"]
           for frame in frames.values()]
    occlusion, covers = [], []
    t = t0
    while t <= t1:
        state = at(journal, t)
        sample = at(samples, t)
        occlusion.append({"t": round(t - t0, 2), "visible": state["visible"] if state else None})
        covers.append({"t": round(t - t0, 2), "covered": coverage(sample, number) if sample else None})
        t += 0.5
    scale = screen["scale"]
    asked_pixels = [640, 360]
    return {
        "label": game["label"], "pid": window["pid"], "window_number": number,
        "display": {"id": screen["id"], "name": screen["name"], "builtin": screen["builtin"], "main": screen["main"]},
        "refresh_hz": refresh, "mode_refresh_hz": screen["mode_refresh_hz"],
        "occlusion_samples": occlusion, "coverage_samples": covers,
        "occluded_throughout": all(row["visible"] is False for row in occlusion),
        "wholly_covered_throughout": all(row["covered"] == 1.0 for row in covers),
        "min_coverage": min((row["covered"] for row in covers if row["covered"] is not None), default=None),
        "display_link_callbacks": delta("display_link_callbacks"), "drawable_acquisitions": delta("drawable_acquisitions"),
        "acquisitions_occluded": delta("acquisitions_occluded"), "acquisitions_timed_out": delta("acquisitions_timed_out"),
        "presented_frames": delta("present_calls"), "interval_s": round(span, 3),
        "callbacks_per_s": round(delta("display_link_callbacks") / span, 2),
        "presented_per_s": round(delta("present_calls") / span, 2),
        "present_interval_ms": intervals, "one_period_share": share,
        "surface": {"point_extent": end["points"], "pixel_extent": end["surface_extent"], "scale": end["scale"],
                    "asked_point_extent": [asked_pixels[0] / scale, asked_pixels[1] / scale],
                    "asked_pixel_extent": asked_pixels, "asked_scale": scale,
                    "window_frame_points": window["frame"][2:],
                    "window_pixel_size": [round(window["frame"][2] * scale), round(window["frame"][3] * scale)]},
        "captures": captures,
        "frame_cost": {"frames": len(frames),
                       "gpu_ms_median": round(statistics.median(gpu), 4) if gpu else None,
                       "cpu_us_median": round(statistics.median(cpu), 2) if cpu else None,
                       "gpu_ms_p95": covered_window.percentile(gpu, 0.95),
                       "cpu_us_p95": covered_window.percentile(cpu, 0.95)},
    }


def front(observer):
    row = json.loads(subprocess.check_output([observer, "front"], text=True))
    row.pop("event", None)
    return row


def covered_arm(name, dest, observer, ready_offset, log, built_in, shared_screens):
    """One arm: start its games (and cover), let them settle, measure an interval, capture twice, stop."""
    dest.mkdir(parents=True)
    before = front(observer)
    env = clean_env()
    cover = None
    games = []
    try:
        if name in ("covered", "two"):
            cover = subprocess.Popen([str(observer), "cover-rect", "1", COVER_RECT], stdout=(dest / "cover.jsonl").open("w"),
                                     stderr=subprocess.STDOUT, start_new_session=True)
            cover_log = sockets.Log(dest / "cover.jsonl")
            wait(lambda: cover_log.events("ready"), "the cover window")
        xs = COVERED_X if name == "two" else COVERED_X[:1]
        for index, x in enumerate(xs):
            game = covered_game(dest / f"game{index}", f"{name}-{index}", x, env, leased=name == "control")
            games.append(game)
            event = "first_submission" if name == "control" else "settled"
            row = wait(lambda: game["journal"].events(event), f"{name} game {index} {event}", seconds=120)[0]
            game["window"] = game["journal"].events("game")[0]
            game["pid"] = row["pid"]
        time.sleep(COVERED_SETTLE_S)
        screens_now = {row["id"]: row for row in screens(observer)}
        t0 = time.time()
        panel, load = [], []
        captures = {game["label"]: [] for game in games}
        shots = (t0 + 8.0, t0 + 10.0)
        while (now := time.time()) < t0 + COVERED_INTERVAL_S:
            load.append({"t": round(now - t0, 2), "load": [round(v, 2) for v in os.getloadavg()]})
            sample = at(log.events("stack"), now)
            panel.append({"t": round(now - t0, 2), "builtin_asleep": sample["builtin_asleep"] if sample else None})
            for shot, when in enumerate(shots):
                for game in games:
                    if now >= when and len(captures[game["label"]]) == shot:
                        captures[game["label"]].append(capture(observer, game["window"]["number"],
                                                               game["dest"] / f"capture-{shot + 1}.png"))
            time.sleep(0.25)
        t1 = time.time()
        time.sleep(0.6)  # let each sink write the interval's last record
        samples = log.events("stack")
        figures = [game_figures(game, screens_now[game["window"]["display"]], samples, t0, t1, ready_offset,
                                captures[game["label"]]) for game in games]
    finally:
        for game in games:
            stop_game(game)
        if cover and cover.poll() is None:
            cover.terminate()
            cover.wait(timeout=10)
    after = front(observer)
    activations = [row for row in log.events("activation")
                   if row["pid"] in {game.get("pid") for game in games} | ({cover.pid} if cover else set())]
    record = {"arm": name, "games": figures, "interval": [round(t0, 3), round(t1, 3)], "interval_s": round(t1 - t0, 3),
              "panel_samples": panel, "load_samples": load, "before": before, "after": after,
              "activations_of_measurement": activations,
              "lease": json.loads((dest / "game0/lease.json").read_text()) if name == "control" else None}
    (dest / "arm.json").write_text(json.dumps(record, indent=2) + "\n")
    return record


def covered(output, observer, program, stage):
    """WP18: one measurement of a game window behind the owner's windows against a leased one, up to three sets."""
    initial = screens(observer)
    if any(row["name"] == background_launch.SCREEN_SHARING_DISPLAY_NAME for row in initial):
        print("Screen Sharing is connected: there is no built-in screen to measure", file=sys.stderr)
        raise SystemExit(75)
    built_in = next(row for row in initial if row["builtin"])
    assert built_in["main"], ("the built-in screen must be the main screen", initial)
    shutil.copy2(program, output / "match-proof")
    woke = False
    if not panel_awake(observer):
        wake_panel(observer)
        woke = True
    log = sockets.Log(output / "workspace.jsonl")
    sets = []
    hold_s = int(len(covered_window.ARMS) * (COVERED_INTERVAL_S + COVERED_SETTLE_S + 25))
    with process([observer, "observe", 1], log.path):
        ready = await_observer(log)
        offset = ready["unix"] - ready["time"]
        for number in range(1, covered_window.MAX_SETS + 1):
            # A short hold for the length of one set: the built-in arms need the panel awake.
            with process(["/usr/bin/caffeinate", "-d", "-t", str(hold_s)], output / f"hold-{number}.log"):
                arms = [covered_arm(name, output / f"set{number}" / name, observer, offset, log, built_in, initial)
                        for name in covered_window.ARMS]
            judged = covered_window.judge_set(arms)
            sets.append({"set": number, "arms": arms, "void": judged["void"], "verdicts": judged["verdicts"],
                         "outcome": judged["outcome"]})
            if not judged["void"]:
                break
    return {"built_in_screen": built_in, "screens": initial, "panel_woken_at_start": woke, "sets": sets,
            "outcome": covered_window.decide(sets)}


POINTER_EVIDENCE = ROOT / ".orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP19/pointer"
POINTER_PLACE_WAIT = 5 * 60
POINTER_RETURN_S = 1.0
POINTER_QUIET_S = 60
POINTER_CPU_S = 0.6
POINTER_FRAMES = 900


def _guard():
    import importlib.util
    spec = importlib.util.spec_from_file_location("pointer_guard", ROOT / "scripts/pointer_guard.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def cpu_seconds(pid):
    """A process's processor time (user and system), from ps, to the hundredth of a second."""
    text = subprocess.run(["/bin/ps", "-o", "time=", "-p", str(pid)], capture_output=True, encoding="utf-8",
                          errors="replace").stdout.strip()
    assert text, f"process {pid} is gone"
    seconds = 0.0
    for part in text.replace("-", ":").split(":"):
        seconds = seconds * 60 + float(part)
    return seconds


def warp(point):
    """Move the system pointer once (CGWarpMouseCursorPosition): the arm's one move and its move back."""
    import ctypes
    cg = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")

    class Point(ctypes.Structure):
        _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]
    cg.CGWarpMouseCursorPosition.argtypes = [Point]
    cg.CGWarpMouseCursorPosition.restype = ctypes.c_int32
    assert cg.CGWarpMouseCursorPosition(Point(*point)) == 0
    cg.CGAssociateMouseAndMouseCursorPosition(True)


def pointer_placed(guard, started, output):
    """Part 1: the shared display at one corner, or placed as the guard's recorded refusal says, within five
    minutes of the arm's start. The arm holds no lease while it waits."""
    samples = []
    while True:
        report = guard.report()
        samples.append({"t": round(time.time() - started, 1), **{key: report.get(key) for key in
                        ("running", "pid", "placement", "refusal", "waiting_for")}})
        placement = report.get("placement") or {}
        refusal = report.get("refusal")
        if report["running"] and placement.get("touch") == "corner":
            return report, samples, "corner"
        if report["running"] and refusal and refusal.get("got") == placement.get("shared", [None])[:2]:
            return report, samples, "refused"
        if time.time() - started > POINTER_PLACE_WAIT:
            (output / "placement-samples.json").write_text(json.dumps(samples, indent=1) + "\n")
            raise AssertionError(f"{background_launch._host_module().SHARED_NAME} stayed busy or unplaced for "
                                 f"{POINTER_PLACE_WAIT} s: run windows of processes {report.get('waiting_for')} "
                                 f"were on it; placement {placement}; refusal {refusal}")
        time.sleep(2)


POINTER_REPLACE_S = 15.0


def shared_busy(guard, system):
    """The shared display and the run windows on it, read by this process, which never configures a display."""
    shared, owners, main = guard.split(system.displays())
    busy = [row for row in system.windows()
            if guard.contact(row["rect"], shared["rect"])[0] == "overlap" and guard.run_window(row, system.environment)]
    return shared, owners, main, busy


def pointer_reconfigured(guard, guard_pid, output):
    """Part 1 after the guard's own placements: another process moves the shared display to an edge of the main
    display, along its right edge and then its bottom edge, and each time the guard places it at a corner again.
    Inside an ordinary lease, because a sleeping panel refuses a configuration, and only while no run's window is on
    the shared display, because a run compares its windows with its area."""
    record = output / "reconfigure-lease.json"
    log = (output / "reconfigure-lease.log").open("w")
    lease = subprocess.Popen([sys.executable, ROOT / "scripts/background_launch.py", "--record", record, "--limit",
                              "150", "--", "/bin/sleep", "120"], cwd=ROOT, env=clean_env(), stdin=subprocess.DEVNULL,
                             stdout=log, stderr=log, start_new_session=True)
    rows = []
    try:
        wait(lambda: record.exists() and record.stat().st_size, "the reconfiguration lease",
             seconds=background_launch.AREA_WAIT + 90)
        system = guard.Quartz()
        for side in ("right", "bottom"):
            deadline = time.time() + POINTER_PLACE_WAIT
            while True:
                shared, owners, main, busy = shared_busy(guard, system)
                if not busy:
                    break
                assert time.time() < deadline, ("run windows stayed on the shared display", busy)
                time.sleep(2)
            ox, oy, ow, oh = owners[main]["rect"]
            edge = (ox + ow, oy) if side == "right" else (ox, oy + oh)
            moved_at = time.time()
            error = guard.place_in_child(guard.state_directory(), shared["id"], edge)
            seen = next(row for row in system.displays() if row["shared"])["rect"]
            assert error == 0, (side, edge, "the configuration returned", error)

            def placed_again():
                report = guard.report()
                last = (report.get("placed") or [None])[-1]
                placement = report.get("placement") or {}
                return last and last["time"] >= moved_at and placement.get("touch") == "corner" and report
            report = wait(placed_again, f"the guard placing the display again from the {side} edge",
                          seconds=POINTER_REPLACE_S)
            assert report["pid"] == guard_pid, ("another guard placed it", report["pid"], guard_pid)
            rows.append({"side": side, "moved_to": list(edge), "error": error, "read_after_move": seen,
                         "touch_after_move": guard.arrangement(seen, [row["rect"] for row in owners])["touch"],
                         "placed": report["placed"][-1],
                         "placed_after_s": round(report["placed"][-1]["time"] - moved_at, 2),
                         "placement": report["placement"]})
    finally:
        lease.terminate()
        lease.wait(timeout=30)
        log.close()
    return rows


def pointer(output, observer, program, stage):
    """WP19.2: the pointer guard on the live Mac, on whichever display host runs. Stops no host; starts one only
    through an ordinary lease; moves the owner's pointer once to a leased game window and puts it back."""
    started = time.time()
    guard = _guard()
    host_at_start = background_launch.host_status() is not None
    creations_before = creation_count()
    initial = screens(observer)
    before = front(observer)
    # The first lease: an ordinary one, which starts the guard when none runs.
    first = subprocess.run([sys.executable, ROOT / "scripts/background_launch.py", "--record", output / "first-lease.json",
                            "--limit", "60", "--", "/usr/bin/true"], cwd=ROOT, env=clean_env(), capture_output=True,
                           text=True, timeout=background_launch.AREA_WAIT + 60)
    (output / "first-lease.log").write_text(first.stderr)
    assert first.returncode == 0, first.stderr
    assert "pointer_guard_failed" not in first.stderr, first.stderr
    running = wait(lambda: guard.lock_owner(guard.state_directory())[0] and guard.lock_owner(guard.state_directory()),
                   "the pointer guard after the first lease", seconds=10)
    guard_pid = running[1]
    status = guard.report()
    assert status.get("version", 1) >= guard.VERSION, ("a guard from older code is running", status)
    report, samples, how = pointer_placed(guard, started, output)
    (output / "placement-samples.json").write_text(json.dumps(samples, indent=1) + "\n")
    placed = {"how": how, "seconds_after_start": round(time.time() - started, 1), "report": report}
    if how == "corner":
        placed["after_reconfiguration"] = pointer_reconfigured(guard, guard_pid, output)

    # Part 2 and 3: one ordinary game in a leased run area; the pointer moved once to its centre.
    shutil.copy2(program, output / "match-proof")
    # THRUM_FRAMES ends the game by itself, as the native arm's games end, a few seconds after the move.
    game = covered_game(output / "game" / "a" / "b", "pointer", 32, clean_env(THRUM_FRAMES=str(POINTER_FRAMES)),
                        leased=True)
    try:
        row = wait(lambda: game["journal"].events("first_submission"), "the game's first submission", seconds=120)[0]
        window = game["journal"].events("game")[0]
        game["pid"] = row["pid"]
        time.sleep(1.0)
        now_screens = screens(observer)
        main = next(row for row in now_screens if row["main"])
        shared_screen = next(row for row in now_screens if row["id"] == window["display"])
        assert shared_screen["shared"], ("the game is not on the shared display", window, now_screens)
        fx, fy, fw, fh = window["frame"]
        centre = (fx + fw / 2, main["frame"][1] + main["frame"][3] - (fy + fh / 2))
        watch_log = output / "pointer-watch.jsonl"
        with process([observer, "pointer-watch", 4, guard_pid], watch_log):
            watch = sockets.Log(watch_log)
            wait(lambda: watch.events("ready"), "the pointer observer")
            time.sleep(1.0)
            origin = watch.events("pointer")[-1]
            if before["front_app"] == "com.apple.loginwindow":
                # The panel slept at the start (loginwindow is frontmost then) and the game's lease woke it, so
                # the owner's frontmost application and key window are the ones in front just before the move.
                before = front(observer)
            moved_at = time.time()
            warp(centre)
            shared_id = shared_screen["id"]

            def returned():
                rows = [row for row in watch.events("pointer") if row["unix"] >= moved_at]
                seen = next((i for i, row in enumerate(rows) if row["display"] == shared_id), None)
                return seen is not None and next((row for row in rows[seen:] if row["display"] not in (0, shared_id)),
                                                 None)
            # Put the pointer back as soon as the observer sees it returned, so an owner using the mouse loses
            # it for as short a time as the guard allows.
            try:
                back = wait(returned, "the pointer back on an owner's display", seconds=3)
            finally:
                put_back_at = time.time()
                warp((origin["x"], origin["y"]))
            time.sleep(1.0)
        exit_code = game["run"].wait(timeout=180)
    finally:
        if game["run"].poll() is None:
            stop_game(game)
    rows = watch.events("pointer")
    after = [row for row in rows if moved_at <= row["unix"] < put_back_at]
    on_shared = [row for row in after if row["display"] == shared_id]
    returned_s = back["unix"] - moved_at
    assert on_shared, ("the observer never saw the pointer on the shared display", after[:40])
    assert returned_s <= POINTER_RETURN_S, (returned_s, after[:40])
    final = next(row for row in rows if row["unix"] > put_back_at + 0.02)
    # A warp lands on a whole point, so the pointer is back where it was when it is within one point of it.
    assert abs(final["x"] - origin["x"]) < 1 and abs(final["y"] - origin["y"]) < 1, (origin, final)
    assert all(row["owner_windows"] == 0 for row in rows), "the pointer guard owns a window"
    presents = [t + (r["unix"] - r["elapsed"]) for r in profile_rows(game["dest"]) for t in r["presents"]]
    buckets = [sum(moved_at - 2.5 + 0.5 * i <= t < moved_at - 2.0 + 0.5 * i for t in presents) for i in range(10)]
    assert all(buckets), ("the game stopped submitting around the move", buckets)
    assert exit_code == 0, (exit_code, (game["dest"] / "game.log").read_text()[-2000:])
    after_front = front(observer)
    same_front = {key: before[key] for key in ("front", "front_app", "front_window")} == \
        {key: after_front[key] for key in ("front", "front_app", "front_window")}
    assert same_front, (before, after_front)

    # Part 5: one quiet minute, in which the arm moves nothing.
    cpu0 = cpu_seconds(guard_pid)
    time.sleep(POINTER_QUIET_S)
    cpu = round(cpu_seconds(guard_pid) - cpu0, 2)
    assertions = owned_assertions([guard_pid])
    assert cpu < POINTER_CPU_S, cpu
    assert not assertions, assertions
    creations_after = creation_count()
    rose = creations_after - creations_before
    assert rose <= (0 if host_at_start else 1), (creations_before, creations_after, host_at_start)
    return {"screens": initial, "screen_sharing": any(row["name"] == background_launch.SCREEN_SHARING_DISPLAY_NAME
                                                      for row in initial),
            "guard_pid": guard_pid, "placement": placed, "game": {"window": window, "lease": json.loads(
                (game["dest"] / "lease.json").read_text()), "exit": exit_code, "presents_per_half_second": buckets},
            "pointer": {"origin": origin, "moved_to": centre, "moved_at": moved_at, "seen_on_shared": len(on_shared),
                        "back": back, "returned_s": round(returned_s, 3), "put_back_at": put_back_at, "final": final},
            "front_before": before, "front_after": after_front, "guard_cpu_s_per_minute": cpu,
            "guard_assertions": assertions, "creations": [creations_before, creations_after],
            "host_running_at_start": host_at_start, "guard_report_after": guard.report()}


SLEEPER_EVIDENCE = ROOT / ".orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP20/sleeper"
SLEEPER_FREE_WAIT = 10 * 60
SLEEPER_LATE_S = 15.0
SLEEPER_CPU_S = 0.6
SLEEPER_SAMPLE_S = 0.5
SHIELD = "com.apple.loginwindow"


def _sleeper():
    import importlib.util
    spec = importlib.util.spec_from_file_location("display_sleeper", ROOT / "scripts/display_sleeper.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def hid_idle_ioreg():
    """IOHIDSystem's HIDIdleTime, the second witness of the owner's input."""
    return round(input_idle_seconds(), 2)


def sleeper_log(sleeper, since):
    path = sleeper.paths(sleeper.state_directory())["log"]
    rows = [json.loads(line) for line in path.read_text().splitlines() if line.strip()] if path.exists() else []
    return [row for row in rows if row["time"] >= since]


def sleeper_reading(live):
    """One sample of what the sleeper reads, taken by the arm itself."""
    row = {"unix": round(time.time(), 3), **live.panel(), **live.holds(), "owner_idle_s": round(live.owner_idle(), 2)}
    row["held"] = row["prevented"] or row["user_active"]
    row["lit"] = bool(row["online"] and not row["asleep"])
    return row


def pmset_custom():
    return subprocess.run(["/usr/bin/pmset", "-g", "custom"], capture_output=True, encoding="utf-8", errors="replace",
                          check=True).stdout


def wake_once_in_lease(live, output):
    """Part 3: a short wake of the sleeping panel inside the arm's lease, with the owner's-input readings taken
    on each side of it. No hold, no sleep call: if one wake does not light the panel, a second short wake."""
    before = {"unix": time.time(), "cg_hid_idle_s": round(live.owner_idle(), 2), "ioreg_hid_idle_s": hid_idle_ioreg()}
    wakes = 0
    for _ in range(2):
        subprocess.run(["/usr/bin/caffeinate", "-u", "-t", "3"], check=True)
        wakes += 1
        try:
            wait(lambda: live.panel()["asleep"] is False, "the panel's wake", seconds=10)
            break
        except RuntimeError:
            continue
    after = {"unix": time.time(), "cg_hid_idle_s": round(live.owner_idle(), 2), "ioreg_hid_idle_s": hid_idle_ioreg()}
    elapsed = after["unix"] - before["unix"]
    # A reading the wake did not move went on counting: it reads at least its earlier value plus most of the time.
    moved = {key: after[key] < before[key] + elapsed - 1.0 for key in ("cg_hid_idle_s", "ioreg_hid_idle_s")}
    row = {"before": before, "after": after, "elapsed_s": round(elapsed, 2), "wakes": wakes,
           "lit": live.panel()["asleep"] is False, "moved": moved,
           "sleeper_reads": "CGEventSourceSecondsSinceLastEventType(HIDSystemState, any input)",
           "sleeper_reading_moved": moved["cg_hid_idle_s"]}
    (output / "wake-readings.json").write_text(json.dumps(row, indent=1) + "\n")
    return row


def after_lease(live, sleeper, margin, away, ended, output):
    """Parts 3 and 4, after the arm's lease ends. Holding no lease, wait up to ten minutes for the first time
    nothing holds the display for the margin. Returns the case met: "slept", "owner_here" or "busy"."""
    samples = []
    free_since = None
    deadline = time.time() + SLEEPER_FREE_WAIT
    outcome = None
    while time.time() < deadline:
        row = sleeper_reading(live)
        samples.append(row)
        here = row["owner_idle_s"] < away
        if not row["online"]:
            outcome = {"case": "no_panel"}
            break
        if row["lit"] and not row["held"]:
            free_since = free_since or row["unix"]
        elif row["lit"] or row["held"]:
            free_since = None
        if here:
            # The owner at the Mac: the panel stays lit for twice the margin from the lease's end, and no sleep.
            if row["unix"] - ended >= 2 * margin:
                outcome = {"case": "owner_here"}
                break
            if not row["lit"]:
                outcome = {"case": "owner_here", "failure": "the panel slept under the owner"}
                break
        elif not row["lit"]:
            slept = [entry for entry in sleeper_log(sleeper, ended) if entry["event"] == "sleep"]
            outcome = {"case": "slept", "free_since": free_since, "asleep_seen": row["unix"], "sleeps": slept}
            break
        elif free_since is not None and row["unix"] - free_since > margin + SLEEPER_LATE_S:
            outcome = {"case": "late", "free_since": free_since,
                       "failure": f"the panel was still lit {margin + SLEEPER_LATE_S:g} s after nothing held it"}
            break
        time.sleep(SLEEPER_SAMPLE_S)
    (output / "after-lease-samples.json").write_text(json.dumps(samples, indent=1) + "\n")
    if outcome is None:
        outcome = {"case": "busy", "waited_s": SLEEPER_FREE_WAIT}
    outcome["samples"] = len(samples)
    return outcome, samples


def sleeper_arm(output, observer, program, stage):
    """WP20.3: the display sleeper on the live Mac. Stops no host and no other run; starts a host only through an
    ordinary lease; makes no sleep call of its own; passes in whichever state it finds the Mac and records which."""
    started = time.time()
    sleeper = _sleeper()
    live = sleeper.Live()
    host_at_start = background_launch.host_status() is not None
    creations_before = creation_count()
    custom_before = pmset_custom()
    initial = screens(observer)
    before = front(observer)
    screen_sharing = live.screen_sharing() or any(row["name"] == background_launch.SCREEN_SHARING_DISPLAY_NAME
                                                  for row in initial)
    # Part 1: an ordinary first lease starts the sleeper when none runs.
    first = subprocess.run([sys.executable, ROOT / "scripts/background_launch.py", "--record", output / "first-lease.json",
                            "--limit", "60", "--", "/usr/bin/true"], cwd=ROOT, env=clean_env(), capture_output=True,
                           text=True, timeout=background_launch.AREA_WAIT + 60)
    (output / "first-lease.log").write_text(first.stderr)
    assert first.returncode == 0, first.stderr
    assert "display_sleeper_failed" not in first.stderr, first.stderr
    state = sleeper.state_directory()
    _, sleeper_pid = wait(lambda: sleeper.lock_owner(state)[0] and sleeper.lock_owner(state),
                          "the display sleeper after the first lease", seconds=10)
    status = subprocess.run([sys.executable, ROOT / "scripts/display_host.py", "status"], cwd=ROOT, env=clean_env(),
                            capture_output=True, text=True, timeout=60)
    (output / "status-after-first-lease.json").write_text(status.stdout)
    shown = json.loads(status.stdout)["display_sleeper"]
    assert shown["running"] and shown["pid"] == sleeper_pid, shown
    assertions = owned_assertions([sleeper_pid])
    assert not assertions, assertions
    wait(lambda: sleeper.paths(state)["status"].exists() and
         json.loads(sleeper.paths(state)["status"].read_text()).get("owner_away_s") is not None,
         "the sleeper's first full pass", seconds=30)
    recorded = json.loads(sleeper.paths(state)["status"].read_text())
    margin = float(recorded["settings"]["margin_s"])
    away = float(recorded["owner_away_s"])
    part1 = {"sleeper_pid": sleeper_pid, "status": shown, "assertions": assertions, "margin_s": margin,
             "owner_away_s": away, "display_sleep_s": live.display_sleep()}

    # Part 2 and 6: the arm's own lease, live for at least twice the margin and one minute.
    at_start = sleeper_reading(live)
    owner_away = at_start["owner_idle_s"] >= away
    applicable = not screen_sharing and at_start["online"]
    hold_s = max(2 * margin, 60.0) + 15
    record = output / "arm-lease.json"
    lease_log = output / "arm-lease.log"
    with lease_log.open("w") as stream:
        lease = subprocess.Popen([sys.executable, ROOT / "scripts/background_launch.py", "--record", record,
                                  "--limit", str(int(hold_s + 120)), "--", sys.executable, "-c",
                                  f"import time; time.sleep({hold_s})"], cwd=ROOT, env=clean_env(), stdout=stream,
                                 stderr=stream)
    try:
        wait(record.exists, "the arm's lease", seconds=background_launch.AREA_WAIT + 30)
        leased_at = time.time()
        wake = None
        if applicable and owner_away and live.panel()["asleep"]:
            wake = wake_once_in_lease(live, output)
            # The owner's front app and window, which loginwindow's shield covered while the panel slept.
            wake["front_after_wake"] = front(observer)
        samples = []
        cpu0 = cpu_seconds(sleeper_pid)
        cpu_from = time.time()
        cpu = None
        while lease.poll() is None:
            samples.append(sleeper_reading(live))
            if cpu is None and time.time() - cpu_from >= 60:
                cpu = round(cpu_seconds(sleeper_pid) - cpu0, 2)
                cpu_window = round(time.time() - cpu_from, 1)
            time.sleep(SLEEPER_SAMPLE_S)
        lease_rc = lease.wait()
    finally:
        if lease.poll() is None:
            lease.terminate()
            lease.wait(timeout=60)
    ended = time.time()
    front_at_lease_end = front(observer)
    assert lease_rc == 0, (lease_rc, lease_log.read_text()[-2000:])
    (output / "lease-samples.json").write_text(json.dumps(samples, indent=1) + "\n")
    in_lease = [row for row in samples if row["unix"] >= (wake["after"]["unix"] if wake else leased_at)]
    lit_s = in_lease[-1]["unix"] - in_lease[0]["unix"] if in_lease else 0
    asleep_in_lease = [row for row in in_lease if not row["lit"]]
    slept_in_lease = [row for row in sleeper_log(sleeper, leased_at) if row["event"] == "sleep" and row["time"] <= ended]
    if applicable:
        assert lit_s >= 2 * margin, (lit_s, margin)
        assert not asleep_in_lease, asleep_in_lease[:5]
    assert not slept_in_lease, slept_in_lease
    assert cpu is not None and cpu < SLEEPER_CPU_S, cpu
    part2 = {"leased_at": leased_at, "ended": ended, "lit_s": round(lit_s, 1), "asleep_samples": len(asleep_in_lease),
             "sleeps": slept_in_lease, "samples": len(samples), "lease": json.loads(record.read_text())}
    part6 = {"cpu_s": cpu, "window_s": cpu_window}

    # Parts 3 and 4, by the state the arm found; 5 when Screen Sharing is connected.
    if not applicable:
        reason = "Screen Sharing connected" if screen_sharing else "no built-in panel online"
        part3 = part4 = {"applicable": False, "reason": reason}
        state_found = "screen_sharing" if screen_sharing else "no_panel"
    else:
        outcome, after = after_lease(live, sleeper, margin, away, ended, output)
        assert "failure" not in outcome, outcome
        state_found = outcome["case"]
        if outcome["case"] == "slept":
            assert outcome["free_since"] is not None, outcome
            sleep_rows = outcome["sleeps"]
            assert len(sleep_rows) == 1, ("the sleeper's log has that sleep", sleep_rows)
            late = sleep_rows[0]["time"] - (outcome["free_since"] + margin)
            assert -SLEEPER_SAMPLE_S - 1 <= late <= SLEEPER_LATE_S, (late, outcome)
            assert outcome["asleep_seen"] - (outcome["free_since"] + margin) <= SLEEPER_LATE_S, outcome
            away_throughout = all(row["owner_idle_s"] >= away for row in after)
            assert away_throughout, "the owner's input came while the arm waited"
            part3 = {"applicable": True, "case": "slept", "free_since": outcome["free_since"],
                     "sleep": sleep_rows[0], "asleep_seen": outcome["asleep_seen"],
                     "seconds_after_margin_end": round(late, 2), "owner_away_throughout": away_throughout,
                     "owner_idle_s_at_sleep": sleep_rows[0]["owner_idle_s"], "wake_in_lease": wake}
            part4 = {"applicable": False, "reason": "the owner was away"}
        elif outcome["case"] == "owner_here":
            slept = [row for row in sleeper_log(sleeper, ended) if row["event"] == "sleep"]
            assert not slept, slept
            assert all(row["lit"] for row in after), "the panel slept under the owner"
            part3 = {"applicable": False, "reason": "the owner was at the Mac"}
            part4 = {"applicable": True, "case": "lit", "lit_for_s": round(after[-1]["unix"] - ended, 1),
                     "sleeps": slept}
        else:
            part3 = {"applicable": True, "case": "busy", **outcome}
            part4 = {"applicable": False, "reason": "the owner was away"}
    # Part 7: nothing the arm leaves behind.
    custom_after = pmset_custom()
    assert custom_after == custom_before, (custom_before, custom_after)
    # While the panel sleeps, loginwindow's shield is frontmost (as under macOS's own display sleep; the screen lock
    # is off), so the owner's front app and window are compared while the panel is lit: at the start, or after the
    # arm's wake when the panel slept at the start, against the lease's end, and at the arm's end when it is lit.
    keys = ("front", "front_app", "front_window")
    reference = wake["front_after_wake"] if wake and before["front_app"] == SHIELD else before
    after_front = front(observer)
    panel_end = live.panel()
    assert {key: reference[key] for key in keys} == {key: front_at_lease_end[key] for key in keys}, \
        (reference, front_at_lease_end)
    shielded = after_front["front_app"] == SHIELD and panel_end["asleep"]
    if not shielded:
        assert {key: reference[key] for key in keys} == {key: after_front[key] for key in keys}, \
            (reference, after_front)
    creations_after = creation_count()
    rose = creations_after - creations_before
    assert rose <= (0 if host_at_start else 1), (creations_before, creations_after, host_at_start)
    return {"state_found": state_found, "screens": initial, "screen_sharing": screen_sharing,
            "owner_away_at_start": owner_away, "at_start": at_start, "part1": part1, "part2": part2, "part3": part3,
            "part4": part4, "part6": part6,
            "part7": {"pmset_custom_same": True, "front_before": before, "front_compared": reference,
                      "front_at_lease_end": front_at_lease_end, "front_after": after_front,
                      "front_after_is_display_sleep_shield": shielded, "panel_at_end": panel_end,
                      "creations": [creations_before, creations_after], "host_running_at_start": host_at_start},
            "sleeper_report_after": sleeper.report(), "sleep_calls_by_arm": 0,
            "duration_s": round(time.time() - started, 1)}


GATHER_EVIDENCE = ROOT / ".orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP21/gather"
GATHER_APART_S = 3.0
GATHER_TOGETHER_S = 2.0
GATHER_LATE_S = 15.0
# The leased command of the gather arm: it records the built-in panel's state as it starts.
PANEL_AT_START = """
import importlib.util, json, sys, time
spec = importlib.util.spec_from_file_location('display_sleeper', sys.argv[1])
sleeper = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sleeper)
t = time.time()
row = {'t': t, **sleeper.Live().panel()}
open(sys.argv[2], 'w').write(json.dumps(row))
"""


POWER_LINE = re.compile(r"^(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d [+-]\d{4}) (\S+)\s+(.*)$")
POWER_ASSERTION = re.compile(r"PID \d+\(.*?\) (\w+) (\w+) \"(.*?)\"")


def power_events():
    """The display notices and Thrum's own assertions in the Mac's power log, oldest first."""
    text = subprocess.run(["/usr/bin/pmset", "-g", "log"], capture_output=True, encoding="utf-8", errors="replace",
                          timeout=120).stdout
    events = []
    for line in text.splitlines():
        if not (match := POWER_LINE.match(line)):
            continue
        try:
            t = datetime.datetime.strptime(match[1], "%Y-%m-%d %H:%M:%S %z").timestamp()
        except ValueError:
            continue
        if "Display is turned on" in match[3]:
            events.append({"t": t, "kind": "on"})
        elif (found := POWER_ASSERTION.search(match[3])) and found[3].startswith("Thrum "):
            events.append({"t": t, "kind": "assertion", "action": found[1], "type": found[2], "name": found[3]})
    return events


def wake_declarations(events, start, end):
    """User-activity declarations under Thrum's lease wake name created in [start, end] of the power log."""
    return [row for row in events if row["kind"] == "assertion" and row.get("type") == "UserIsActive"
            and row.get("action") == "Created" and row.get("name") == "Thrum lease wake" and start <= row["t"] <= end]


def turned_on(events, start, end):
    return [row for row in events if row["kind"] == "on" and start <= row["t"] <= end]


def panel_lease(output, name, limit=120):
    """Start a lease around a command that records the panel's state as it starts. Returns (process, asked)."""
    asked = time.time()
    log = (output / f"{name}.log").open("w")
    proc = subprocess.Popen([sys.executable, ROOT / "scripts/background_launch.py", "--record", output / f"{name}-lease.json",
                             "--limit", str(limit), "--", sys.executable, "-I", "-c", PANEL_AT_START,
                             str(ROOT / "scripts/display_sleeper.py"), str(output / f"{name}-panel.json")],
                            cwd=ROOT, env=clean_env(), stdout=log, stderr=log)
    return proc, asked


def finished_lease(output, name, proc, timeout):
    rc = proc.wait(timeout=timeout)
    text = (output / f"{name}.log").read_text()
    assert rc == 0, (name, rc, text[-2000:])
    ready = ready_row(text.splitlines())
    panel = json.loads((output / f"{name}-panel.json").read_text())
    return {"ready": ready, "panel_at_start": panel, "exit": rc}


def lit_lease(output, name, gather_s):
    """Part 1: a lease that finds the panel lit starts with no wake and no wait."""
    start = time.time()
    proc, asked = panel_lease(output, name)
    row = finished_lease(output, name, proc, background_launch.AREA_WAIT + 120)
    end = time.time()
    found = row["ready"]["panel"]
    assert found["panel"] in ("lit", "screen_sharing"), found
    assert row["ready"]["waited_s"] == 0.0 and found["woke"] is False, found
    assert row["panel_at_start"]["asleep"] is False, row["panel_at_start"]
    started = row["panel_at_start"]["t"] - asked
    assert started < gather_s / 2, ("the lease waited", started)
    events = power_events()
    declared = wake_declarations(events, start - 1, end + 1)
    assert not declared, declared
    return {**row, "asked": asked, "ended": end, "seconds_to_start": round(started, 2), "thrum_declarations": declared}


def wait_for_sleep(live, away):
    """Holding no lease, wait up to ten minutes for the display sleeper to put the panel to sleep."""
    deadline = time.time() + SLEEPER_FREE_WAIT
    samples = 0
    while time.time() < deadline:
        row = sleeper_reading(live)
        samples += 1
        if not row["online"]:
            return {"case": "no_panel", "samples": samples}
        if row["owner_idle_s"] < away:
            return {"case": "owner_here", "samples": samples, "owner_idle_s": row["owner_idle_s"]}
        if not row["lit"]:
            return {"case": "asleep", "asleep_seen": row["unix"], "samples": samples}
        time.sleep(SLEEPER_SAMPLE_S)
    return {"case": "busy", "waited_s": SLEEPER_FREE_WAIT, "samples": samples}


def gathered_leases(output, gather_s):
    """Part 2: two leases three seconds apart, asked while the panel sleeps, start together on one wake."""
    first, first_asked = panel_lease(output, "first")
    time.sleep(GATHER_APART_S)
    second, second_asked = panel_lease(output, "second")
    timeout = gather_s + background_launch.AREA_WAIT + 120
    one = finished_lease(output, "first", first, timeout)
    two = finished_lease(output, "second", second, timeout)
    starts = [one["panel_at_start"]["t"], two["panel_at_start"]["t"]]
    assert abs(starts[0] - starts[1]) <= GATHER_TOGETHER_S, starts
    assert max(starts) - first_asked <= gather_s + GATHER_LATE_S, (starts, first_asked)
    assert one["panel_at_start"]["asleep"] is False and two["panel_at_start"]["asleep"] is False, \
        (one["panel_at_start"], two["panel_at_start"])
    found = [one["ready"]["panel"], two["ready"]["panel"]]
    woke = sum(bool(row.get("woke")) for row in found)
    assert woke <= 1, found
    events = power_events()
    window = (first_asked - 1, min(starts) + 1)
    on = turned_on(events, *window)
    declared = wake_declarations(events, *window)
    assert len(on) == 1, ("the display turned on once", on)
    # When neither lease woke the panel, another run lit it first: at most that run's own declaration shows.
    assert len(declared) == woke if woke else len(declared) <= 1, \
        ("one declaration under Thrum's name when a lease woke the panel", declared, found)
    return {"lit_by_another_run": not woke, "first": one, "second": two, "asked": [first_asked, second_asked],
            "seconds_apart_asked": round(second_asked - first_asked, 2),
            "starts": starts, "seconds_apart_started": round(abs(starts[0] - starts[1]), 3),
            "first_start_after_first_asked_s": round(min(starts) - first_asked, 2), "gather_s": gather_s,
            "woken_by_a_lease": woke == 1, "display_turned_on": on, "thrum_declarations": declared}


def gather_arm(output, observer):
    """WP21.2: on the live Mac, a lease wakes a sleeping panel itself and leases that find it asleep start together.
    Stops no host and no other run; makes no sleep call of its own; passes in whichever state it finds and records
    which."""
    started = time.time()
    sleeper = _sleeper()
    live = sleeper.Live()
    host_at_start = background_launch.host_status() is not None
    creations_before = creation_count()
    before = front(observer)
    at_start = sleeper_reading(live)
    screen_sharing = live.screen_sharing() or any(row["name"] == background_launch.SCREEN_SHARING_DISPLAY_NAME
                                                  for row in screens(observer))
    values = sleeper.settings(sleeper.state_directory())
    gather_s = float(values["gather_s"] or 0)
    away = float(values["owner_away_s"] or live.display_sleep() or 0)
    lit_at_start = at_start["lit"]
    result = {"at_start": at_start, "lit_at_start": lit_at_start, "screen_sharing": screen_sharing,
              "gather_s": gather_s, "owner_away_s": away, "host_running_at_start": host_at_start}
    part1 = lit_lease(output / "part1", "lit", gather_s) if lit_at_start or screen_sharing else None
    front_lit = before if lit_at_start else None
    if screen_sharing:
        result["part2"] = {"applicable": False, "reason": "Screen Sharing connected"}
        result["part3"] = {"applicable": True, **part1}
        state_found = "screen_sharing"
    elif not at_start["online"]:
        result["part2"] = {"applicable": False, "reason": "no built-in panel online"}
        state_found = "no_panel"
    else:
        waited = wait_for_sleep(live, away) if away else {"case": "owner_here", "reason": "display sleep is never"}
        result["wait_for_sleep"] = waited
        if waited["case"] == "asleep":
            result["part2"] = {"applicable": True, **gathered_leases(output / "part2", gather_s)}
            state_found = "gathered"
            front_lit = front_lit or front(observer)
            if part1 is None:
                # The panel was asleep when the arm started: part 1 runs now, against the panel the leases lit.
                part1 = {**lit_lease(output / "part1", "lit", gather_s), "when": "after part 2"}
        else:
            state_found = waited["case"]
            result["part2"] = {"applicable": False, "reason": waited["case"]}
        result["part3"] = {"applicable": False, "reason": "Screen Sharing not connected"}
    result["part1"] = part1 or {"applicable": False, "reason": "the panel was not lit"}
    # Part 4: the owner's front app and key window, compared while the panel is lit (loginwindow's shield is
    # frontmost over a sleeping panel), and the boot's creation count.
    keys = ("front", "front_app", "front_window")
    after = front(observer)
    panel_end = live.panel()
    if front_lit is not None and not (after["front_app"] == SHIELD and panel_end["asleep"]):
        assert {key: front_lit[key] for key in keys} == {key: after[key] for key in keys}, (front_lit, after)
    creations_after = creation_count()
    assert creations_after - creations_before <= (0 if host_at_start else 1), (creations_before, creations_after)
    result["part4"] = {"front_before": before, "front_compared": front_lit, "front_after": after,
                       "panel_at_end": panel_end, "creations": [creations_before, creations_after]}
    return {"state_found": state_found, **result, "sleep_calls_by_arm": 0, "sleeper_report_after": sleeper.report(),
            "duration_s": round(time.time() - started, 1)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arm", choices=("native", "displays", "launchers", "match", "lifetime", "unavailable",
                                        "bounded", "shared", "kept", "covered", "pointer", "sleeper", "gather"))
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    root = {"bounded": BOUNDED_EVIDENCE, "shared": SHARED_EVIDENCE, "kept": KEPT_EVIDENCE,
            "covered": COVERED_EVIDENCE, "pointer": POINTER_EVIDENCE,
            "sleeper": SLEEPER_EVIDENCE, "gather": GATHER_EVIDENCE}.get(args.arm,
                                                                                             EVIDENCE / args.arm)
    output = (args.output or root / time.strftime("%Y%m%d-%H%M%S")).absolute()
    output.mkdir(parents=True, exist_ok=False)
    SCRATCH.mkdir(parents=True, exist_ok=True)
    metadata = identity()
    (output / "identity.json").write_text(json.dumps(metadata, indent=2))
    with tempfile.TemporaryDirectory(prefix=args.arm + "-", dir=SCRATCH) as scratch:
        stage = Path(scratch)
        observer = observer_binary(stage)
        all_screens = screens(observer)
        assert all_screens, "No live AppKit screens"
        program = stage / "match-proof"
        if args.arm in {"native", "displays", "lifetime", "bounded", "shared", "kept", "covered", "pointer"}:
            metadata["match_artifact_sha256"] = session_windowed.build(sockets.MAC, program)
        if args.arm == "covered":
            # Opens unattended windows behind the owner's on the built-in screen and one leased control;
            # it stops no host and creates at most the one display an ordinary lease may.
            result = covered(output, observer, program, stage)
            summary = {**metadata, **result, "result": "pass", "arm": args.arm}
            (output / "result.json").write_text(json.dumps(summary, indent=2) + "\n")
            record = {
                "measured": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
                "revision": metadata.get("revision") or metadata.get("commit"), "identity": metadata,
                "machine": {"model": subprocess.check_output(["/usr/sbin/sysctl", "-n", "hw.model"], text=True).strip(),
                            "cpu": subprocess.check_output(["/usr/sbin/sysctl", "-n", "machdep.cpu.brand_string"],
                                                           text=True).strip(),
                            "os": subprocess.check_output(["/usr/bin/sw_vers", "-productVersion"], text=True).strip()},
                "game": "match-proof window-host, release (scripts/session_windowed.py build), 640x360 pixels, "
                        "THRUM_REPORT=1, one Crowd Match Host window per game",
                "command": "python3 scripts/check_background_windows.py covered",
                "evidence": os.path.relpath(output, ROOT),
                "rule": covered_window.RULE, "not_measured": covered_window.NOT_MEASURED,
                **result}
            fixture = ROOT / covered_window.RECORD
            fixture.write_text(json.dumps(record, indent=1) + "\n")
            print(os.path.relpath(output, ROOT))
            print(f"outcome: {result['outcome']}")
            return
        if args.arm == "pointer":
            # Stops no host and starts one only through an ordinary lease; moves the owner's pointer once.
            result = pointer(output, observer, program, stage)
            summary = {**metadata, **result, "result": "pass", "arm": args.arm}
            (output / "result.json").write_text(json.dumps(summary, indent=2) + "\n")
            print(os.path.relpath(output, ROOT))
            return
        if args.arm == "sleeper":
            # Stops no host and no run, starts a host only through an ordinary lease and makes no sleep call.
            result = sleeper_arm(output, observer, program, stage)
            summary = {**metadata, **result, "result": "pass", "arm": args.arm}
            (output / "result.json").write_text(json.dumps(summary, indent=2) + "\n")
            print(os.path.relpath(output, ROOT))
            print(f"state found: {result['state_found']}")
            return
        if args.arm == "gather":
            # Stops no host and no run, starts a host only through an ordinary lease and makes no sleep call.
            for part in ("part1", "part2"):
                (output / part).mkdir()
            try:
                result = gather_arm(output, observer)
            except BaseException:
                import traceback
                (output / "failure.txt").write_text(traceback.format_exc())
                raise
            summary = {**metadata, **result, "result": "pass", "arm": args.arm}
            (output / "result.json").write_text(json.dumps(summary, indent=2) + "\n")
            print(os.path.relpath(output, ROOT))
            print(f"state found: {result['state_found']}")
            return
        if args.arm == "kept":
            # Never kills or stops the host and never wakes the display; part 4 lets the panel sleep.
            result = kept(output, observer, program, stage)
            summary = {**metadata, **result, "result": "pass", "arm": args.arm}
            (output / "result.json").write_text(json.dumps(summary, indent=2) + "\n")
            print(os.path.relpath(output, ROOT))
            return
        with creations_bounded(args.arm, background_launch._compile_helper(stage), output) as admitted:
            metadata["admission"] = admitted
            run_arm(args, stage, output, observer, program, all_screens, metadata)


def run_arm(args, stage, output, observer, program, all_screens, metadata):
    if args.arm == "shared":
        # Runs in whichever session the Mac is in. Leases hold the display awake for their lives only.
        result = shared(output, observer, program, stage)
        summary = {**metadata, **result, "result": "pass", "arm": args.arm}
        (output / "result.json").write_text(json.dumps(summary, indent=2) + "\n")
        print(os.path.relpath(output, ROOT))
        return
    if args.arm == "bounded":
        # Runs in whichever session the Mac is in; wakes a sleeping panel once at its start, holds nothing.
        result = bounded(output, observer, program, stage)
        summary = {**metadata, **result, "result": "pass", "arm": args.arm}
        (output / "result.json").write_text(json.dumps(summary, indent=2) + "\n")
        print(os.path.relpath(output, ROOT))
        return
    with awake(observer, output):
        if args.arm == "native":
            result = native(stage, output, observer, program, next(row for row in all_screens if row["builtin"]))
        elif args.arm == "displays":
            display_fixture(output)
            # Select a hardware secondary if present. A temporary display
            # from a different proof may detach at any time, so don't borrow it.
            current = screens(observer)
            attached = [row for row in current if not row["temporary"]]
            if len(attached) > 1:
                secondary = output / "secondary"
                secondary.mkdir()
                result = {"secondary": displays(secondary, observer, program, attached[1]["id"])}
            else:
                initial = output / "initial"
                initial.mkdir()
                result = {"initial": displays(initial, observer, program, attached[0]["id"])}
                secondary = output / "secondary"
                secondary.mkdir()
                with background_launch.virtual_display(clean_env()) as (_, lease):
                    result["secondary"] = displays(secondary, observer, program, lease["display_id"])
            result["fixture"] = "fixture.log"
        elif args.arm == "match":
            result = match(output, observer)
        elif args.arm == "lifetime":
            result = lifetime(output, observer, program, next(row for row in all_screens if row["builtin"]))
        elif args.arm == "unavailable":
            result = unavailable(output, observer, next(row for row in all_screens if row["builtin"]))
        else:
            result = launchers(stage, output, observer, next(row for row in all_screens if row["builtin"]))
    summary = {**metadata, **result, "result": "pass", "arm": args.arm}
    (output / "result.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(os.path.relpath(output, ROOT))


if __name__ == "__main__":
    main()
