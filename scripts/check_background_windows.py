#!/usr/bin/env python3
"""Prove the unattended launch policy using actual AppKit windows and submitted Metal frames."""

import argparse
from contextlib import ExitStack, contextmanager
import hashlib
import json
import os
import plistlib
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
from sim2d_conformance import ROOT, identity

EVIDENCE = ROOT / ".orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP6"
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
    assert not any(row["active"] or row["key"] or row["event"] == "became_key" or row["policy"] != 1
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
            games = [row for row in windows if row["event"] == "game"]
            assert max(row["frame"][0] for row in games) < min(row["frame"][0] + row["frame"][2] for row in games)
            check_stack(log, windows)
            check_physical_cover(log, submissions, physical)
    return {"pids": starts, "windows": windows, "submissions": submissions, "screen": screen,
            "physical_screen": physical, "lease": receipt}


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
                if arm in {"name", "index"}:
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
            if arm.startswith(("unknown", "invalid")):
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
            witness.enter_context(process([observer, observer_mode, screen["index"]], workspace))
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
                check_stack(log, receipts)
            exited = record["children"] if arm == "covered" else pids.values()
            for pid in exited:
                assert subprocess.run(["/bin/kill", "-0", str(pid)], capture_output=True).returncode, pid
    assert leases["covered"]["name"] != leases["exposed"]["name"]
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
    assert ready["display_id"] == released["display_id"] and released["removed"], receipts
    return ready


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
    return {**result, "entrypoints": window_entrypoints(stage, output)}


def window_entrypoints(stage, output):
    entries = [
        ("window-check", "game_ui.py", ["window", "--target", "mac-metal"], "summary.json"),
        ("window-capture", "apple_presentation.py", ["transition-capture", "--target", "mac-metal"],
         "transition-capture.json"),
    ]
    outputs = {}
    for label, script, args, summary in entries:
        # Runtime transition capture uses a raw spool. Only the compact join,
        # hashes and checked traces belong in the shared evidence folder.
        path = (stage if label == "window-capture" else output) / label
        stdout = output / f"{label}.log"
        settings = ({"THRUM_MAC_PATTERN": "1"} if label == "window-capture" else
                    {"CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_INCREMENTAL": "0"})
        command = [sys.executable, ROOT / "scripts" / script, *args, "--output", path]
        with process(command, stdout, env=clean_env(**settings)) as run:
            assert run.wait(timeout=900) == 0, stdout
        ready = command_display(stdout)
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
        if label == "window-capture":
            for run_dir in sorted(j.parent for j in journals):
                spool = run_dir / "frames.rgba"
                records = [line.split() for line in (run_dir / "extents.tsv").read_text().splitlines()[1:]]
                assert records and spool.stat().st_size == sum(int(w) * int(h) * 4 for _, w, h in records)
                with spool.open("rb") as stream:
                    digest = hashlib.file_digest(stream, "sha256").hexdigest()
                (run_dir / "spool-sha256.txt").write_text(f"{digest}  {spool.name}\n")
                # The check consumed its own raw spool. Retain the checked size,
                # capture join, engine logs and digest rather than gigabytes of pixels.
                spool.unlink()
            shutil.copytree(path, output / label)
        outputs[label] = {"command": list(map(str, command)), "display": ready, "summary": summary, "overrides": settings}
    assert outputs["window-check"]["display"]["name"] != outputs["window-capture"]["display"]["name"]
    return outputs


def live_pid(pid):
    # kill -0 alone also accepts a dead, unreaped zombie.
    state = subprocess.run(["/bin/ps", "-o", "stat=", "-p", str(pid)],
                           capture_output=True, text=True, check=False).stdout.strip()
    return bool(state and not state.startswith("Z"))


def wrapper(program, output):
    return [sys.executable, ROOT / "scripts/background_launch.py", "--record", output / "lease.json", "--",
            program, "window-host", output / "game.jsonl", output / "control", 3600]


def observed_on_display(sample, window, display):
    area = next((row["bounds"] for row in sample["display_bounds"] if row["id"] == display), None)
    if area is None:
        return False
    x, y, width, height = area
    for row in sample["windows"]:
        if row["pid"] == window["pid"] and row["number"] == window["number"]:
            bounds = row["bounds"]
            return (x <= bounds["X"] and bounds["X"] + bounds["Width"] <= x + width and
                    y <= bounds["Y"] and bounds["Y"] + bounds["Height"] <= y + height)
    return False


def live_wrapper(run, output, log):
    wait(lambda: (output / "lease.json").exists(), "allocated run display")
    assert run.poll() is None
    lease = json.loads((output / "lease.json").read_text())
    journal = sockets.Log(output / "window.jsonl")
    window = wait(lambda: journal.events("first_submission"), "ordinary game submitted")[0]
    assert window["display"] == lease["display_id"] and window["pid"] != run.pid
    def on_display():
        return next((sample for sample in log.events("stack")
                     if observed_on_display(sample, window, lease["display_id"])), None)
    return lease, window, wait(on_display, "outside WindowServer observer saw the live run window")


def lifetime(output, observer, program, physical):
    baseline_screens = screens(observer)
    baseline = background_launch.online_displays()
    records = {}
    env = clean_env(THRUM_FRAMES="3600")
    log = sockets.Log(output / "workspace.jsonl")
    with process([observer, "lifetime", physical["index"]], log.path):
        await_observer(log)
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
                    with process(wrapper(program, concurrent), concurrent / "launcher.log",
                                 env=dict(env, THRUM_FRAMES="420",
                                          THRUM_WINDOW_REPORT=str(concurrent / "window.jsonl"))) as other:
                        peer, peer_window, peer_before = live_wrapper(other, concurrent, log)
                        assert peer["display_id"] != display
                        killed = time.monotonic()
                        run.kill()
                        assert run.wait(timeout=6) == -signal.SIGKILL
                        def empty_with_display():
                            return next((row for row in log.events("stack") if row["time"] >= killed
                                         and display in row["online"] and not any(
                                             win["pid"] == window["pid"] or win["group"] == run.pid for win in row["windows"])), None)
                        empty = wait(empty_with_display, "all run windows gone before unplug", seconds=10)
                        def gone_with_neighbor():
                            return next((row for row in log.events("stack") if row["time"] > empty["time"]
                                         and display not in row["online"] and peer["display_id"] in row["online"]
                                         and observed_on_display(row, peer_window, peer["display_id"])), None)
                        gone = wait(gone_with_neighbor, "run ID removed with neighbor still live", seconds=10)
                        assert other.poll() is None
                        assert other.wait(timeout=20) == 0
                        wait(lambda: not live_pid(peer["helper_pid"]) and
                             peer["display_id"] not in background_launch.online_displays(), "neighbor teardown")
                    records[arm] = {"before": before, "windows_gone": empty, "display_gone": gone,
                                    "other": peer, "other_before": peer_before}
                else:
                    if arm == "game-crash":
                        os.kill(window["pid"], signal.SIGKILL)
                    assert run.wait(timeout=20) == (137 if arm == "game-crash" else 0)
                    records[arm] = {"before": before}
                wait(lambda: not live_pid(lease["helper_pid"]) and not live_pid(window["pid"]) and
                     display not in background_launch.online_displays(), f"{arm} teardown", seconds=10)
                records[arm].update(lease=lease, game=window)
        assert all(row["main"] == next(s["id"] for s in baseline_screens if s["main"])
                   for row in log.events("stack"))
        check_no_activation(log, [record["game"]["pid"] for record in records.values()] + [peer_window["pid"]])
    assert baseline <= background_launch.online_displays()
    after = {row["id"]: row for row in screens(observer)}
    for screen in baseline_screens:
        assert all(after[screen["id"]][key] == screen[key] for key in ("id", "frame", "scale", "builtin", "main"))
    return {"before": baseline_screens, "after": list(after.values()), "runs": records}


def unavailable(output, observer, physical):
    baseline = background_launch.online_displays()
    log = sockets.Log(output / "workspace.jsonl")
    records = {}
    with process([observer, "lifetime", physical["index"]], log.path):
        await_observer(log)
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
            rows = [json.loads(line) for line in (dest / "launcher.log").read_text().splitlines()
                    if line.startswith("{")]
            row = rows[0]
            assert row["result"] == "deferred" and row["operation"] == operation and row["macOS"] and row["remedy"]
            assert bool(row["display_id"]) == (fault == "mode"), row
            if row["display_id"]:
                assert rows[-1]["removed"] and row["display_id"] not in background_launch.online_displays()
            assert sorted(path.name for path in dest.iterdir()) == ["launcher.log"]
            tools = {}
            for name, command, summary in (
                ("match", ["session_match.py", "windowed", "--target", "mac-metal"], "match.json"),
                ("capture", ["apple_presentation.py", "transition-capture", "--target", "mac-metal"], "capture"),
            ):
                target = dest / summary
                command = [sys.executable, ROOT / "scripts" / command[0], *command[1:], "--output", target]
                with process(command, dest / f"{name}.log", env=env) as run:
                    groups.append(run.pid)
                    assert run.wait(timeout=30) == 75
                assert not target.exists() or (target.is_dir() and not list(target.iterdir())), target
                reports = [json.loads(line) for line in (dest / f"{name}.log").read_text().splitlines()
                           if line.startswith("{")]
                assert reports[0]["operation"] == operation and reports[0]["result"] == "deferred"
                if reports[0]["display_id"]:
                    assert reports[-1]["removed"]
                tools[name] = reports
            assert not (dest / "window.jsonl").exists()
            assert not any(win["group"] in groups or win["pid"] in groups
                           for sample in log.events("stack") for win in sample["windows"])
            records[fault] = {"deferral": row, "start": before, "end": after, "entrypoints": tools,
                              "launcher_groups": groups}
    assert baseline <= background_launch.online_displays()
    return records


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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arm", choices=("native", "displays", "launchers", "match", "lifetime", "unavailable"))
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    output = (args.output or EVIDENCE / args.arm / time.strftime("%Y%m%d-%H%M%S")).absolute()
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
        if args.arm in {"native", "displays", "lifetime"}:
            metadata["match_artifact_sha256"] = session_windowed.build(sockets.MAC, program)
        with awake(observer, output):
            if args.arm == "native":
                result = native(stage, output, observer, program, next(row for row in all_screens if row["builtin"]))
            elif args.arm == "displays":
                display_fixture(output)
                # Select a hardware secondary if present. A temporary display
                # from a different proof may detach at any time, so don't borrow it.
                current = screens(observer)
                attached = [row for row in current if not row["name"].startswith("T-")]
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
