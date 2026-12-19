#!/usr/bin/env python3
"""Prove the installed multiplayer template and its ticketed Mac and Chrome routes."""
import argparse
from contextlib import ExitStack
import hashlib
import json
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
from urllib.parse import urlencode
from urllib.request import Request, urlopen

import background_launch
import lease_build
from sdk_outside_game import ROOT, capture, capture_matching, installed, key, process, read_json, ready_window, run, wait_for, wake_display, window_process
from t2_writer_probe import package as rgba_to_png

EVIDENCE = ROOT / ".orchestrate/evidence/GAME-SDK/WP5"
NATIVE_START_TIMEOUT = 720


def new_game(tool, log, work, env, *, fresh_resolution=False):
    game = work / "swarm"
    run(log, [tool, "new", game, "--template", "multiplayer"], work, env)
    if not fresh_resolution:
        shutil.copyfile(ROOT / "Cargo.lock", game / "Cargo.lock")
    run(log, [tool, "check"], game, env)
    return game


def portable_tree(log, game, env):
    tree = run(log, ["cargo", "tree", "--locked", "--no-default-features", "-e", "normal"], game, env)
    for needed in ("thrum-transport", "thrum-network"):
        assert needed in tree, tree
    for forbidden in ("thrum-render", "thrum-app", "thrum-asset-gpu", "wgpu", "winit"):
        assert forbidden not in tree, tree
    return tree


def template(tool, log, game, env, output):
    run(log, ["cargo", "build", "--locked"], game, env)
    run(log, ["cargo", "test", "--locked"], game, env)
    run(log, ["cargo", "build", "--locked", "--no-default-features"], game, env)
    (output / "renderer-free-runtime.txt").write_text(portable_tree(log, game, env))


def announced(child, log, prefix, timeout=NATIVE_START_TIMEOUT):
    def read():
        if child.poll() is not None:
            raise RuntimeError(f"game exited with status {child.returncode}: {log}")
        return next((line[len(prefix):] for line in log.read_text().splitlines() if line.startswith(prefix)), None)
    return wait_for(read, prefix, timeout=timeout)


def native_process(stack, log, game, env, trace, command, flag_prefix=""):
    trace.mkdir()
    slots = trace / "slots"
    slots.mkdir()
    witness = trace / "pid.txt"
    child = stack.enter_context(window_process(log, ["/usr/bin/caffeinate", "-di", *command,
        f"--{flag_prefix}proof-window", trace, f"--{flag_prefix}slot-directory", slots,
        f"--{flag_prefix}window-witness", witness], game, env, witness))
    ready_window(log, trace, child)
    return child


def native_window(stack, tool, log, game, env, trace, *action):
    return native_process(stack, log, game, env, trace, [tool, "run", *action])


def browser(stack, url, work, output):
    for name in ('chrome-match-trace.json', 'chrome-defeat.json', 'chrome-in-lobby', 'chrome-in-play', 'start-game'):
        (output / name).unlink(missing_ok=True)
    return stack.enter_context(process(output / "browser-driver.log", ["/usr/bin/caffeinate", "-di", "node",
        ROOT / "scripts/sdk_recording_browser.mjs", "match", url, output, work / "chrome"], ROOT, None))


def ready_browser(url, ticket):
    return url + "?" + urlencode({"join": ticket})


def state_rows(folder, label="trace"):
    rows = (read_json(file) for file in folder.glob(f"{label}.world-*.json"))
    return {row["match"]["commit_tick"]: row for row in rows if row and row.get("match")}


def confirmed(browser_rows, native_a, native_b):
    lookup = [{row["match"]["commit_tick"]: row for row in browser_rows if row.get("match")}, native_a, native_b]
    ticks = set(lookup[0]).intersection(*lookup[1:])
    for tick in sorted(ticks, reverse=True):
        rows = [trace[tick]["match"] for trace in lookup]
        if not rows[0]["scene_type"].endswith("::Arena") or len(rows[0]["roster"]) != 3:
            continue
        for row in rows[1:]:
            assert row["digest"] == rows[0]["digest"], rows
            assert row["roster"] == rows[0]["roster"], rows
        return rows
    raise AssertionError("the three processes did not retain a common confirmed play tick")


def browser_result(child, output, file, label, timeout=60):
    def read():
        value = file()
        if not value and child.poll() is not None:
            raise RuntimeError(f"Chrome driver exited with status {child.returncode}: {output / 'browser-driver.log'}")
        return value
    return wait_for(read, label, timeout=timeout)


def read_browser(child, output):
    return browser_result(child, output, lambda: read_json(output / "chrome-match-trace.json"), "Chrome match trace")


def wait_for_rows(folder, output, child, label, predicate, timeout):
    def matching():
        if child.poll() is not None:
            raise RuntimeError(f"Mac process exited with status {child.returncode} while waiting for {label}")
        rows = state_rows(folder)
        for row in rows.values():
            if predicate(row):
                return True
            # The lobby's refusal lines, read by their opening words.
            for why in ("The match is full.", "This match runs a different version", "This match uses a different network"):
                if any(text.startswith(why) for text in row["ui_text"]):
                    raise RuntimeError(f"{label}: {why}")
        return False
    try:
        return wait_for(matching, label, timeout=timeout)
    finally:
        rows = state_rows(folder)
        (output / (folder.name + "-witness.json")).write_text(json.dumps(rows, indent=2) + "\n")


def first_drawn_wave(rows):
    # Native commit witnesses are read before the next submission. The first
    # Arena endpoint can still carry the previous picture's lobby text.
    for row in rows:
        if row["match"]["scene_type"].endswith("::Arena"):
            for text in row["ui_text"]:
                if text.startswith("Wave "):
                    return int(text.split()[1])
    raise AssertionError("the late joiner did not draw the current wave")


def tap(folder, button):
    key(folder, f"down {button}")
    key(folder, f"up {button}")


def lobby_picture(folder, child, output, label, *text):
    record = capture_matching(folder, child, label,
                              lambda frame: all(value in frame["world"]["ui_text"] for value in text),
                              timeout=45)
    picture = folder / record["picture"]
    shutil.copyfile(picture, output / f"{label}.png")
    shutil.copyfile(picture.with_suffix(".json"), output / f"{label}.json")
    return record


def dev_reads(url, output):
    requests = [
        {"id": 1, "request": "entities", "group": {"by": "component", "name": "Hero"},
         "components": ["Hero"], "limit": 4},
        {"id": 2, "request": "set_resource", "name": "Wave", "field": ["kills"], "value": 999999},
    ]
    answers = {}

    def poll(pending=(), close=False):
        body = json.dumps({"client": "crowd-match-proof", "requests": pending, "close": close})
        request = Request(f"{url}/poll", data=body.encode(), headers={"Origin": url})
        with urlopen(request, timeout=5) as response:
            for event in json.load(response)["events"]:
                if event.get("id") in (1, 2):
                    answers[event["id"]] = event

    poll(requests)

    def ready():
        poll()
        return len(answers) == 2

    try:
        wait_for(ready, "live match dev read and refused edit", timeout=10)
        assert answers[1]["tick"] > 0, answers
        damage = sorted(row["components"]["Hero"]["damage"] for row in answers[1]["result"])
        assert damage == [1, 1, 2], answers
        assert "read-only in a match" in answers[2]["error"], answers
    finally:
        poll(close=True)
        output.write_text(json.dumps(answers, indent=2) + "\n")


def windowed(tool, game, work, env, output, url):
    run(output / "solo.log", ["cargo", "test", "--locked", "--lib", "crowd_", "--", "--nocapture"], game, env)
    # Each window owns its target folder and cooked store, and a cold build may take minutes: build
    # both windows' games before the lease, with the commands the windows run.
    builds = output / "lease-builds.jsonl"
    builds.unlink(missing_ok=True)
    # The peer's game build keeps its own build folder too: with a shared one, the host's build
    # (its own store and target) would leave the peer's game stale, to be rebuilt in the lease.
    peer_target = {"CARGO_TARGET_DIR": str(work / "peer-target"),
                   "CARGO_BUILD_BUILD_DIR": str(work / "peer-target")}
    recording = work / "match.run"
    lease_build.prebuild([tool, "run"], game, dict(env, **peer_target), builds)
    lease_build.prebuild([tool, "run", "--record", recording], game, env, builds)
    with ExitStack() as stack:
        # Lease a display for the windows only. The tool, games, tests and web build come first.
        stack.enter_context(background_launch.native_entry())
        window_env = lease_build.guard(background_launch.with_lease(env), builds)
        host_folder, peer_folder = (work / name for name in ("host-window", "peer-window"))
        host_log = output / "window-host.log"
        host_log.unlink(missing_ok=True)
        wake_display(host_log)
        # Open the second window before starting the host's recording.
        tools_marker = game / "target/.thrum-tools"
        peer_env = dict(window_env, **peer_target)
        peer = native_window(stack, tool, output / "second-mac.log", game, peer_env, peer_folder)
        lobby_picture(peer_folder, peer, output, "fresh-peer-lobby", "Join")
        peer_tools = tools_marker.read_text().strip()
        host = native_window(stack, tool, host_log, game, window_env, host_folder, "--record", recording)
        lobby_picture(host_folder, host, output, "fresh-mac-lobby", "Play alone", "Host", "Join")
        host_tools = tools_marker.read_text().strip()
        assert host_tools != peer_tools
        tap(host_folder, "H")
        announced_ticket = announced(host, host_log, "Match ticket ")
        lobby_picture(host_folder, host, output, "hosting-lobby", "Start", "Seats 1 / 4",
                      "Player 1 / Here", "Copy match ticket")
        tap(host_folder, "Y")
        lobby_picture(host_folder, host, output, "copied-ticket-lobby", "Match ticket copied.")
        ticket = subprocess.check_output(["/usr/bin/pbpaste"], text=True, timeout=5)
        assert ticket == announced_ticket, "the lobby did not copy the host's complete ticket"
        (output / "ticket.txt").write_text(ticket + "\n")
        tap(peer_folder, "J")
        lobby_picture(peer_folder, peer, output, "paste-ticket-lobby", "Paste the host's ticket.")
        key(peer_folder, f"paste serve/{ticket.split('/', 1)[1]}")
        refused = lobby_picture(peer_folder, peer, output, "refused-lobby", "Different rule set.",
                                "Try again", "Back")
        assert refused["world"]["match"]["local_seat"] is None
        tap(peer_folder, "B")
        lobby_picture(peer_folder, peer, output, "recovered-lobby", "Join", "Play alone")
        tap(peer_folder, "J")
        # Both binaries must be ready before starting the game. Building the
        # second window is not time that the first hero can spend in combat.
        tap(host_folder, "F")
        (host_folder / "trace.request").write_text("trace")
        wait_for_rows(host_folder, output, host, "the host to reach the next wave before joining",
                      lambda row: "Wave 2" in row["ui_text"], timeout=30)
        key(peer_folder, f"paste {ticket}")
        (peer_folder / "trace.request").write_text("trace")
        wait_for_rows(peer_folder, output, peer, "second Mac's late join",
                      lambda row: row["match"]["local_seat"] == 1, timeout=NATIVE_START_TIMEOUT)
        (output / "match-config.json").write_text(json.dumps({"upgrade": True, "defeat": True}))
        chrome = browser(stack, ready_browser(url, ticket), work, output)
        browser_result(chrome, output, lambda: (output / "chrome-in-play").is_file(), "Chrome's late join")
        key(host_folder, "down A")
        key(peer_folder, "down D")
        trace = read_browser(chrome, output)
        key(host_folder, "up A")
        key(peer_folder, "up D")
        host_rows, peer_rows = state_rows(host_folder), state_rows(peer_folder)
        match = confirmed(trace, host_rows, peer_rows)
        assert [row["local_seat"] for row in match] == [2, 0, 1]
        assert trace[0]["match"]["scene_type"].endswith("::Arena")
        native_trace = state_rows(peer_folder)
        chrome_late = read_json(output / "chrome-late-join.json")
        for rows in ([chrome_late], (native_trace[tick] for tick in sorted(native_trace))):
            assert first_drawn_wave(rows) >= 2, "the late joiner drew the opening wave"
        before = {hero["seat"]: hero["position"] for hero in trace[0]["match"]["roster"]}
        after = {hero["seat"]: hero["position"] for hero in match[0]["roster"]}
        assert after[0][0] < before[0][0] and after[1][0] > before[1][0] and after[2][1] > before[2][1], (before, after)
        selected = match[0]["commit_tick"]
        compared = [next(row for row in reversed(trace) if row["match"]["commit_tick"] == selected),
                    host_rows[selected], peer_rows[selected]]
        for row in compared:
            assert "Upgrades [0, 0, 1, 0]" in row["ui_text"], row
            assert "Damage [1, 1, 2, 0]" in row["ui_text"], row
            combat = next(line for line in row["ui_text"] if line.startswith("Hits "))
            assert int(combat.split()[4]) > 0, combat
        (output / "common-crowd-state.json").write_text(json.dumps(compared, indent=2) + "\n")
        dev_reads(host_tools, output / "host-dev.json")
        dev_reads(peer_tools, output / "peer-dev.json")
        assert chrome.poll() in (None, 0)
        (output / "window-common.json").write_text(json.dumps(match, indent=2) + "\n")
        (output / "mac-host-trace.json").write_text(json.dumps(host_rows, indent=2) + "\n")
        (output / "mac-peer-trace.json").write_text(json.dumps(peer_rows, indent=2) + "\n")
        capture(host_folder, "native-play", host)
        for file in ("native-play.json", "native-play.png"):
            shutil.copyfile(host_folder / file, output / file)
        chrome_defeat = browser_result(chrome, output, lambda: read_json(output / "chrome-defeat.json"),
                                       "Chrome's defeat screen", timeout=95)
        lobby_picture(host_folder, host, output, "host-defeat", "Defeat", "The last hero fell.")
        lobby_picture(peer_folder, peer, output, "peer-defeat", "Defeat", "The last hero fell.")
        host_ended, peer_ended = state_rows(host_folder), state_rows(peer_folder)
        ended = [[row, host_ended[tick], peer_ended[tick]] for row in chrome_defeat
                 for tick in [row["match"]["commit_tick"]] if tick in host_ended and tick in peer_ended]
        assert ended, "no common committed defeat tick"
        for rows in ended:
            assert all(row["match"]["scene_type"].endswith("::Ended") for row in rows), rows
            assert len({row["match"]["digest"] for row in rows}) == 1, rows
        (output / "common-defeat.json").write_text(json.dumps(ended, indent=2) + "\n")
    selected = match[0]["commit_tick"]
    fixed = work / "native-fixed"
    plan = work / "native-fixed-plan.json"
    plan.write_text(json.dumps({"frames": 5, "cues": {}}))
    # Keep the admitted run even if a later capture or readback fails.
    shutil.copyfile(recording, output / "match.run")
    run(output / "fixed-native.log", [tool, "run", "--mac", "--replay", recording, "--replay-start", str(selected - 2),
              "--capture-fixed", fixed, "--capture-plan", plan], game, env)
    evidence = read_json(fixed / "frames.json")
    assert evidence["mode"] == "fixed" and "Apple M3 Max" in evidence["device"], evidence
    frame = next(index for index, row in enumerate(evidence["world"])
                 if row["commit_tick"] == selected and row["digest"] == match[0]["digest"])
    picture = evidence["pictures"][frame]
    assert picture["tick"] == selected, picture
    shutil.copyfile(fixed / "frames.json", output / "native-fixed.json")
    shutil.copyfile(fixed / picture["file"], output / "native-fixed.png")
    chrome_picture = read_json(output / "chrome-play.json")["record"]
    width, height = (chrome_picture[key] for key in ("width", "height"))
    rgba = (output / "chrome-play.rgba").read_bytes()
    assert len(rgba) == width * height * 4
    rgba_to_png(rgba, output / "chrome-play.png", width, height)
    (output / "picture-ticks.json").write_text(json.dumps({
        "common_tick": selected, "digest": match[0]["digest"],
        "mac_picture_tick": picture["tick"], "chrome_picture_tick": chrome_picture["tick"],
    }, indent=2) + "\n")
    record_lease_builds(builds, output)



def newer_save(data):
    assert data[:8] == b"THRUMSV1"
    version = int.from_bytes(data[8:12], "little") + 1
    header = data[:8] + version.to_bytes(4, "little") + data[12:28]
    digest = 0xcbf29ce484222325
    for byte in header + data[36:]:
        digest = ((digest ^ byte) * 0x100000001b3) & ((1 << 64) - 1)
    return header + digest.to_bytes(8, "little") + data[36:]


def serve(tool, game, work, env, output, url):
    log = output / "serve-build.log"
    (output / "renderer-free-runtime.txt").write_text(portable_tree(log, game, env))
    save = work / "source.save"
    run(log, ["cargo", "test", "--locked", "--lib", "save_fixture_when_requested"], game,
        dict(env, THRUM_MATCH_TEST_SAVE=str(save)))
    wake_display(log)
    builds = output / "lease-builds.jsonl"
    builds.unlink(missing_ok=True)
    guest_binary = work / "mac-guest"
    for name in ("saved", "empty", "newer"):
        root, proof = work / name, output / name
        root.mkdir()
        proof.mkdir(exist_ok=True)
        slots = root / "slots"
        slots.mkdir()
        if name != "empty":
            (slots / "auto.save").write_bytes(save.read_bytes() if name == "saved" else newer_save(save.read_bytes()))
        tracefile = root / "authority.jsonl"
        host_env = env
        with ExitStack() as stack:
            host_log = proof / "windowless-host.log"
            host_log.unlink(missing_ok=True)
            host = stack.enter_context(process(host_log, [tool, "serve", "--port", "0",
                "--slot-directory", slots, "--match-trace", tracefile], game, host_env))
            ticket = announced(host, host_log, "Match ticket ")
            assert {"saved": "holding a valid checkpoint", "empty": "empty slot", "newer": "newer save version"}[name] in host_log.read_text()
            (proof / "match-config.json").write_text(json.dumps({
                "start": "KeyC" if name == "saved" else "KeyF",
                "waitForPeerMs": (NATIVE_START_TIMEOUT + 10) * 1000,
            }))
            chrome = browser(stack, ready_browser(url, ticket), root, proof)
            browser_result(chrome, proof, lambda: (proof / "chrome-in-lobby").is_file(), "Chrome as the first seat")
            peer_folder = root / "peer"
            if name == "saved":
                # Build the Mac peer before its lease; the windowless host was built above.
                lease_build.prebuild([tool, "run", "--join", ticket], game, env, builds)
            stack.enter_context(background_launch.native_entry())
            window_env = lease_build.guard(background_launch.with_lease(env), builds)
            if name == "saved":
                peer = native_window(stack, tool, proof / "mac-peer.log", game, window_env, peer_folder, "--join", ticket)
            else:
                peer = native_process(stack, proof / "mac-peer.log", game, window_env, peer_folder,
                                      [guest_binary, "--thrum-join", ticket], flag_prefix="thrum-")
            (peer_folder / "trace.request").write_text("trace")
            wait_for_rows(peer_folder, proof, peer, "the Mac to join as seat one",
                          lambda row: row["match"]["local_seat"] == 1, timeout=NATIVE_START_TIMEOUT)
            if name == "saved":
                # Preserve the admitted windowed binary before the subsequent
                # `thrum serve` builds replace the same Cargo bin with the
                # renderer-free build. Every case gets a new Mac process.
                shutil.copy2(Path(env["CARGO_TARGET_DIR"]) / "debug" / game.name, guest_binary)
                with guest_binary.open("rb") as binary:
                    digest = hashlib.file_digest(binary, "sha256").hexdigest()
                (output / "mac-guest-sha256.txt").write_text(digest + "\n")
            (proof / "start-game").touch()
            rows = read_browser(chrome, proof)
            assert chrome.poll() in (None, 0)
            assert rows[0]["match"]["local_seat"] == 0
            assert ("Continue" in rows[0]["ui_text"]) == (name == "saved"), rows[0]
            assert ("Wave 3" if name == "saved" else "Wave 1") in rows[1]["ui_text"], rows[1]
            assert any(row["match"]["scene_type"].endswith("::Arena") for row in rows)
            authority = {row["commit_tick"]: {"match": row} for line in tracefile.read_text().splitlines()
                         if line.endswith("}") for row in [json.loads(line)]}
            # Windowless runs have two player seats, not three. Compare all common play tick endpoints.
            native = state_rows(peer_folder)
            agreed = [(row["match"], authority[tick]["match"], native[tick]["match"])
                      for row in rows if row.get("match") and row["match"]["scene_type"].endswith("::Arena")
                      for tick in [row["match"]["commit_tick"]] if tick in authority and tick in native]
            assert agreed
            for states in agreed:
                assert len(states[0]["roster"]) == 2
                assert len({state["digest"] for state in states}) == 1, states
                assert all(state["roster"] == states[0]["roster"] for state in states), states
            (proof / "common.json").write_text(json.dumps(agreed, indent=2) + "\n")
            shutil.copyfile(tracefile, proof / "host-trace.jsonl")
            (proof / "mac-peer-trace.json").write_text(json.dumps(native, indent=2) + "\n")
    record_lease_builds(builds, output)


def record_lease_builds(builds, output):
    """Every leased window's first build was fresh: the games were built before their leases."""
    summary = lease_build.check_lease(builds)
    assert summary["first_builds_in_lease"], "no guarded build ran inside a lease"
    (output / "lease-builds.json").write_text(json.dumps(summary, indent=2) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("template", "windowed", "serve", "live", "all"))
    mode = parser.parse_args().mode
    cases = {"live": ("windowed", "serve"), "all": ("template", "windowed", "serve")}.get(mode, (mode,))
    failures = []
    for case in cases:
        output = EVIDENCE / case
        output.mkdir(parents=True, exist_ok=True)
        (output / "pass.json").unlink(missing_ok=True)
    log = EVIDENCE / cases[0] / "run.log"
    # Windowed and serve lease a display around their Mac windows only.
    with tempfile.TemporaryDirectory(prefix="thrum-wp5-") as work:
        work = Path(work)
        assert not work.resolve().is_relative_to(ROOT), "the game must be outside the engine checkout"
        tool, revision, env, binding = installed(work, log)
        if binding:
            add = Path(env["PATH"]) / "wasm-bindgen"
            add.symlink_to(binding)
        game = new_game(tool, log, work, env, fresh_resolution=mode == "template")
        if "template" in cases:
            template(tool, log, game, env, EVIDENCE / "template")
            passed(revision, "template")
        if mode != "template":
            web_env = dict(env, CARGO_TARGET_DIR=str(work / "web-target"))
            web_log = EVIDENCE / cases[-1] / "web-tool.log"
            web_log.unlink(missing_ok=True)
            with process(web_log, [tool, "run", "--web"], game, web_env) as server:
                url = announced(server, web_log, "THRUM_GAME_URL=")
                for case in (case for case in cases if case != "template"):
                    try:
                        {"windowed": windowed, "serve": serve}[case](tool, game, work, env, EVIDENCE / case, url)
                        passed(revision, case)
                    except (AssertionError, RuntimeError) as error:
                        if mode not in ("all", "live"):
                            raise
                        failures.append(case)
                        import traceback
                        traceback.print_exception(error)
    return int(bool(failures))


def passed(revision, mode):
    output = EVIDENCE / mode
    (output / "pass.json").write_text(json.dumps({"revision": revision, "mode": mode, "pass": True}) + "\n")
    print(f"{mode} passed on {revision}. Evidence under {output.relative_to(ROOT)}")


if __name__ == "__main__":
    # The lock runner can stop the proof while its children run in their own
    # process groups. Unwind the active contexts to stop them as well.
    def terminate(signum, _frame):
        raise SystemExit(128 + signum)

    signal.signal(signal.SIGTERM, terminate)
    sys.exit(main())
