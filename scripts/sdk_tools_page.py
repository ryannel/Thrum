#!/usr/bin/env python3
"""Run the 2,000-entity tools-page proof on the Mac or Chrome."""
import argparse
from contextlib import nullcontext
import json
from pathlib import Path
import os
import shutil
import signal
import subprocess
import tempfile
import time
import urllib.request

import background_launch
import lease_build

from sdk_outside_game import ROOT, installed, process, run

EVIDENCE = ROOT / ".orchestrate/evidence/GAME-SDK/WP29"
FIXTURE = ROOT / "tests/fixtures/game-sdk/tools-page"


def stop_game(tool, generation, env):
    if background_launch.display_metadata(env):
        # The tool and its children remain in the display's group. Shut down the
        # exact game, not the group that also owns this proof and the lease.
        os.kill(game_pid(tool, generation), signal.SIGTERM)
    else:
        os.killpg(tool.pid, signal.SIGINT)
    tool.wait(timeout=10)


def wait_for(fn, label, launched=None, seconds=480):
    end = time.monotonic() + seconds
    while time.monotonic() < end and (launched is None or launched.poll() is None):
        result = fn()
        if result:
            return result
        time.sleep(0.15)
    raise RuntimeError(f"Could not observe {label}")


def window_event(journal, event, pid=None):
    if not journal.exists():
        return None
    with journal.open() as stream:
        for line in stream:
            if not line.endswith("\n"):
                break
            row = json.loads(line)
            if row["event"] == event and (pid is None or row["pid"] == pid):
                return row
    return None


def game_pid(tool, generation=0):
    def child():
        listing = subprocess.check_output(
            ["/bin/ps", "-ww", "-axo", "pid=,ppid=,command="], encoding="utf-8", errors="replace")
        for row in listing.splitlines():
            pid, parent, command = row.split(maxsplit=2)
            if int(parent) == tool.pid and f"/game-{generation} " in command:
                return int(pid)
        return None
    return wait_for(child, "native game process", tool)


def wake_display(log, sender=None):
    run(log, ["/usr/bin/caffeinate", "-u", "-t", "3"], ROOT)
    if sender is None or run(log, [sender, "console"], ROOT).strip() == "awake":
        return
    # A user-activity assertion alone can leave this Mac's session idle.
    # Cycle the display before taking the longer assertion for the run.
    run(log, ["/usr/bin/pmset", "displaysleepnow"], ROOT)
    time.sleep(3)
    run(log, ["/usr/bin/caffeinate", "-u", "-t", "3"], ROOT)
    if run(log, [sender, "console"], ROOT).strip() != "awake":
        raise RuntimeError("The Mac did not return to its console session after waking the display")


def native_steps(path, keys, initial_frames=1):
    steps = []
    for key in keys:
        specs = ([{"action": "cursor", "point": [120, 120]},
                  {"action": "button"}, {"action": "button", "down": False}]
                 if key == "MouseLeft" else
                 [{"action": "key", "code": key}, {"action": "key", "code": key, "repeat": True},
                  {"action": "key", "code": key, "down": False}])
        specs[0]["after"] = 20 if steps else initial_frames
        steps.extend(specs)
    path.write_text(json.dumps(steps))
    return path.with_suffix(".record.json")


def proof_key_bindings(tool, opener, game, env, output, log):
    inputs = ("F1", "F2", "MouseLeft", "F1", "F2", "MouseLeft")
    for binding, opens_with in (("F1", "F1"), ("F2", "F2"), ("mouse", "MouseLeft"), ("none", None)):
        work = output / f"key-{binding.lower()}"
        work.mkdir()
        opener.unlink(missing_ok=True)
        (work / "capture.request").write_text("ready")
        script = work / "input.json"
        record = native_steps(script, inputs)
        with process(log, [tool, "run", "--proof-window", work, "--window-interface-proof", script], game,
                     dict(env, THRUM_WP29_KEY=binding)) as game_tool:
            wait_for(record.is_file, "native key sequence through the game window handlers", game_tool)
            marker = (game / "target/.thrum-tools").read_text() + "/"
            expected = [marker for key in inputs if key == opens_with]
            if expected:
                wait_for(lambda: opener.exists() and len(opener.read_text().splitlines()) >= len(expected),
                         f"{opens_with} to open the tools", game_tool, seconds=5)
            time.sleep(0.25)
            opened = opener.read_text().splitlines() if opener.exists() else []
            assert opened == expected, (binding, opened, expected)
            assert len(json.loads(record.read_text())["steps"]) == 3 * len(inputs), record
            (work / "ready.rgba").unlink(missing_ok=True)
            with log.open("a") as sink:
                sink.write(f"binding={binding}, expected presses={opens_with}, observed opens={opened}\n")
            stop_game(game_tool, 0, env)


def smoke_mcp(tool, game, env, output):
    from sdk_mcp import Mcp

    # Exercise the MCP boundary from a shell without THRUM_BACKGROUND or the role.
    journal = output / "mcp-window.jsonl"
    child_env = dict(env, THRUM_WINDOW_REPORT=str(journal))
    for key in ("THRUM_BACKGROUND", "ORCHESTRATE_ROLE", "THRUM_BROWSER"):
        child_env.pop(key, None)
    owned = background_launch.VIRTUAL_ID in child_env
    with (output / "mcp-stderr.log").open("w") as stderr, (output / "mcp.jsonl").open("w") as ledger:
        child = subprocess.Popen([tool, "mcp"], cwd=game, env=child_env, stdout=subprocess.PIPE,
                                 stderr=stderr, stdin=subprocess.PIPE, start_new_session=not owned)
        try:
            mcp = Mcp(child, ledger)
            mcp.request("initialize", {"protocolVersion": "2025-11-25",
                                       "capabilities": {}, "clientInfo": {"name": "wp6", "version": "1"}})
            mcp.request("notifications/initialized", notify=True)
            started = mcp.tool("start", target="mac-metal")
            assert started["status"]["result"]["paused"], started
            receipt = wait_for(lambda: window_event(journal, "settled"),
                               "native MCP window receipt without a parent policy", child, seconds=20)
            pid = receipt["pid"]
            args = subprocess.check_output(["/bin/ps", "-ww", "-o", "command=", "-p", str(pid)],
                                           encoding="utf-8", errors="replace").strip()
            assert "--thrum-dev-session mac-metal" in args, args
            assert mcp.tool("stop")["stopped"]
            (output / "mcp-launch.json").write_text(json.dumps({"pid": pid, "args": args,
                                                                 "receipt": receipt}, indent=2))
            child.stdin.close()
            assert child.wait(timeout=10) == 0
        finally:
            if child.poll() is None:
                (os.kill if owned else os.killpg)(child.pid, signal.SIGTERM)
                child.wait(timeout=10)


def proof(target, output, folder, keys_only, *, smoke=False):
    log = output / "transcript.log"
    driver = folder / "drive-tools.mjs"
    shutil.copyfile(ROOT / "scripts/sdk_tools_page_chrome.mjs", driver)
    tool, revision, env, wasm = installed(folder, log)
    env = background_launch.environment(env)
    env["CARGO_TARGET_DIR"] = str(Path(env["CARGO_TARGET_DIR"]).with_name(f"tools-page-{target}"))
    (output / "revision.txt").write_text(revision + "\n")
    tools_path = [env["PATH"]]
    if wasm:
        tools_path.append(str(Path(wasm).parent))
    env["PATH"] = os.pathsep.join([*tools_path, "/usr/bin", "/bin"])
    game = folder / "crowd"
    run(log, [tool, "new", game, "--template", "top-down"], folder, env)
    for name in ("lib", "rules", "main"):
        shutil.copyfile(FIXTURE / f"{name}.rs.in", game / "src" / f"{name}.rs")
    opener = folder / "opened"
    helper = folder / "opener"
    helper.write_text(
        '#!/bin/sh\nprintf "%s\\n" "$1" >> "$THRUM_OPEN_RECORD"\n'
        'if [ -n "$THRUM_OPEN_CHROME" ] && [ ! -e "$THRUM_CHROME_PID" ]; then\n'
        '    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" \\\n'
        '        --user-data-dir="$THRUM_OPEN_CHROME" --remote-debugging-port=0 \\\n'
        '        --headless=new --no-first-run --no-default-browser-check \\\n'
        '        --window-size=730,710 "$1" < /dev/null > "$THRUM_CHROME_LOG" 2>&1 &\n'
        '    printf "%s\\n" "$!" > "$THRUM_CHROME_PID"\n'
        'fi\n'
    )
    helper.chmod(0o700)
    env.update(THRUM_BROWSER=str(helper), THRUM_OPEN_RECORD=str(opener))
    captures = output / "submitted"
    captures.mkdir(exist_ok=True)
    capture_args = ["--proof-window", captures] if target == "mac-metal" else ["--web"]
    driver_args = []
    launch_env = dict(env)
    chrome_profile = folder / "chrome"
    chrome_pid = folder / "chrome.pid"
    sender = None
    if target == "mac-metal":
        (captures / "fixed-step-nanos").write_text("16666667\n")
        (captures / "capture.request").write_text("settled-window")
        sender = folder / "panel"
        run(log, ["/usr/bin/swiftc", ROOT / "scripts/sdk_tools_page_key.swift", "-o", sender], folder)
        driver_args.extend([str(sender), str(opener)])
        steps = output / "native-input.json"
        input_record = native_steps(steps, ["F1"], initial_frames=30)
        capture_args.extend(("--window-interface-proof", steps))
        launch_env["THRUM_WINDOW_REPORT"] = str(output / "window.jsonl")
        if not smoke:
            launch_env["THRUM_BACKGROUND_CONTROLS"] = "1"
        launch_env.update(
            THRUM_OPEN_CHROME=str(chrome_profile),
            THRUM_CHROME_PID=str(chrome_pid),
            THRUM_CHROME_LOG=str(output / "chrome.log"),
        )
    launch_log = output / "game.log"
    display_hold = nullcontext()
    if target == "mac-metal":
        wake_display(log, sender)
        display_hold = process(launch_log, ["/usr/bin/caffeinate", "-di", "-w", str(os.getpid())],
                               folder, os.environ)
    builds = output / "lease-builds.jsonl"
    builds.unlink(missing_ok=True)
    native = target == "mac-metal"
    if native:
        # Build the game with the window's own command, so its build inside the lease is fresh.
        lease_build.prebuild([tool, "run", *([] if keys_only else capture_args)], game,
                             env if keys_only else launch_env, builds)
    # Lease a display only now: the tool, the game, its template and the key sender are built.
    with background_launch.native_entry(existing=not native), display_hold:
        env, launch_env = background_launch.with_lease(env), background_launch.with_lease(launch_env)
        if native:
            env, launch_env = lease_build.guard(env, builds), lease_build.guard(launch_env, builds)
        marker = game / "target/.thrum-tools"
        if keys_only:
            proof_key_bindings(tool, opener, game, env, output, log)
            return
        with process(launch_log, [tool, "run", *capture_args], game, launch_env) as launched:
            wait_for(marker.is_file, "the loopback tools server", launched)
            url = marker.read_text() + "/"
            if target == "mac-metal":
                pid = game_pid(launched)
                driver_args.append(pid)
                journal = output / "window.jsonl"
                if background_launch.requested(launch_env):
                    placement = wait_for(lambda: window_event(journal, "settled", pid),
                                         "AppKit window visibility", launched)
                    if not placement["visible"]:
                        raise RuntimeError(f"Native SDK tools deferred: window {placement['number']} "
                                           f"fully covered on display {placement['display']}")
                wait_for((captures / "settled-window.json").is_file, "native game submitted its first frame", launched)

                def healthy():
                    try:
                        with urllib.request.urlopen(url + "health", timeout=1) as status:
                            return status.read() == b"Thrum tools ready"
                    except OSError:
                        return False
                wait_for(healthy, "game attached for thrum tools", launched)
            else:
                def web_address():
                    return next((line.split("=", 1)[1] for line in launch_log.read_text().splitlines()
                                 if line.startswith("THRUM_GAME_URL=")), None)
                driver_args.append(wait_for(web_address, "Chrome game URL", launched))
            command = ["node", driver, target, url, output, chrome_profile, *driver_args]
            if smoke:
                command.append("--smoke")
            try:
                if target == "mac-metal":
                    wait_for(input_record.is_file, "native F1 down, held repeat and up", launched)
                    wait_for(opener.is_file, "F1 to open the tools", launched, seconds=10)
                run(log, command, folder)
                if smoke and target == "mac-metal":
                    browser = int(chrome_pid.read_text())
                    launches = []
                    for child in (pid, browser):
                        # ps output with the full environment can contain credentials. Retain
                        # only the launch arguments and the named window-policy inputs.
                        args = subprocess.check_output(["/bin/ps", "-ww", "-o", "command=", "-p", str(child)],
                                                       encoding="utf-8", errors="replace").strip()
                        launches.append({"pid": child, "args": args})
                    (output / "launches.json").write_text(json.dumps(launches, indent=2))
            finally:
                if chrome_pid.exists():
                    try:
                        os.kill(int(chrome_pid.read_text()), signal.SIGTERM)
                    except ProcessLookupError:
                        pass
            opener.unlink(missing_ok=True)
            if smoke:
                default = dict(env)
                default.pop("THRUM_BROWSER")
                assert f"THRUM_TOOLS_URL={url}" in run(log, [tool, "tools"], game, default)
            run(log, [tool, "tools"], game, env)
            assert opener.read_text().splitlines() == [url]
            if smoke and target == "mac-metal":
                source = game / "src/lib.rs"
                with source.open("a") as edit:
                    edit.write("\n// Unattended launch policy reload witness.\n")
                replacement = game_pid(launched, 1)
                resumed = wait_for(lambda: window_event(journal, "first_submission", replacement),
                                   "restarted game submitted on the selected display", launched)
                assert resumed["policy"] == 1 and not resumed["active"] and not resumed["key"], resumed
                args = subprocess.check_output(["/bin/ps", "-ww", "-o", "command=", "-p", str(replacement)],
                                               encoding="utf-8", errors="replace").strip()
                (output / "restart.json").write_text(json.dumps({"pid": replacement, "args": args,
                                                                  "receipt": resumed}, indent=2))
            if launched.poll() is None:
                stop_game(launched, int(smoke and target == "mac-metal"), launch_env)
        if smoke and target == "mac-metal":
            smoke_mcp(tool, game, env, output)
    if native:
        (output / "lease-builds.json").write_text(json.dumps(lease_build.check_lease(builds), indent=2) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=("mac-metal", "chrome-webgpu"))
    parser.add_argument("--key-bindings-only", action="store_true")
    parser.add_argument("--background-smoke", action="store_true")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.key_bindings_only and args.target != "mac-metal":
        parser.error("--key-bindings-only requires mac-metal")
    output = (args.output or EVIDENCE / args.target / time.strftime("%Y%m%d-%H%M%S")).absolute()
    output.mkdir(parents=True, exist_ok=True)
    # The installed tool embeds its temporary Git source URL. Keep that mirror
    # outside the worktree so the no-checkout-path assertion remains meaningful.
    with tempfile.TemporaryDirectory(prefix="thrum-wp29-", dir="/private/tmp") as directory:
        proof(args.target, output, Path(directory), args.key_bindings_only, smoke=args.background_smoke)


if __name__ == "__main__":
    main()
