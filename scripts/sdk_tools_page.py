#!/usr/bin/env python3
"""Run the 2,000-entity tools-page proof on the Mac or Chrome."""
import argparse
from pathlib import Path
import os
import shutil
import signal
import subprocess
import tempfile
import time
import urllib.request

from sdk_outside_game import ROOT, installed, process, run

EVIDENCE = ROOT / ".orchestrate/evidence/GAME-SDK/WP29"
FIXTURE = ROOT / "tests/fixtures/game-sdk/tools-page"


def wait_for(fn, label, launched=None, seconds=480):
    end = time.monotonic() + seconds
    while time.monotonic() < end and (launched is None or launched.poll() is None):
        result = fn()
        if result:
            return result
        time.sleep(0.15)
    raise RuntimeError(f"Could not observe {label}")


def game_pid(tool):
    def child():
        listing = subprocess.check_output(["/bin/ps", "-axo", "pid=,ppid=,command="], text=True)
        for row in listing.splitlines():
            pid, parent, command = row.split(maxsplit=2)
            if int(parent) == tool.pid and "/game-0" in command:
                return pid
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


def proof_key_bindings(tool, sender, opener, game, env, output, log):
    for binding, opens_with in (("F1", "F1"), ("F2", "F2"), ("mouse", "MouseLeft"), ("none", None)):
        work = output / f"key-{binding.lower()}"
        work.mkdir()
        opener.unlink(missing_ok=True)
        (work / "capture.request").write_text("ready")
        with process(log, [tool, "run", "--proof-window", work], game,
                     dict(env, THRUM_WP29_KEY=binding)) as game_tool:
            pid = game_pid(game_tool)
            run(log, [sender, pid, "prepare"], game)
            wait_for((work / "ready.json").is_file, "native game submitted its first frame", game_tool)
            marker = (game / "target/.thrum-tools").read_text() + "/"
            expected = []
            for key in ("F1", "F2", "MouseLeft", "F1", "F2", "MouseLeft"):
                run(log, [sender, pid, key], game)
                if key == opens_with:
                    expected.append(marker)
                    wait_for(lambda: opener.exists() and len(opener.read_text().splitlines()) >= len(expected),
                             f"{key} to open the tools", game_tool, seconds=5)
                time.sleep(0.25)
                opened = opener.read_text().splitlines() if opener.exists() else []
                assert opened == expected, (binding, key, opened, expected)
            (work / "ready.rgba").unlink(missing_ok=True)
            with log.open("a") as sink:
                sink.write(f"binding={binding}, expected presses={opens_with}, observed opens={opened}\n")
            os.killpg(game_tool.pid, signal.SIGINT)
            game_tool.wait(timeout=10)


def proof(target, output, folder, keys_only):
    log = output / "transcript.log"
    driver = folder / "drive-tools.mjs"
    shutil.copyfile(ROOT / "scripts/sdk_tools_page_chrome.mjs", driver)
    tool, revision, env, wasm = installed(folder, log)
    env["CARGO_TARGET_DIR"] = str(Path(env["CARGO_TARGET_DIR"]).with_name(f"tools-page-{target}"))
    (output / "revision.txt").write_text(revision + "\n")
    env["PATH"] += os.pathsep + os.pathsep.join(
        item for item in (str(Path(wasm).parent), "/usr/bin", "/bin") if item
    )
    game = folder / "crowd"
    run(log, [tool, "new", game, "--template", "top-down"], folder, env)
    for name in ("lib", "rules", "main"):
        shutil.copyfile(FIXTURE / f"{name}.rs.in", game / "src" / f"{name}.rs")
    opener = folder / "opened"
    helper = folder / "opener"
    helper.write_text(
        '#!/bin/sh\nprintf "%s\\n" "$1" >> "$THRUM_OPEN_RECORD"\n'
        'if [ -n "$THRUM_OPEN_CHROME" ]; then\n'
        '    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" \\\n'
        '        --user-data-dir="$THRUM_OPEN_CHROME" --remote-debugging-port=0 \\\n'
        '        --no-first-run --no-default-browser-check --window-position=806,90 \\\n'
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
        sender = folder / "post-f1"
        run(log, ["/usr/bin/swiftc", ROOT / "scripts/sdk_tools_page_key.swift", "-o", sender], folder)
        driver_args.extend([str(sender), str(opener)])
        launch_env.update(
            THRUM_OPEN_CHROME=str(chrome_profile),
            THRUM_CHROME_PID=str(chrome_pid),
            THRUM_CHROME_LOG=str(output / "chrome.log"),
        )
    launch_log = output / "game.log"
    wake_display(log, sender)
    with process(launch_log, ["/usr/bin/caffeinate", "-di", "-w", str(os.getpid())], folder, os.environ):
        marker = game / "target/.thrum-tools"
        if keys_only:
            proof_key_bindings(tool, sender, opener, game, env, output, log)
            return
        with process(launch_log, [tool, "run", *capture_args], game, launch_env) as launched:
            wait_for(marker.is_file, "the loopback tools server", launched)
            url = marker.read_text() + "/"
            if target == "mac-metal":
                pid = game_pid(launched)
                driver_args.append(pid)
                run(log, [sender, pid, "prepare"], game)
                wait_for((captures / "settled-window.json").is_file, "native game submitted its first frame", launched)

                def healthy():
                    try:
                        with urllib.request.urlopen(url + "health", timeout=1) as status:
                            return status.read() == b"Thrum tools ready"
                    except OSError:
                        return False
                wait_for(healthy, "game attached for thrum tools", launched)
                run(log, [tool, "tools"], game, env)
                assert opener.read_text().splitlines() == [url]
                opener.unlink()
            else:
                def web_address():
                    return next((line.split("=", 1)[1] for line in launch_log.read_text().splitlines()
                                 if line.startswith("THRUM_GAME_URL=")), None)
                driver_args.append(wait_for(web_address, "Chrome game URL", launched))
            command = ["node", driver, target, url, output, chrome_profile, *driver_args]
            try:
                if target == "mac-metal":
                    run(log, [sender, pid, "F1"], game)
                    wait_for(opener.is_file, "F1 to open the tools", launched, seconds=5)
                run(log, command, folder)
            finally:
                if chrome_pid.exists():
                    try:
                        os.kill(int(chrome_pid.read_text()), signal.SIGTERM)
                    except ProcessLookupError:
                        pass
            opener.unlink(missing_ok=True)
            run(log, [tool, "tools"], game, env)
            assert opener.read_text().splitlines() == [url]
            if launched.poll() is None:
                os.killpg(launched.pid, signal.SIGINT)
                launched.wait(timeout=10)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=("mac-metal", "chrome-webgpu"))
    parser.add_argument("--key-bindings-only", action="store_true")
    args = parser.parse_args()
    if args.key_bindings_only and args.target != "mac-metal":
        parser.error("--key-bindings-only requires mac-metal")
    output = EVIDENCE / args.target / time.strftime("%Y%m%d-%H%M%S")
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="thrum-wp29-") as directory:
        proof(args.target, output, Path(directory), args.key_bindings_only)


if __name__ == "__main__":
    main()
