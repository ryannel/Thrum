#!/usr/bin/env python3
"""Prove the installed SDK from an isolated game and a Git copy of the candidate."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time
import tomllib

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / ".orchestrate" / "evidence" / "GAME-SDK" / "WP23"


def run(log, command, folder, env=None, expect=0):
    command = list(map(str, command))
    start = time.monotonic()
    with log.open("a") as sink:
        sink.write(f"\n$ {subprocess.list2cmdline(command)}\n")
        sink.flush()
        result = subprocess.run(command, cwd=folder, env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True)
        sink.write(result.stdout)
        sink.write(f"exit {result.returncode} after {time.monotonic() - start:.3f}s\n")
    if result.returncode != expect:
        raise RuntimeError(f"exit {result.returncode}, expected {expect}: {command}; see {log}")
    return result.stdout


def snapshot(folder):
    return {path.relative_to(folder).as_posix(): hashlib.sha256(path.read_bytes()).hexdigest()
            for path in folder.rglob("*") if path.is_file()}


@contextmanager
def process(log, command, folder, env):
    command = list(map(str, command))
    with log.open("a") as stream:
        stream.write(f"\n$ {subprocess.list2cmdline(command)}\n")
        stream.flush()
        process = subprocess.Popen(command, cwd=folder, env=env, stdout=stream,
                                   stderr=subprocess.STDOUT, start_new_session=True)
        try:
            yield process
        finally:
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGTERM)
                process.wait(timeout=10)


def isolated_path(folder):
    directory = folder / "path"
    directory.mkdir()
    rustc = Path(subprocess.check_output(
        ["rustup", "which", "--toolchain", "stable", "rustc"], text=True).strip())
    for name in ("cargo", "cargo-clippy", "clippy-driver", "rustc", "rustdoc"):
        (directory / name).symlink_to(rustc.parent / name)
    for name in ("git", "cc", "c++", "clang", "clang++", "ar", "ranlib", "xcrun", "xcode-select",
                 "install_name_tool", "strip", "ld", "sh", "make", "cmake", "pkg-config"):
        program = shutil.which(name)
        if program:
            (directory / name).symlink_to(program)
    env = dict(os.environ, PATH=str(directory), RUSTC=str(rustc),
               CARGO_PROFILE_DEV_DEBUG="0", CARGO_INCREMENTAL="0")
    env.update(CC="/usr/bin/clang", CXX="/usr/bin/clang++", RUSTC_WRAPPER="", CARGO_PROFILE_DEV_STRIP="none")
    for key in ("CARGO_BUILD_BUILD_DIR", "THRUM_SDK_STORE", "THRUM_SDK_CATALOG_JSON",
                "THRUM_CHECKED_RULES_DIGEST", "THRUM_SDK_CONTENT_JSON"):
        env.pop(key, None)
    if shutil.which("python3", path=env["PATH"]):
        raise RuntimeError("Python leaked into the isolated PATH")
    return env


def installed(folder, log):
    revision = run(log, ["git", "rev-parse", "HEAD"], ROOT).strip()
    # Keep one Git source URL per candidate so all four outside-game checks
    # can reuse Cargo's fetched sources. Each installs into an empty prefix.
    identity = hashlib.sha256(os.fsencode(ROOT)).hexdigest()[:10]
    cache = Path("/private/tmp") / f"thrum-wp23-{os.getuid()}-{identity}"
    cache.mkdir(mode=0o700, exist_ok=True)
    mirror = cache / f"{revision}.git"
    if not mirror.is_dir():
        staged = cache / f"{revision}.{os.getpid()}.git"
        run(log, ["git", "clone", "--bare", "--shared", ROOT, staged], folder)
        try:
            staged.rename(mirror)
        except FileExistsError:
            shutil.rmtree(staged)
    source = mirror.as_uri()
    home = folder / "installed"
    home.mkdir()
    env = isolated_path(folder)
    env["THRUM_SOURCE_URL"] = source
    env["CARGO_TARGET_DIR"] = str(cache / "tool-build")
    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    # Remap diagnostic paths emitted by rustc and native dependencies, without
    # replacing the declared Git source in the manifest the tool writes.
    env["CARGO_ENCODED_RUSTFLAGS"] = "".join([
        f"--remap-path-prefix={ROOT}=thrum-source",
        f"--remap-path-prefix={cargo_home / 'git' / 'checkouts'}=git-source",
    ])
    run(log, ["cargo", "install", "--locked", "--debug", "--git", source,
              "--rev", revision, "thrum-cli", "--root", home], folder, env)
    tool = home / "bin/thrum"
    identity = run(log, [tool, "--version"], folder, env)
    assert revision in identity
    payload = tool.read_bytes()
    for forbidden in [ROOT, cargo_home / "git" / "checkouts"]:
        if os.fsencode(forbidden) in payload:
            at = payload.index(os.fsencode(forbidden))
            raise AssertionError(f"installed tool embeds build checkout: {payload[at:at + 180]!r}")
    with log.open("a") as sink:
        sink.write(f"Python absent from PATH={env['PATH']}\n")
        sink.write(f"No engine checkout path in installed binary, SHA-256={hashlib.sha256(payload).hexdigest()}\n")
    env.pop("CARGO_ENCODED_RUSTFLAGS", None)
    outside_builds = ROOT / "target" / "sdk-outside-games"
    env["CARGO_TARGET_DIR"] = str(outside_builds / log.stem)
    env["CARGO_BUILD_BUILD_DIR"] = str(outside_builds / "intermediates")
    wasm_bindgen = shutil.which("wasm-bindgen")
    return tool, revision, env, wasm_bindgen


def make_default(folder, tool, log, env):
    for name, template in (("first", "2d"), ("second", "platformer")):
        run(log, [tool, "new", name, "--template", template], folder, env)


def prove_new(folder, log):
    tool, revision, env, _ = installed(folder, log)
    make_default(folder, tool, log, env)
    for name in ("first", "second"):
        game = folder / name
        manifest = (game / "Cargo.toml").read_text()
        assert list(tomllib.loads(manifest)["dependencies"]) == ["thrum"]
        (EVIDENCE / f"{name}-manifest.toml").write_text(manifest)
        run(log, [tool, "check"], game, env)
        run(log, ["cargo", "test"], game, env)
        metadata = run(log, ["cargo", "metadata", "--locked", "--format-version", "1"],
                       game, env)
        data = json.loads(next(line for line in metadata.splitlines() if line.startswith('{"packages":')))
        upstream = {
            package["name"]: package["source"]
            for package in data["packages"]
            if package["name"] != name and
            (package["name"].startswith("thrum") or package["name"].startswith("wgpu-")
             and package["name"] in ("wgpu-core", "wgpu-hal"))
        }
        assert "thrum" in upstream and len(upstream) > 5
        assert all(source and source.startswith("git+") and source.endswith("#" + revision)
                   for source in upstream.values()), upstream
        (EVIDENCE / f"{name}-sources.json").write_text(json.dumps(upstream, indent=2) + "\n")
    before = snapshot(folder / "first")
    run(log, [tool, "new", "first"], folder, env, expect=1)
    assert snapshot(folder / "first") == before
    refusal = run(log, [tool, "new", "unknown", "--template", "missing"], folder, env, expect=1)
    assert "2d, platformer" in refusal and not (folder / "unknown").exists()


def wait_for(predicate, description, timeout=120):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = predicate()
        if value is not None and value is not False:
            return value
        time.sleep(0.06)
    raise RuntimeError(f"timed out waiting for {description}")


def atomic_write(path, data):
    temporary = path.with_suffix(path.suffix + ".saving")
    temporary.write_bytes(data)
    temporary.replace(path)


def edit(path, old, new):
    source = path.read_text()
    assert old in source, (path, old)
    atomic_write(path, source.replace(old, new).encode())


def read_json(path):
    try:
        return json.loads(path.read_text())
    except (OSError, ValueError):
        return None


def pixel_count(pixels, included):
    return sum(included(r, g, b) for r, g, b in zip(pixels[::4], pixels[1::4], pixels[2::4]))


def capture(folder, label, player):
    request = folder / "capture.request"
    atomic_write(request, label.encode())
    document = wait_for(lambda: read_json(folder / f"{label}.json") if player.poll() is None
                        else (_ for _ in ()).throw(RuntimeError(f"window exited {player.returncode}")),
                        f"submitted {label}", timeout=40)
    pixels = (folder / f"{label}.rgba").read_bytes()
    world = read_json(folder / f"{label}.world-{document['tick']}.json")
    assert world and world["commit_tick"] == document["tick"], (world, document)
    for temporary in folder.glob(f"{label}.world-*.json"):
        temporary.unlink()
    assert "Apple M3 Max" in document["adapter"], document
    width, height = document["capture_extent"]
    assert len(pixels) == width * height * 4
    png = folder / f"{label}.png"
    subprocess.run(["ffmpeg", "-v", "error", "-f", "rawvideo", "-pixel_format", "rgba",
                    "-video_size", f"{width}x{height}", "-i", "-", "-frames:v", "1", png],
                   input=pixels, check=True)
    (folder / f"{label}.rgba").unlink()
    document.update(world=world, rgba_sha256=hashlib.sha256(pixels).hexdigest(),
                    rgba_magenta=pixel_count(pixels, lambda r, g, b: r > 165 and g < 95 and b > 165),
                    rgba_cyan=pixel_count(pixels, lambda r, g, b: r < 115 and g > 170 and b > 130),
                    picture=png.name)
    (folder / f"{label}.json").write_text(json.dumps(document, indent=2) + "\n")
    return document


def key(folder, action):
    path = folder / "input.request"
    atomic_write(path, action.encode())
    wait_for(lambda: not path.exists(), "cued window key", timeout=10)


def current_pid(witness):
    try:
        return int(witness.read_text().split()[1])
    except (OSError, ValueError, IndexError):
        return None


def mac_window(log, tool, env, game, folder, *args):
    witness = folder / "pid.txt"
    return process(log, ["/usr/bin/caffeinate", "-d", "-i", tool, "run", *args,
                         "--proof-window", folder, "--window-witness", witness], game, env)


def ready_window(log, folder, player, activator, previous=None):
    pid_file = folder / "pid.txt"
    def ready():
        if player.poll() is not None:
            raise RuntimeError(f"CLI left before entering its window, see {log}")
        pid = current_pid(pid_file)
        return pid if pid is not None and pid != previous else None
    pid = wait_for(ready, "native process", timeout=420)
    run(log, [activator, str(pid)], ROOT)
    return pid


def capture_matching(folder, player, label, suitable):
    serial = 0

    def next_picture():
        nonlocal serial
        name = f"{label}-{serial}" if serial else label
        serial += 1
        frame = capture(folder, name, player)
        return frame if suitable(frame) else None

    return wait_for(next_picture, label, timeout=15)


def steering(folder, player, label, suitable=lambda _: True):
    before = capture_matching(folder, player, label + "-before", suitable)
    key(folder, "down D")
    walked = wait_for(
        lambda: _steering_capture(folder, player, label, before["world"]["pose"][0]),
        "native steering", timeout=12
    )
    key(folder, "up D")
    return before, walked


def _steering_capture(folder, player, label, start):
    counter = sum(1 for path in folder.glob(label + "-steer-*.png"))
    after = capture(folder, f"{label}-steer-{counter}", player)
    pose = after["world"]["pose"]
    return after if pose is not None and pose[0] > start + 0.1 else None


def wake(log, folder):
    run(log, ["/usr/bin/caffeinate", "-u", "-t", "3"], ROOT)
    tool = folder / "activate"
    run(log, ["/usr/bin/swiftc", ROOT / "scripts" / "game_sdk_window.swift", "-o", tool], ROOT)
    return tool


def prove_mac(folder, log):
    tool, _, env, _ = installed(folder, log)
    make_default(folder, tool, log, env)
    for name in ("first", "second"):
        run(log, [tool, "check"], folder / name, env)
    activator = wake(log, folder)
    game = folder / "first"
    native = EVIDENCE / "native"
    native.mkdir(exist_ok=True)
    ship = game / "assets/ship/ship.png"
    replacement = folder / "ship.png"
    run(log, ["ffmpeg", "-v", "error", "-i", ship, "-vf",
              "lutrgb=r=255:g=0:b=255", "-frames:v", "1", replacement], ROOT)
    for args, name in [(("--mac",), "explicit"), ((), "default")]:
        captures = native / name
        captures.mkdir(exist_ok=True)
        for previous in captures.iterdir():
            previous.unlink()
        with mac_window(log, tool, env, game, captures, *args) as window:
            pid = ready_window(log, captures, window, activator)
            before, after = steering(captures, window, name, lambda frame: frame["rgba_cyan"] > 10)
            assert after["tick"] > before["tick"] and before["rgba_magenta"] == 0
            if name == "default":
                atomic_write(ship, replacement.read_bytes())
                hot = wait_for(lambda: _magenta_capture(captures, window), "the recooked ship")
                assert current_pid(captures / "pid.txt") == pid and hot["tick"] > after["tick"]
                rules = game / "src/rules.rs"
                edit(rules, "SHIP_START_Y: i32 = -6", "SHIP_START_Y: i32 = -3")
                pid = ready_window(log, captures, window, activator, previous=pid)
                after_rule = capture_matching(captures, window, "after-rule-edit",
                                              lambda frame: frame["rgba_magenta"] > 10)
                assert after_rule["world"]["pose"][1] == -3 and after_rule["world"]["scene"] == before["world"]["scene"]
                edit(rules, "at.position.x =", "let _forbidden = 2.0_f32 * 8.0;\n    at.position.x =")
                wait_for(lambda: "float_arithmetic" in log.read_text(), "portable-rule refusal")
                invalid = capture_matching(captures, window, "after-refused-rule",
                                           lambda frame: frame["rgba_magenta"] > 10)
                assert current_pid(captures / "pid.txt") == pid and invalid["world"]["pose"][1] == -3
                assert "src/rules.rs:" in log.read_text()
                edit(rules, "let _forbidden = 2.0_f32 * 8.0;\n    ", "")
    image = native / "offscreen.png"
    witness = native / "offscreen.json"
    run(log, [tool, "shot", image, "--shot-witness", witness, "--shot-size", "480x270"], game, env)
    shot = read_json(witness)
    assert shot["source"] == "Sdr" and "Apple M3 Max" in shot["device"]
    pixels = subprocess.check_output(["ffmpeg", "-v", "error", "-i", image,
                                      "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
    assert pixels == witness.with_suffix(".rgba").read_bytes()
    witness.with_suffix(".rgba").unlink()
    shot["rgba_sha256"] = hashlib.sha256(pixels).hexdigest()
    witness.write_text(json.dumps(shot, indent=2) + "\n")
    level = native / "named-level"
    level.mkdir(exist_ok=True)
    for previous in level.iterdir():
        previous.unlink()
    with mac_window(log, tool, env, folder / "second", level, "--scene", 'Level(def: "foundry")') as window:
        ready_window(log, level, window, activator)
        assert capture(level, "foundry", window)["world"]["scene_references"] == ["foundry"]


def _magenta_capture(folder, player):
    counter = sum(1 for path in folder.glob("hot-sheet-*.png"))
    candidate = capture(folder, f"hot-sheet-{counter}", player)
    return candidate if candidate["rgba_magenta"] > 10 else None


def add_reward(game):
    fixture = ROOT / "tests" / "fixtures" / "game-sdk" / "outside-restart.rs.in"
    edit(game / "src/lib.rs", ".add(rules::prefabs)", ".add(rules::prefabs)\n        .add(rules::register_reward)")
    rules = game / "src/rules.rs"
    edit(rules, "scene.on_enter(build_level);", """scene.resource(FirstRun::default());
    scene.on_enter((seed_restart, build_level));
    scene.rules(go_to_reward);""")
    with rules.open("a") as source:
        source.write(fixture.read_text())


def proof_fields(before, after):
    old = before["world"]["restart_proof"]
    new = after["world"]["restart_proof"]
    assert old["value"] == new["value"], (old, new)
    for expected in ["course: Id(", "Heal", 'Prefab("return coin")', "former_entity: Entity(", "former_piece: LevelPiece(", "former_bot: Player"]:
        assert expected in new["value"], new["value"]
    assert old["seated"][0] == new["seated"][0] and new["seated"][0]["status"] == "Here"
    assert len(new["seated"]) == 2 and new["seated"][1]["status"] == "Bot"
    assert len(new["alive"]) == 1 and len(new["pieces"]) == 1
    assert after["world"]["pose"][1] == 3, after
    assert after["world"]["scene_references"] == ["rooftops"]
    assert after["tick"] >= 1


def prove_restart(folder, log):
    tool, _, env, _ = installed(folder, log)
    make_default(folder, tool, log, env)
    game = folder / "second"
    add_reward(game)
    run(log, [tool, "check"], game, env)
    activator = wake(log, folder)
    captures = EVIDENCE / "restart"
    captures.mkdir(exist_ok=True)
    for previous in captures.iterdir():
        previous.unlink()
    rules = game / "src/rules.rs"
    with mac_window(log, tool, env, game, captures) as window:
        pid = ready_window(log, captures, window, activator)
        initial = capture(captures, "launch-default", window)
        assert initial["world"]["scene_references"] == ["rooftops", "foundry"]
        enter_reward(captures, window, "Reward")
        before = capture(captures, "before-constant", window)
        edit(rules, "RESTART_SPEED: i32 = 6", "RESTART_SPEED: i32 = 9")
        pid = ready_window(log, captures, window, activator, previous=pid)
        after = capture(captures, "after-constant", window)
        proof_fields(before, after)
        def rename_record():
            (game / "assets/content/levels/rooftops.ron").rename(game / "assets/content/levels/newroofs.ron")
            edit(rules, '"rooftops"', '"newroofs"')
        changes = [
            ("enum", lambda: edit(rules, "    Heal,", "    Inserted,\n    Heal,"), "its fields changed", "rooftops"),
            ("record", rename_record, "record named by field course is gone", "newroofs"),
            ("prefab", lambda: (edit(rules, "RETURN_COIN", "RENAMED_COIN"), edit(rules, '"return coin"', '"other coin"')),
             "prefab named by field prefab is gone", "newroofs"),
            ("scene", lambda: edit(rules, "Reward", "Prize"), "its name is gone", "newroofs"),
        ]
        for change, save, issue, first in changes:
            capture(captures, "before-" + change, window)
            old_log = len(log.read_bytes())
            save()
            pid = ready_window(log, captures, window, activator, previous=pid)
            returned, _ = steering(captures, window, "after-" + change)
            assert returned["world"]["scene_type"].endswith("::Level")
            assert returned["world"]["scene_references"] == [first, "foundry"], returned
            errors = log.read_bytes()[old_log:].decode().splitlines()
            warnings = [line for line in errors if line.startswith("T0311:")]
            assert len(warnings) == 1 and issue in warnings[0] and "Reward" in warnings[0] and "Level" in warnings[0], errors
            if change != "scene":
                enter_reward(captures, window, "Reward")


def enter_reward(folder, window, name):
    key(folder, "down F")
    def entered():
        serial = sum(1 for path in folder.glob("transition-*.png"))
        frame = capture(folder, f"transition-{serial}", window)
        return frame if (frame["world"]["scene_type"] or "").endswith(f"::{name}") else None
    wait_for(entered, f"played into {name}", timeout=30)
    key(folder, "up F")



def prove_chrome(folder, log):
    tool, _, env, bindgen = installed(folder, log)
    make_default(folder, tool, log, env)
    dependencies = folder / "path"
    first = folder / "first"
    second = folder / "second"
    run(log, [tool, "check"], first, env)
    before = snapshot(dependencies)
    refused = run(log, [tool, "run", "--web"], first, env, expect=1)
    assert "missing wasm-bindgen" in refused and "cargo install wasm-bindgen-cli" in refused
    assert snapshot(dependencies) == before
    assert bindgen is not None, "Mac Chrome target needs wasm-bindgen"
    (dependencies / "wasm-bindgen").symlink_to(bindgen)
    add_reward(second)
    run(log, [tool, "check"], second, env)
    sheet = first / "assets/ship/ship.png"
    edited = folder / "edited.png"
    run(log, ["ffmpeg", "-v", "error", "-i", sheet, "-vf",
              "lutrgb=r=255:g=0:b=255", "-frames:v", "1", edited], ROOT)
    for game, template in [(first, "2d"), (second, "platformer")]:
        captures = EVIDENCE / ("chrome-" + template)
        captures.mkdir(exist_ok=True)
        for previous in captures.iterdir():
            previous.unlink()
        local_log = captures / "tool.log"
        with process(local_log, [tool, "run", "--web"], game, env) as server:
            def address():
                if server.poll() is not None:
                    raise RuntimeError(f"server exited, see {local_log}")
                return next((line.split("=", 1)[1] for line in local_log.read_text().splitlines()
                             if line.startswith("THRUM_GAME_URL=http://127.0.0.1:")), None)
            url = wait_for(address, "tool's loopback URL", timeout=480)
            profile = folder / ("chrome-profile-" + template)
            profile.mkdir()
            run(log, ["/usr/bin/caffeinate", "-u", "-t", "3"], ROOT)
            run(log, ["/usr/bin/caffeinate", "-d", "-i", "node",
                      ROOT / "scripts" / "sdk_outside_chrome.mjs", url, captures,
                      template, profile, game / "src/rules.rs", sheet, edited], ROOT)



def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("proof", choices=["new", "mac-metal", "chrome-webgpu", "restart"])
    args = parser.parse_args()
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    log = EVIDENCE / f"{args.proof}.log"
    log.write_text(f"WP23 {args.proof}, {time.strftime('%Y-%m-%d %H:%M:%S %z')}\n")
    with tempfile.TemporaryDirectory(prefix="thrum-wp23-") as directory:
        folder = Path(directory).resolve()
        if args.proof == "new":
            prove_new(folder, log)
        elif args.proof == "mac-metal":
            prove_mac(folder, log)
        elif args.proof == "restart":
            prove_restart(folder, log)
        else:
            prove_chrome(folder, log)


if __name__ == "__main__":
    main()
