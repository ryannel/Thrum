#!/usr/bin/env python3
"""Prove the unattended launch policy using actual AppKit windows and submitted Metal frames."""

import argparse
from contextlib import ExitStack, contextmanager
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
           if key not in {"THRUM_BACKGROUND", "THRUM_DISPLAY", "ORCHESTRATE_ROLE",
                          "THRUM_WINDOW_REPORT", "THRUM_BACKGROUND_CONTROLS", "THRUM_FRAMES"}}
    return dict(env, **settings)


@contextmanager
def process(args, log, *, env=None):
    with log.open("w") as stream:
        proc = subprocess.Popen([str(arg) for arg in args], cwd=ROOT, env=env, stdout=stream,
                                stderr=subprocess.STDOUT, start_new_session=True)
        try:
            yield proc
        finally:
            if proc.poll() is None:
                os.killpg(proc.pid, signal.SIGTERM)
                try:
                    proc.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    os.killpg(proc.pid, signal.SIGKILL)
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
    assert all(row["front"] not in (set(pids) | {ready["pid"]}) and not row["witness_key"]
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


def check_game(log, pid, *, controls=False, draw=True, multiple=False):
    rows = log.read()
    if multiple:
        rows = [row for row in rows if row["pid"] == pid]
    assert rows and all(row["pid"] == pid for row in rows), rows
    def events(event):
        return [row for row in rows if row["event"] == event]
    kinds = ("game", "settled", "first_submission") if draw else ("game", "settled")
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


def native(stage, output, observer, program, screen):
    workspace = output / "workspace.jsonl"
    log = sockets.Log(workspace)
    game_logs = {}
    starts = {}
    env = clean_env(ORCHESTRATE_ROLE="build", THRUM_DISPLAY=str(screen["index"]),
                    THRUM_BACKGROUND_CONTROLS="1", THRUM_FRAMES="360")
    with process([observer, "witness", screen["index"]], workspace):
        await_observer(log)
        with ExitStack() as children:
            pids = []
            for name, x in (("left", 32), ("right", 400)):
                journal = output / f"{name}.window.jsonl"
                game_logs[name] = sockets.Log(journal)
                arguments = [program, "window-host", stage / f"{name}.session.jsonl",
                             stage / f"{name}.control", 3600, x]
                child = children.enter_context(process(arguments, output / f"{name}.log",
                                                       env=dict(env, THRUM_WINDOW_REPORT=str(journal))))
                pids.append(child)
                starts[name] = child.pid
            receipts = []
            for (name, journal), child in zip(game_logs.items(), pids, strict=True):
                wait(lambda: journal.events("controls") and journal.events("settled"),
                     f"{name} native window and its ordinary-level controls")
                receipts.extend(check_game(journal, child.pid, controls=True, draw=False))
            assert all(row["wants_focus"] and row["wants_top"] for row in receipts
                       if row["event"] == "game"), receipts
            wait(lambda: any(
                {row["pid"] for row in stack["windows"]} >= set(starts.values())
                for stack in log.events("stack")), "both game PIDs ordered concurrently")
            check_stack(log, receipts)
            covered = [journal.events("settled")[0] for journal in game_logs.values()
                       if not journal.events("settled")[0]["visible"]]
            if not covered:
                for child in pids:
                    assert child.wait(timeout=45) == 0, child.pid
        time.sleep(0.3)
        check_no_activation(log, list(starts.values()))
        check_stack(log, receipts)
        for journal, child in zip(game_logs.values(), pids, strict=True):
            check_game(journal, child.pid, controls=True, draw=not covered)
    if covered:
        (output / "covered.json").write_text(json.dumps(covered, indent=2))
        raise RuntimeError(f"Native windows were correctly ordered but fully covered on display {screen['id']}. "
                           f"Metal submissions are not qualified; see {output / 'covered.json'}")
    return {"pids": starts, "windows": receipts, "screen": screen}


def displays(output, observer, program, screen, all_screens):
    env = clean_env(ORCHESTRATE_ROLE="build")
    fixtures = ["cargo", "test", "--offline", "--locked", "-p", "thrum-app", "--lib",
                "background::tests"]
    with (output / "fixture.log").open("w") as stream:
        subprocess.run(fixtures, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT, check=True,
                       env=dict(env, CARGO_PROFILE_TEST_DEBUG="0", CARGO_INCREMENTAL="0"))
    for arm, selector in (("name", screen["name"]), ("index", str(screen["index"])),
                          ("unknown", "Unattached Thrum test display"), ("invalid-index", "0")):
        dest = output / arm
        dest.mkdir()
        path = dest / "window.jsonl"
        workspace = dest / "workspace.jsonl"
        log = sockets.Log(workspace)
        with process([observer, "observe", screen["index"]], workspace):
            await_observer(log)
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
                        assert f"{option['index']}: {option['name']} (ID {option['id']})" in answer, answer
            time.sleep(0.2)
            check_no_activation(log, [pid])
            if arm.startswith(("unknown", "invalid")):
                assert not any(win["pid"] == pid for entry in log.events("stack") for win in entry["windows"])
    return {"target_screen": screen, "screens": all_screens, "fixture": "fixture.log"}


def match(output, observer, screen):
    for arm, observer_mode in (("covered", "cover"), ("exposed", "witness")):
        dest = output / arm
        dest.mkdir()
        summary = dest / "match.json"
        workspace = dest / "workspace.jsonl"
        log = sockets.Log(workspace)
        with process([observer, observer_mode, screen["index"]], workspace):
            await_observer(log)
            path = dest / "command.log"
            command = [sys.executable, ROOT / "scripts/session_match.py", "windowed", "--target",
                       "mac-metal", "--output", summary]
            with process(command, path, env=clean_env(THRUM_DISPLAY=str(screen["index"]))) as run:
                rc = run.wait(timeout=210)
            time.sleep(0.3)
            if arm == "covered":
                assert rc != 0 and not summary.exists(), path
                record = next(json.loads(row) for row in path.read_text().splitlines()
                              if row.startswith('{"result": "deferred"'))
                assert not record["host_started"], record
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
                pids = {"host": authority.events("host")[0]["pid"], "client": replica.events("client")[0]["pid"]}
                check_no_activation(log, list(pids.values()))
                receipts = [row for name, pid in pids.items()
                            for row in check_game(sockets.Log(raw / f"{name}.window.jsonl"), pid)]
                check_stack(log, receipts)
            exited = record["children"] if arm == "covered" else pids.values()
            for pid in exited:
                assert subprocess.run(["/bin/kill", "-0", str(pid)], capture_output=True).returncode, pid
            if arm == "covered" and record["peer"] != "client":
                raise RuntimeError("The owner's desk already covers the host. A match deferred and cleaned up "
                                   "correctly, but the client-only fixture needs the host partly visible.")
    return {"deferral": "covered/deferral.json", "match": "exposed/match.json"}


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
        assert loaded["THRUM_DISPLAY"] == str(screen["index"])
        pids.append(int(loaded["pid"]))
        commands[mode] = command
    return commands, pids


def launchers(stage, output, observer, screen):
    workspace = output / "workspace.jsonl"
    log = sockets.Log(workspace)
    env = clean_env(THRUM_DISPLAY=str(screen["index"]))
    assert not background_launch.requested(env), "owner defaults must stay interactive"
    attended = background_launch.attended(env, built_in=True)
    assert attended["THRUM_BACKGROUND"] == "0" and "THRUM_DISPLAY" not in attended
    assert attended["THRUM_REQUIRE_BUILTIN_DISPLAY"] == "1"
    with process([observer, "observe", screen["index"]], workspace):
        await_observer(log)
        launch_args, pids = launch_services(stage, output, observer, env, screen)
        sdk = output / "sdk"
        with process([sys.executable, ROOT / "scripts/sdk_tools_page.py", "mac-metal",
                      "--background-smoke", "--output", sdk], output / "sdk-driver.log", env=env) as run:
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
        windows = check_game(sockets.Log(sdk / "window.jsonl"), child["pid"], multiple=True)
        assert windows[0]["display"] == screen["id"], windows
    mcp_windows = check_game(sockets.Log(sdk / "mcp-window.jsonl"), mcp["pid"], draw=False)
    assert mcp_windows[0]["display"] == screen["id"], mcp_windows
    input_record = json.loads((sdk / "native-input.record.json").read_text())
    assert [row["step"]["code"] for row in input_record["steps"]] == ["F1"] * 3, input_record
    click = json.loads((sdk / "background-input.json").read_text())
    assert click["f1Opened"].startswith("http://127.0.0.1:") and click["click"], click
    return {"screen": screen, "launch_services": launch_args, "sdk_children": [*observed, restart, mcp],
            "sdk_input": "sdk/background-input.json", "owner": "interactive",
            "attended": {"THRUM_BACKGROUND": "0", "THRUM_REQUIRE_BUILTIN_DISPLAY": "1"}}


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
    parser.add_argument("arm", choices=("native", "displays", "launchers", "match"))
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
        screen = all_screens[0]
        if args.arm == "displays" and len(all_screens) > 1:
            screen = all_screens[1]
        program = stage / "match-proof"
        if args.arm in ("native", "displays", "match"):
            metadata["match_artifact_sha256"] = session_windowed.build(sockets.MAC, program)
        with awake(observer, output):
            if args.arm == "native":
                result = native(stage, output, observer, program, screen)
            elif args.arm == "displays":
                result = displays(output, observer, program, screen, all_screens)
            elif args.arm == "match":
                result = match(output, observer, screen)
            else:
                result = launchers(stage, output, observer, screen)
    summary = {**metadata, **result, "result": "pass", "arm": args.arm}
    (output / "result.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(os.path.relpath(output, ROOT))


if __name__ == "__main__":
    main()
