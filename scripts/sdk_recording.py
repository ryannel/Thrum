#!/usr/bin/env python3
"""Prove SDK recording and storage with the installed command outside the source checkout."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile

from sdk_mcp import Mcp, position
from sdk_outside_game import ROOT, installed, process, run, wait_for

EVIDENCE = ROOT / ".orchestrate/evidence/GAME-SDK/WP13"
FIXTURES = ROOT / "tests/fixtures/game-sdk"
PROTOCOL = "2025-11-25"


def write(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def new_one_file(tool, log, work, env, name, source):
    game = work / name
    run(log, [tool, "new", game, "--template", "2d"], work, env)
    # Seed dependency resolution from the candidate's lock, including the
    # wasm-bindgen version used by this project's installed browser tool.
    shutil.copyfile(ROOT / "Cargo.lock", game / "Cargo.lock")
    for path in (game / "src").glob("*.rs"):
        path.unlink()
    shutil.rmtree(game / "assets", ignore_errors=True)
    (game / "src/main.rs").write_text(source)
    return game


def endpoint(run_file):
    tag, header, *ticks = run_file.read_text().splitlines()
    assert tag == "THRUM RUN 1" and ticks
    return json.loads(header), [json.loads(tick) for tick in ticks]


def cargo_test(log, game, env, run_file, trace, expected=None, dev=False, refuse=False):
    flags = ["--features", "thrum/dev"] if dev else []
    expected = expected or {}
    x, y = expected.get("pose", (0, 0))
    run(log, ["cargo", "test", "--locked", "--bin", game.name, *flags, "replay_the_retained_run",
              "--", "--nocapture"], game,
        dict(env, THRUM_PROOF_RUN=str(run_file), THRUM_PROOF_TRACE=str(trace),
             THRUM_PROOF_X=str(x), THRUM_PROOF_Y=str(y), THRUM_PROOF_SPEED=str(expected.get("speed", 0)),
             THRUM_EXPECT_DEV_REFUSAL="yes" if refuse else "no"))


def chrome(tool, log, work, env, game, output, *options):
    log = output / "web-tool.log"
    begin = log.stat().st_size if log.exists() else 0
    with process(log, [tool, "run", "--web", *options], game, env) as server:
        def address():
            if server.poll() is not None:
                raise RuntimeError(f"server exited with {server.returncode}: {log}")
            with log.open("rb") as source:
                source.seek(begin)
                for line in source:
                    if line.startswith(b"THRUM_GAME_URL=http://127.0.0.1:") and line.endswith(b"\n"):
                        return line.decode().strip().split("=", 1)[1]
            return None
        url = wait_for(address, "tool's loopback URL", timeout=480)
        run(log, ["/usr/bin/caffeinate", "-u", "-t", "3"], ROOT)
        run(log, ["/usr/bin/caffeinate", "-di", "node", ROOT / "scripts/sdk_recording_browser.mjs",
                  "replay" if options else "storage", url, output, work / "chrome"], ROOT)


def mac_to_chrome(tool, log, work, env, output):
    design = (ROOT / "docs/plans/GAME-SDK/DESIGN.md").read_text()
    source = design.split("### A. A first 2D game", 1)[1].split("```rust\n", 1)[1].split("```", 1)[0]
    game = new_one_file(tool, log, work, env, "wp13-rockfall", source + r'''
#[test]
fn replay_the_retained_run() -> Result {
    use std::{env, fs};
    let game = game().play_recording(env::var("THRUM_PROOF_RUN").unwrap())?;
    let at = game.get::<Transform2d>(game.character(Player::FIRST)?)?.position;
    let coordinate = |key| env::var(key).unwrap().parse::<f32>().unwrap();
    let (x, y) = (coordinate("THRUM_PROOF_X"), coordinate("THRUM_PROOF_Y"));
    assert_eq!(at, vec2(x, y));
    fs::write(env::var("THRUM_PROOF_TRACE").unwrap(), format!(
        "{{\"commit_tick\":{},\"pose\":[{},{}],\"digest\":\"{:016x}\"}}",
        game.committed_tick(), f64::from(x), f64::from(y), game.digest(),
    )).unwrap();
    Ok(())
}
''')
    run_file = output / "example-a.run"
    plan = work / "steer.json"
    write(plan, {"frames": 15, "cues": {"1": [{"key": ["D", True]}], "9": [{"key": ["D", False]}]}})
    frames = work / "frames"
    native_command = [tool, "run", "--mac", "--record", run_file,
                      "--capture-fixed", frames, "--capture-plan", plan]
    if orchestrate := os.environ.get("ORCHESTRATE_SCRIPT"):
        native_command[:0] = [
            sys.executable, orchestrate, "lock", "--worktree", ROOT, "gpu", "--",
            sys.executable, "-c", "import os, sys; os.chdir(sys.argv[1]); os.execv(sys.argv[2], sys.argv[2:])",
            game,
        ]
    run(log, native_command, game, env)
    native = json.loads((frames / "frames.json").read_text())
    assert "Apple M3 Max" in native["device"], native["device"]
    trace = native["world"]
    last = trace[-1]
    assert last["pose"][0] > trace[0]["pose"][0], trace
    _, ticks = endpoint(run_file)
    assert (last["commit_tick"], last["digest"]) == (ticks[-1]["tick"], f'{ticks[-1]["digest"]:016x}')
    write(output / "mac-end.json", last)
    write(output / "mac-trace.json", {"device": native["device"], "world": trace})
    cargo_test(log, game, env, run_file, output / "test-trace.json", expected=last)
    tested = json.loads((output / "test-trace.json").read_text())
    for name in ("commit_tick", "pose", "digest"):
        assert tested[name] == last[name], (tested, last)
    chrome(tool, log, work, env, game, output, "--replay", run_file)


def dev_link(tool, log, work, env, output):
    game = work / "wp13-dev"
    run(log, [tool, "new", game, "--template", "2d"], work, env)
    (game / "src/lib.rs").write_text((FIXTURES / "mcp/lib.rs.in").read_text())
    rules = (FIXTURES / "mcp/rules.rs.in").read_text()
    (game / "src/rules.rs").write_text(rules + '''
impl Clock {
    #[cfg(test)]
    pub(crate) fn observed(&self) -> (u32, Num) { (self.marked, self.speed) }
}
''')
    with (game / "src/main.rs").open("a") as sink:
        sink.write(r'''
#[test]
fn replay_the_retained_run() -> thrum::Result {
    use std::{env, fs};
    let path = env::var("THRUM_PROOF_RUN").unwrap();
    let result = wp13_dev::game().play_recording(path);
    let trace = env::var("THRUM_PROOF_TRACE").unwrap();
    if env::var("THRUM_EXPECT_DEV_REFUSAL").unwrap() == "yes" {
        let Err(error) = result else { panic!("plain build accepted a dev edit") };
        assert!(error.to_string().contains("requires a build with dev enabled"), "{error}");
        fs::write(trace, error.to_string()).unwrap();
    } else {
        let game = result?;
        use thrum::prelude::*;
        let at = game.get::<Transform2d>(game.character(Player::FIRST)?)?.position;
        let (marked, speed) = wp13_dev::__recording_readback(&game)?;
        let expected = |key| env::var(key).unwrap().parse::<f32>().unwrap();
        let (x, y) = (expected("THRUM_PROOF_X"), expected("THRUM_PROOF_Y"));
        let wanted_speed = expected("THRUM_PROOF_SPEED");
        assert_eq!(at, vec2(x, y));
        assert_eq!(speed, num(wanted_speed));
        fs::write(trace, format!(
            "{{\"commit_tick\":{},\"pose\":[{},{}],\"digest\":\"{:016x}\",\"marked\":{},\"speed\":{}}}",
            game.committed_tick(), f64::from(x), f64::from(y), game.digest(), marked, f64::from(wanted_speed),
        )).unwrap();
    }
    Ok(())
}
''')
    with (game / "src/lib.rs").open("a") as sink:
        sink.write('''
pub fn __recording_readback(game: &thrum::TestGame) -> thrum::Result<(u32, Num)> {
    Ok(game.resource::<rules::Clock>()?.observed())
}
''')
    # The binary's test sees the normal library build, not a cfg(test) library.
    path = game / "src/rules.rs"
    path.write_text(path.read_text().replace("    #[cfg(test)]\n", ""))
    run_file = output / "mcp.run"
    with (output / "mcp-stderr.log").open("w") as stderr, (output / "mcp-trace.jsonl").open("w") as transcript:
        child = subprocess.Popen([tool, "mcp"], cwd=game, env=env, stdin=subprocess.PIPE,
                                 stdout=subprocess.PIPE, stderr=stderr, start_new_session=True)
        try:
            mcp = Mcp(child, transcript)
            mcp.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                       "clientInfo": {"name": "wp13", "version": "1"}})
            mcp.request("notifications/initialized", notify=True)
            mcp.tool("start", target="offscreen", record=str(run_file))
            ship = mcp.tool("entities", group={"by": "component", "name": "Transform2d"},
                            components=["Transform2d"], limit=1)["result"][0]["entity"]
            original = mcp.tool("status")
            original_marked = mcp.tool("resource", name="Clock")["result"]["marked"]
            edit = mcp.tool("edit", operation="component", entity=ship, name="Transform2d",
                            field=["position", "x"], value=-7)
            edited_status = mcp.tool("status")
            assert edit["tick"] == original["tick"] + 1 == edited_status["tick"]
            assert original["result"]["game_tick"] == edited_status["result"]["game_tick"]
            assert edited_status["result"]["paused"]
            settings = mcp.tool("settings", operation="list")["result"]["controls"]
            key, = [control["key"] for control in settings if control.get("label") == "Ship speed"]
            setting = mcp.tool("settings", operation="set", key=key, value=1.5)
            assert setting["tick"] == edit["tick"] + 1
            counters = mcp.tool("resource", name="Clock")["result"]
            status = mcp.tool("status")
            pos = position(mcp.tool("entity", entity=ship, components=["Transform2d"]))
            expected = {"commit_tick": status["tick"], "digest": status["result"]["digest"],
                        "pose": pos, "marked": counters["marked"], "speed": counters["speed"]}
            picture, png = mcp.tool("picture")
            assert picture["result"]["newer_tick"] == status["tick"]
            (output / "edited-metal.png").write_bytes(png)
            assert expected["pose"] == [-7, -6] and expected["speed"] == 1.5
            assert expected["marked"] == original_marked + 2, expected
            mcp.tool("stop")
            child.stdin.close()
            assert child.wait(timeout=10) == 0
        finally:
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGTERM)
                child.wait(timeout=10)
    _, ticks = endpoint(run_file)
    assert ticks[edit["tick"] - 1]["input"]["edit"]["Component"]["value"] == -7
    assert len(ticks[setting["tick"] - 1]["input"]["settings"]) == 1
    assert ticks[-1]["tick"] == expected["commit_tick"]
    write(output / "mcp-end.json", expected)
    cargo_test(log, game, env, run_file, output / "mcp-test.json", expected=expected, dev=True)
    actual = json.loads((output / "mcp-test.json").read_text())
    assert actual == expected, (actual, expected)
    cargo_test(log, game, env, run_file, output / "plain-refusal.txt", refuse=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=["mac-to-chrome", "dev-link", "chrome-storage"])
    case = parser.parse_args().case
    output = EVIDENCE / case
    output.mkdir(parents=True, exist_ok=True)
    log = output / "build.log"
    root = Path("/private/tmp")
    with tempfile.TemporaryDirectory(prefix="thrum-wp13-", dir=root) as work:
        work = Path(work)
        tool, revision, env, wasm = installed(work, log)
        # A rule probe links the Cargo artifacts from its own game after Cargo
        # releases its lock. Keep another case from replacing those artifacts.
        case_build = Path(env["CARGO_TARGET_DIR"]).parent / case
        env["CARGO_TARGET_DIR"] = str(case_build / "target")
        env["CARGO_BUILD_BUILD_DIR"] = str(case_build / "intermediates")
        (output / "revision.txt").write_text(revision + "\n")
        env["THRUM_SAVE_DIR"] = str(work / "native-slots")
        if wasm:
            (work / "path/wasm-bindgen").symlink_to(wasm)
        if case == "mac-to-chrome":
            mac_to_chrome(tool, log, work, env, output)
        elif case == "dev-link":
            dev_link(tool, log, work, env, output)
        else:
            game = new_one_file(tool, log, work, env, "wp13-storage",
                                (FIXTURES / "wp13/storage.rs.in").read_text())
            chrome(tool, log, work, env, game, output)
        hashes = {path.name: sha256(path.read_bytes()).hexdigest() for path in output.iterdir()
                  if path.is_file() and path.suffix not in (".log", ".txt")
                  and path.name != "sha256.json"}
        write(output / "sha256.json", hashes)
    print(f"{case} passed at {revision}: {output}")


if __name__ == "__main__":
    main()
