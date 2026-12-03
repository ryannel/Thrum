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


def proof_key_bindings(tool, sender, opener, game, env, output, log):
    for binding, expected in (("F2", ("F2",)), ("none", ())):
        work = output / f"key-{binding.lower()}"
        work.mkdir()
        opener.unlink(missing_ok=True)
        (work / "capture.request").write_text("ready")
        with process(log, [tool, "run", "--proof-window", work], game,
                     dict(env, THRUM_WP29_KEY=binding)) as game_tool:
            pid = game_pid(game_tool)
            run(log, [sender, pid, "activate"], game)
            wait_for((work / "ready.json").is_file, "native game submitted its first frame", game_tool)
            marker = (game / "target/.thrum-tools").read_text() + "/"
            for key in ("F1", "F2"):
                run(log, [sender, pid, key], game)
                time.sleep(0.25)
                opened = opener.read_text().splitlines() if opener.exists() else []
                assert opened == ([marker] if key in expected else []), (binding, key, opened)
            (work / "ready.rgba").unlink(missing_ok=True)
            with log.open("a") as sink:
                sink.write(f"binding={binding}, expected presses={expected}, observed opens={opened}\n")
            os.killpg(game_tool.pid, signal.SIGINT)
            game_tool.wait(timeout=10)


def proof(target, output, folder):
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
        'if [ -n "$THRUM_OPEN_CHROME" ] && [ -f "$THRUM_OPEN_CHROME" ]; then\n'
        '    IFS= read -r port < "$THRUM_OPEN_CHROME"\n'
        '    /usr/bin/curl --fail --silent --max-time 3 -X PUT "http://127.0.0.1:$port/json/new?$1" >/dev/null\n'
        'fi\n'
    )
    helper.chmod(0o700)
    env.update(THRUM_BROWSER=str(helper), THRUM_OPEN_RECORD=str(opener))
    captures = output / "submitted"
    captures.mkdir(exist_ok=True)
    capture_args = ["--proof-window", captures] if target == "mac-metal" else ["--web"]
    driver_args = []
    launch_env = dict(env)
    if target == "mac-metal":
        (captures / "fixed-step-nanos").write_text("16666667\n")
        sender = folder / "post-f1"
        run(log, ["/usr/bin/swiftc", ROOT / "scripts/sdk_tools_page_key.swift", "-o", sender], folder)
        driver_args.extend([str(sender), str(opener)])
        launch_env["THRUM_OPEN_CHROME"] = str(folder / "chrome/DevToolsActivePort")
    launch_log = output / "game.log"
    run(log, ["/usr/bin/caffeinate", "-u", "-t", "3"], ROOT)
    with process(launch_log, ["/usr/bin/caffeinate", "-di", "-w", str(os.getpid())], folder, os.environ):
        marker = game / "target/.thrum-tools"
        if target == "mac-metal":
            proof_key_bindings(tool, sender, opener, game, env, output, log)
            opener.unlink(missing_ok=True)
            # An interrupted launcher can leave its address receipt behind.
            marker.unlink(missing_ok=True)
        with process(launch_log, [tool, "run", *capture_args], game, launch_env) as launched:
            wait_for(marker.is_file, "the loopback tools server", launched)
            url = marker.read_text() + "/"
            if target == "mac-metal":
                pid = game_pid(launched)
                driver_args.append(pid)
                run(log, [sender, pid, "activate"], game)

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
            command = ["node", driver, target, url, output,
                       folder / "chrome", *driver_args]
            run(log, command, folder)
            opener.unlink(missing_ok=True)
            run(log, [tool, "tools"], game, env)
            assert opener.read_text().splitlines() == [url]
            if launched.poll() is None:
                os.killpg(launched.pid, signal.SIGINT)
                launched.wait(timeout=10)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=("mac-metal", "chrome-webgpu"))
    args = parser.parse_args()
    output = EVIDENCE / args.target / time.strftime("%Y%m%d-%H%M%S")
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="thrum-wp29-") as directory:
        proof(args.target, output, Path(directory))


if __name__ == "__main__":
    main()
