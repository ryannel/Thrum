#!/usr/bin/env python3
"""Prove the installed SDK from an isolated game and a Git copy of the candidate."""
import background_launch
import lease_build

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

from sdk_release_name import sdk_package_name

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / ".orchestrate" / "evidence" / "GAME-SDK" / "WP23"
# Each leased window's cargo builds, from lease_build's shims (one file per proof run).
LEASE_BUILDS = EVIDENCE / "lease-builds.jsonl"
FORBIDDEN_FLOAT = "let _forbidden = 2.0_f32 * 8.0;\n    "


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
    # The display helper drains the lease owner's group after launcher death.
    own_session = not background_launch.display_metadata(env)
    with log.open("a") as stream:
        stream.write(f"\n$ {subprocess.list2cmdline(command)}\n")
        stream.flush()
        process = subprocess.Popen(command, cwd=folder, env=env, stdout=stream,
                                   stderr=subprocess.STDOUT, start_new_session=own_session)
        try:
            yield process
        finally:
            if process.poll() is None:
                (os.killpg if own_session else os.kill)(process.pid, signal.SIGTERM)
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


def mirror_revision(log, mirror, revision):
    """Add one commit of this checkout, without its history, to the mirror games fetch the engine from.

    Cargo copies everything the mirror's branches reach while it holds the machine's package cache
    lock, so a mirror of the whole history stops every other build for minutes. Each commit gets a
    branch, because Cargo looks for a pinned revision among the branches.
    """
    if not mirror.is_dir():
        run(log, ["git", "init", "--bare", "--initial-branch", revision, mirror], mirror.parent)
    run(log, ["git", "fetch", "--depth=1", "--no-tags", ROOT.as_uri(),
              f"{revision}:refs/heads/{revision}"], mirror)


def fetch_engine(log, folder, env, source, revision):
    """Copy the engine's source into this run's Cargo home before the home shares the machine's locks.

    The copy takes Cargo tens of seconds on a busy Mac and touches nothing shared, so it runs under
    the home's own locks. Depending on a crate with no dependencies fetches the repository alone.
    """
    probe = folder / "fetch-engine"
    (probe / "src").mkdir(parents=True)
    (probe / "src/lib.rs").write_text("")
    (probe / "Cargo.toml").write_text(
        '[package]\nname = "fetch-engine"\nversion = "0.0.0"\nedition = "2024"\n[workspace]\n'
        f'[dependencies]\nthrum-audio-format = {{ git = "{source}", rev = "{revision}" }}\n')
    run(log, ["cargo", "generate-lockfile"], probe, env)
    shutil.rmtree(probe)
    if (Path(env["CARGO_HOME"]) / "registry").exists():
        raise RuntimeError("thrum-audio-format now needs the registry: name a crate with no dependencies")
    for lock in (".package-cache", ".package-cache-mutate"):
        (Path(env["CARGO_HOME"]) / lock).unlink(missing_ok=True)


def installed(folder, log):
    revision = run(log, ["git", "rev-parse", "HEAD"], ROOT).strip()
    mirror = folder / "engine.git"
    mirror_revision(log, mirror, revision)
    source = mirror.as_uri()
    home = folder / "installed"
    home.mkdir()
    env = isolated_path(folder)
    env["THRUM_SOURCE_URL"] = source
    # Cargo keys Git sources by URL, so this run's unique mirror must not
    # reach the shared Git cache. Only reuse the registry and its locks.
    cargo_home = folder / "cargo-home"
    cargo_home.mkdir()
    fetch_engine(log, folder, dict(env, CARGO_HOME=str(cargo_home)), source, revision)
    shared = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    if (shared / "registry").is_dir():
        (cargo_home / "registry").symlink_to(shared / "registry", target_is_directory=True)
        for lock in (".package-cache", ".package-cache-mutate"):
            (cargo_home / lock).symlink_to(shared / lock)
    # The disposable Cargo home has no usage history for the shared registry.
    # Let the shared home's Cargo handle its own registry cache eviction.
    env.update(CARGO_HOME=str(cargo_home), CARGO_CACHE_AUTO_CLEAN_FREQUENCY="never")
    tool_build = str(folder / "tool-build")
    env.update(CARGO_TARGET_DIR=tool_build, CARGO_BUILD_BUILD_DIR=tool_build)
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
    builds = folder / "game-builds"
    env["CARGO_TARGET_DIR"] = str(builds / log.stem)
    env["CARGO_BUILD_BUILD_DIR"] = str(builds / "intermediates")
    wasm_bindgen = shutil.which("wasm-bindgen")
    return tool, revision, env, wasm_bindgen


BINDGEN = {"wasm-bindgen", "js-sys", "web-sys", "wasm-bindgen-futures", "wasm-bindgen-macro",
           "wasm-bindgen-macro-support", "wasm-bindgen-shared"}


def pin_bindgen(game_lock):
    """Give a new game the engine's wasm-bindgen family, which the installed `wasm-bindgen` matches.
    A new game resolves the newest one, and cargo cannot step the coupled crates down."""
    def split(text):
        head, *rest = text.split("\n[[package]]\n")
        return head, rest

    def name(block):
        return block.split('"', 2)[1]

    engine = {name(block): block for block in split((ROOT / "Cargo.lock").read_text())[1]
              if name(block) in BINDGEN}
    head, rest = split(game_lock.read_text())
    game_lock.write_text("\n[[package]]\n".join([head, *(engine.get(name(b), b) for b in rest)]))


def make_default(folder, tool, log, env):
    for name, template in (("first", "2d"), ("second", "platformer")):
        run(log, [tool, "new", name, "--template", template], folder, env)


def separate_ship_rules(game):
    manifest = game / "Cargo.toml"
    original = manifest.read_text()
    dependency = tomllib.loads(original)["dependencies"]["thrum"]
    member = game / "ship-rules"
    (member / "src").mkdir(parents=True)
    (member / "Cargo.toml").write_text(
        '[package]\nname = "ship-rules"\nversion = "0.0.0"\nedition = "2024"\n'
        '[package.metadata.thrum]\nrules = true\n[dependencies.thrum]\n'
        + ''.join(f'{key} = {json.dumps(value)}\n' for key, value in dependency.items()
                  if key in ("git", "rev", "version", "package")) + 'default-features = false\n')
    source = game / "src/rules.rs"
    detached = member / "src/lib.rs"
    detached.write_text(source.read_text().replace("use crate::art;\n", "")
                        .replace("pub(crate)", "pub")
                        .replace("art::ship::SHIP", '::thrum::SpriteAsset::new("ship/ship")'))
    source.unlink()
    manifest.write_text(original.replace("[dependencies]\n", '[dependencies]\nship-rules = { path = "ship-rules" }\n'))
    entry = game / "src/lib.rs"
    entry.write_text(entry.read_text().replace("mod rules;", "use ship_rules as rules;")
                     .replace("rules_module!(crate::rules)", "rules_module!(ship_rules)"))
    return detached


def fixed_native(log, game, env, pid, output, label, live, key_name=None):
    # Replay the live generation from its committed scene entry, not from the
    # wall clock or from whatever was most recently built by Cargo.
    tool_pid = subprocess.check_output(["ps", "-o", "ppid=", "-p", str(pid)], encoding="utf-8",
                                       errors="replace").strip()
    executable = Path(subprocess.check_output(["ps", "-o", "comm=", "-p", str(pid)],
                                              encoding="utf-8", errors="replace").strip())
    assert executable.is_file() and executable.parent.name == f"play-{tool_pid}", executable
    sdk = executable.parent.parent
    output.mkdir(parents=True, exist_ok=True)
    entry = output / "entry.json"
    entry.write_bytes((executable.parent / "entry").read_bytes())
    plan = output / "plan.json"
    cues = {"1": [{"key": [key_name, True]}], "7": [{"key": [key_name, False]}]} if key_name else {}
    plan.write_text(json.dumps({"frames": 12, "cues": cues}, indent=2) + "\n")
    capture_env = dict(env, THRUM_SDK_STORE=str(sdk / "store"),
                       THRUM_SDK_CATALOG_JSON=(sdk / "catalog.json").read_text())
    run(log, [executable, "--thrum-fixed", output, "--thrum-capture-plan", plan,
              "--thrum-entry-in", entry, "--thrum-entry-out", output / "replay-entry.json"],
        game, capture_env)
    record = read_json(output / "frames.json")
    assert record["mode"] == "fixed" and "Apple M3 Max" in record["device"]
    assert record["tap_omissions"] == 0 and len(record["pictures"]) == 12
    for index, picture in enumerate(record["pictures"]):
        assert picture["submission"] == index
        assert abs(picture["observed_seconds"] - (index + 1) * 0.016666667) < 1e-8, picture
    sample = record["pictures"][-1]
    assert sample["submission"] == 11 and sample["tick"] == record["world"][-1]["commit_tick"]
    state = record["world"][-1]
    assert state["scene_type"] == live["world"]["scene_type"], (state, live)
    if output.parent.name == "ship" or live["world"].get("restart_proof"):
        assert state["pose"][1] == live["world"]["pose"][1], (state, live)
    if key_name is not None:
        assert record["inputs"][0]["key"] == key_name and record["inputs"][0]["frame"] == 1
        assert state["pose"][0] > record["world"][0]["pose"][0]
    assert state["scene_references"] == live["world"]["scene_references"]
    if live["world"].get("restart_proof"):
        assert state["restart_proof"]["value"] == live["world"]["restart_proof"]["value"]
    witness = {"label": label, "live_tick": live["tick"], "sample": sample,
               "executable_sha256": hashlib.sha256(executable.read_bytes()).hexdigest(),
               "entry_sha256": hashlib.sha256(entry.read_bytes()).hexdigest(),
               "store_head_sha256": hashlib.sha256((sdk / "store/HEAD").read_bytes()).hexdigest(),
               "interval_ns": 16666667, "frame_count": 12}
    (output / "checkpoint.json").write_text(json.dumps(witness, indent=2) + "\n")
    return sample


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
        assert sdk_package_name() in upstream and len(upstream) > 5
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


def repin_fixture(folder, log, game, env, revision, rules):
    """Prepare a Cargo-generated alternate lock without editing the live game."""
    alternate = folder / "alternate-sdk"
    shutil.copytree(game, alternate)
    old_revision = run(log, ["git", "rev-parse", revision + "^"], ROOT).strip()
    mirror_revision(log, folder / "engine.git", old_revision)
    files = ("Cargo.toml", "ship-rules/Cargo.toml", "Cargo.lock")
    for relative in files[:-1]:
        manifest = alternate / relative
        edit(manifest, f'rev = "{revision}"', f'rev = "{old_revision}"')
    run(log, ["cargo", "generate-lockfile"], alternate, env)
    repair = f"cargo install --locked --git {env['THRUM_SOURCE_URL']} --rev {old_revision} thrum-cli"
    metadata = run(log, ["cargo", "metadata", "--locked", "--format-version=1"], alternate, env)
    resolved = json.loads(next(line for line in metadata.splitlines() if line.startswith('{"packages":')))
    sdk = [p for p in resolved["packages"] if p["name"] == sdk_package_name()]
    assert len(sdk) == 1 and sdk[0]["source"].endswith("#" + old_revision)
    target = Path(env["CARGO_TARGET_DIR"])
    output = target / "sdk" / game.name
    executable = (target / "wasm32-unknown-unknown/debug" / (game.name + ".wasm")
                  if log.stem == "chrome-webgpu" else target / "debug" / game.name)
    return {
        "message": f"at {revision} does not match game thrum {sdk[0]['version']} at {old_revision}",
        "repair": repair,
        "files": [{"path": str(game / f), "original": (game / f).read_text(),
                   "alternate": (alternate / f).read_text()} for f in files],
        "fingerprint": list(map(str, [game / "src/art.rs", output / "catalog.json",
                                      output / "rules/Cargo.toml", executable])),
        "store": str(output / "store"),
        "rules": str(rules),
    }


def save_pin(fixture, state):
    for record in fixture["files"]:
        atomic_write(Path(record["path"]), record[state].encode())


def build_fingerprint(paths):
    return [(Path(path).read_bytes(), Path(path).stat().st_mtime_ns) for path in paths]


def mac_live_repin(log, captures, window, pid, fixture, ship, original):
    unchanged = build_fingerprint(fixture["fingerprint"])
    store = Path(fixture["store"])
    before_store = snapshot(store)
    rules = Path(fixture["rules"])
    before_frame = capture_matching(captures, window, "live-repin-before",
                                    lambda frame: frame["rgba_magenta"] > 10)
    refused = {}
    for lock in ("stale", "resolved"):
        before = len(log.read_text())
        if lock == "stale":
            save_pin({"files": fixture["files"][:-1]}, "alternate")
            edit(rules, "SHIP_START_Y: i32 = -3", "SHIP_START_Y: i32 = -2")
        else:
            save_pin({"files": fixture["files"][-1:]}, "alternate")
        wait_for(lambda: fixture["repair"] in log.read_text()[before:], f"live SDK refusal ({lock})")
        assert fixture["message"] in log.read_text()[before:]
        # Save only after the refusal, then allow multiple cooker reconciliation cycles.
        atomic_write(ship, original)
        time.sleep(1.5)
        retained, moved = steering(captures, window, "live-repin-" + lock)
        assert current_pid(captures / "pid.txt") == pid and retained["world"]["pose"][1] == -3
        assert retained["rgba_magenta"] > 10 and moved["rgba_magenta"] > 10
        assert moved["tick"] > retained["tick"] > before_frame["tick"]
        after = build_fingerprint(fixture["fingerprint"])
        changed = [path for path, old, new in zip(fixture["fingerprint"], unchanged, after)
                   if old != new]
        assert not changed, f"build files changed while the {lock} SDK pin was refused: {changed}"
        assert snapshot(store) == before_store
        refused[lock] = {"head": before_store["HEAD"], "retained": retained, "steered": moved}
    # Keep the refused rule until after both observations. Fixing it before
    # the repin can start a valid rebuild while the old SDK is still selected.
    edit(rules, FORBIDDEN_FLOAT, "")
    edit(rules, "SHIP_START_Y: i32 = -2", "SHIP_START_Y: i32 = -4")
    save_pin(fixture, "original")
    game_pid = ready_window(log, captures, window, previous=pid)
    restored = capture_matching(captures, window, "live-repin-restored",
                                lambda frame: frame["rgba_cyan"] > 10 and frame["rgba_magenta"] == 0)
    assert restored["world"]["pose"][1] == -4
    after_store = snapshot(store)
    assert after_store["HEAD"] != before_store["HEAD"]
    witness = {"tool_wrapper": window.pid, "retained_pid": pid, "restored_pid": game_pid,
               "before": before_frame, "before_head": before_store["HEAD"], "refused": refused,
               "restored": restored, "restored_head": after_store["HEAD"]}
    (captures / "live-repin.json").write_text(json.dumps(witness, indent=2) + "\n")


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
                        f"submitted {label}", timeout=90)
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


@contextmanager
def leased(env, tool, game, *args, builds):
    """Build the game `thrum run *args` will open, then lease a display for that one window.

    The build runs before the lease, through the window's own command; inside the lease the window's
    first build must be fresh (`lease_build.guard`). Rebuilds after a source edit, which the hot-reload
    proofs assert on inside the window, are recorded in `builds`."""
    lease_build.prebuild([tool, "run", *args], game, env, builds)
    with background_launch.native_entry():
        yield lease_build.guard(background_launch.with_lease(env), builds)
    lease_build.check_lease(builds)


@contextmanager
def mac_window(log, tool, env, game, folder, *args):
    witness = folder / "pid.txt"
    with window_process(log, ["/usr/bin/caffeinate", "-d", "-i", tool, "run", *args,
                              "--proof-window", folder, "--window-witness", witness],
                        game, background_launch.environment(env), witness) as player:
        yield player


@contextmanager
def window_process(log, command, game, env, witness):
    with process(log, command, game, env) as player:
        try:
            yield player
        finally:
            # Leave the lease group intact for the rest of the proof while
            # stopping this window. On launcher death the lease drains it.
            if background_launch.display_metadata(env) and (pid := current_pid(witness)):
                try:
                    if os.getpgid(pid) == os.getpgrp():
                        os.kill(pid, signal.SIGTERM)
                        player.wait(timeout=10)
                except ProcessLookupError:
                    pass


def ready_window(log, folder, player, previous=None):
    pid_file = folder / "pid.txt"
    def ready():
        if player.poll() is not None:
            raise RuntimeError(f"CLI left before entering its window, see {log}")
        pid = current_pid(pid_file)
        return pid if pid is not None and pid != previous else None
    pid = wait_for(ready, "native process", timeout=420)
    # A cold build may finish long after the first wake. Input is delivered by
    # the proof window's command file, so don't activate the new process.
    wake_display(log)
    return pid


def capture_matching(folder, player, label, suitable, timeout=15):
    serial = 0

    def next_picture():
        nonlocal serial
        name = f"{label}-{serial}" if serial else label
        serial += 1
        frame = capture(folder, name, player)
        return frame if suitable(frame) else None

    return wait_for(next_picture, label, timeout=timeout)


def steering(folder, player, label, suitable=lambda _: True, capture_timeout=15):
    before = capture_matching(folder, player, label + "-before", suitable, capture_timeout)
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


def wake_display(log):
    run(log, ["/usr/bin/caffeinate", "-u", "-t", "3"], ROOT)
    console = subprocess.check_output(
        ["/usr/sbin/ioreg", "-n", "Root", "-d1"], encoding="utf-8", errors="replace")
    if '"CGSSessionScreenIsLocked"=Yes' in console:
        # An idle display can leave the console locked even after the first wake.
        run(log, ["/usr/bin/pmset", "displaysleepnow"], ROOT)
        time.sleep(3)
        run(log, ["/usr/bin/caffeinate", "-u", "-t", "3"], ROOT)


def prove_mac(folder, log):
    tool, revision, env, _ = installed(folder, log)
    make_default(folder, tool, log, env)
    for name in ("first", "second"):
        run(log, [tool, "check"], folder / name, env)
    wake_display(log)
    game = folder / "first"
    native = EVIDENCE / "native"
    native.mkdir(exist_ok=True)
    ship = game / "assets/ship/ship.png"
    original_ship = ship.read_bytes()
    replacement = folder / "ship.png"
    run(log, ["ffmpeg", "-v", "error", "-i", ship, "-vf",
              "lutrgb=r=255:g=0:b=255", "-frames:v", "1", replacement], ROOT)
    for args, name in [(("--mac",), "explicit"), ((), "default")]:
        if name == "default":
            rules = separate_ship_rules(game)
            run(log, [tool, "check"], game, env)
            parent = (game / "src/lib.rs").read_bytes()
            repin = repin_fixture(folder, log, game, env, revision, rules)
        captures = native / name
        captures.mkdir(exist_ok=True)
        for previous in captures.iterdir():
            previous.unlink()
        with leased(env, tool, game, *args, builds=LEASE_BUILDS) as window_env, \
                mac_window(log, tool, window_env, game, captures, *args) as window:
            pid = ready_window(log, captures, window)
            before, after = steering(captures, window, name, lambda frame: frame["rgba_cyan"] > 10)
            assert after["tick"] > before["tick"] and before["rgba_magenta"] == 0
            if name == "default":
                fixed = EVIDENCE / "fixed-native" / "ship"
                old = fixed_native(log, game, window_env, pid, fixed / "before-sheet", "before sheet", before, "D")
                assert old["edited_pixels"] == 0
                atomic_write(ship, replacement.read_bytes())
                hot = wait_for(lambda: _magenta_capture(captures, window), "the recooked ship")
                assert current_pid(captures / "pid.txt") == pid and hot["tick"] > after["tick"]
                assert fixed_native(log, game, window_env, pid, fixed / "after-sheet", "after sheet / before rule", hot, "D")["edited_pixels"] > 10
                edit(rules, "SHIP_START_Y: i32 = -6", "SHIP_START_Y: i32 = -3")
                pid = ready_window(log, captures, window, previous=pid)
                after_rule = capture_matching(captures, window, "after-rule-edit",
                                              lambda frame: frame["rgba_magenta"] > 10)
                assert after_rule["world"]["pose"][1] == -3 and after_rule["world"]["scene"] == before["world"]["scene"]
                assert (game / "src/lib.rs").read_bytes() == parent
                fixed_native(log, game, window_env, pid, fixed / "after-rule", "after rule / before refused rule", after_rule, "D")
                edit(rules, "at.position.x =", FORBIDDEN_FLOAT + "at.position.x =")
                wait_for(lambda: "float_arithmetic" in log.read_text(), "portable-rule refusal")
                invalid = capture_matching(captures, window, "after-refused-rule",
                                           lambda frame: frame["rgba_magenta"] > 10)
                assert current_pid(captures / "pid.txt") == pid and invalid["world"]["pose"][1] == -3
                assert "ship-rules/src/lib.rs:" in log.read_text()
                fixed_native(log, game, window_env, pid, fixed / "after-refusal", "after refused rule", invalid, "D")
                mac_live_repin(log, captures, window, pid, repin, ship, original_ship)
            else:
                # The existing watcher publishes the new sheet, but only a
                # source rebuild needs to generate its Rust constant.
                executable = Path(subprocess.check_output(
                    ["ps", "-o", "comm=", "-p", str(pid)], encoding="utf-8", errors="replace").strip())
                head = executable.parent.parent / "store" / "HEAD"
                old_head = head.read_bytes()
                wing = game / "assets/wing"
                wing.mkdir()
                shutil.copyfile(replacement, wing / "wing.png")
                (wing / "wing.sheet.ron").write_text(
                    (ship.parent / "ship.sheet.ron").read_text().replace("ship", "wing"))
                wait_for(lambda: head.read_bytes() != old_head, "published wing sheet")
                rules = game / "src/rules.rs"
                art = game / "src/art.rs"
                original_rules, original_art = rules.read_bytes(), art.read_bytes()
                try:
                    edit(rules, "art::ship::SHIP", "art::wing::WING")
                    pid = ready_window(log, captures, window, previous=pid)
                    wing_frame = capture_matching(captures, window, "new-wing-after-rule-save",
                                                  lambda frame: frame["rgba_magenta"] > 10)
                    assert "pub const WING: ::thrum::SpriteAsset" in art.read_text()
                    assert wing_frame["rgba_cyan"] == 0
                    fixed_native(log, game, window_env, pid, EVIDENCE / "fixed-native" / "wing",
                                 "newly named sheet in the same tool session", wing_frame, "D")
                finally:
                    atomic_write(rules, original_rules)
                    atomic_write(art, original_art)
                    shutil.rmtree(wing)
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
    named = ("--scene", 'Level(def: "foundry")')
    with leased(env, tool, folder / "second", *named, builds=LEASE_BUILDS) as window_env, \
            mac_window(log, tool, window_env, folder / "second", level, *named) as window:
        ready_window(log, level, window)
        assert capture(level, "foundry", window)["world"]["scene_references"] == ["foundry"]
    prove_first_sheet(folder, log, tool, env)


def sheetless_game(folder, log, tool, env):
    run(log, [tool, "new", "first-sheet", "--template", "2d"], folder, env)
    game = folder / "first-sheet"
    rules = game / "src/rules.rs"
    original = rules.read_bytes()
    edit(rules, "use crate::art;\n", "")
    edit(rules, "(Transform2d::at(0, SHIP_START_Y), Sprite::new(art::ship::SHIP))",
         "(Transform2d::at(0, SHIP_START_Y),)")
    sheet = folder / "unpublished-assets"
    (game / "assets").rename(sheet)
    return game, rules, original, sheet


def prove_first_sheet(folder, log, tool, env):
    game, rules, original, sheet = sheetless_game(folder, log, tool, env)
    captures = EVIDENCE / "native" / "first-sheet"
    captures.mkdir(exist_ok=True)
    for previous in captures.iterdir():
        previous.unlink()
    with leased(env, tool, game, builds=LEASE_BUILDS) as window_env, \
            mac_window(log, tool, window_env, game, captures) as window:
        pid = ready_window(log, captures, window)
        before, _ = steering(captures, window, "sheetless")
        executable = Path(subprocess.check_output(
            ["ps", "-o", "comm=", "-p", str(pid)], encoding="utf-8", errors="replace").strip())
        head = executable.parent.parent / "store" / "HEAD"
        prior_head = head.read_bytes() if head.is_file() else None
        assert before["rgba_cyan"] == 0
        # Add the sheet and save its rule in the same edit, without waiting for
        # the cooker first. The tool must converge without a second source save.
        (game / "assets").mkdir(exist_ok=True)
        (sheet / "ship").rename(game / "assets/ship")
        atomic_write(rules, original)
        rebuilt = ready_window(log, captures, window, previous=pid)
        after, walked = steering(captures, window, "first-sheet",
                                 lambda frame: frame["rgba_cyan"] > 10, capture_timeout=90)
        published_head = head.read_bytes()
        assert published_head != prior_head and window.poll() is None
        assert "pub const SHIP: ::thrum::SpriteAsset" in (game / "src/art.rs").read_text()
        assert before["world"]["scene_type"] == after["world"]["scene_type"]
        fixed_native(log, game, window_env, rebuilt, EVIDENCE / "fixed-native" / "first-sheet",
                     "first cooked sheet in the same tool session", after, "D")
        receipt = {"run_pid": window.pid, "game_pids": [pid, rebuilt],
                   "prior_head": prior_head.hex() if prior_head else None,
                   "head": published_head.hex(), "before": before, "after": after,
                   "steered": walked["world"]["pose"]}
        (captures / "publication.json").write_text(json.dumps(receipt, indent=2) + "\n")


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
    assert before["world"]["scene_type"] == after["world"]["scene_type"]
    assert after["world"]["scene_type"].endswith("::bonus::Level")
    assert after["tick"] >= 1


def prove_restart(folder, log):
    tool, _, env, _ = installed(folder, log)
    make_default(folder, tool, log, env)
    game = folder / "second"
    add_reward(game)
    run(log, [tool, "check"], game, env)
    wake_display(log)
    captures = EVIDENCE / "restart"
    captures.mkdir(exist_ok=True)
    for previous in captures.iterdir():
        previous.unlink()
    rules = game / "src/rules.rs"
    with leased(env, tool, game, builds=LEASE_BUILDS) as window_env, \
            mac_window(log, tool, window_env, game, captures) as window:
        fixed = EVIDENCE / "fixed-native" / "restart"
        pid = ready_window(log, captures, window)
        initial = capture(captures, "launch-default", window)
        assert initial["world"]["scene_references"] == ["rooftops", "foundry"]
        fixed_native(log, game, window_env, pid, fixed / "launch", "original launch", initial)
        enter_reward(captures, window)
        before = capture(captures, "before-constant", window)
        fixed_native(log, game, window_env, pid, fixed / "before-constant", "original Reward entry", before)
        edit(rules, "RESTART_SPEED: i32 = 6", "RESTART_SPEED: i32 = 9")
        pid = ready_window(log, captures, window, previous=pid)
        after = capture(captures, "after-constant", window)
        proof_fields(before, after)
        fixed_native(log, game, window_env, pid, fixed / "after-constant", "restored Reward entry", after)
        def rename_record():
            (game / "assets/content/levels/rooftops.ron").rename(game / "assets/content/levels/newroofs.ron")
            edit(rules, '"rooftops"', '"newroofs"')
        changes = [
            ("enum", lambda: edit(rules, "    Heal,", "    Inserted,\n    Heal,"), "its fields changed", "rooftops"),
            ("record", rename_record, "record named by field course is gone", "newroofs"),
            ("prefab", lambda: (edit(rules, "RETURN_COIN", "RENAMED_COIN"), edit(rules, '"return coin"', '"other coin"')),
             "prefab named by field prefab is gone", "newroofs"),
            ("scene", lambda: (edit(rules, "pub struct Level {\n        pub course:", "pub struct Prize {\n        pub course:"),
                               edit(rules, "use bonus::Level as Reward;", "use bonus::Prize as Reward;")),
             "its name is gone", "newroofs"),
        ]
        for change, save, issue, first in changes:
            before = capture(captures, "before-" + change, window)
            fixed_native(log, game, window_env, pid, fixed / ("before-" + change), "before " + change, before)
            old_log = len(log.read_bytes())
            save()
            pid = ready_window(log, captures, window, previous=pid)
            returned, _ = steering(captures, window, "after-" + change)
            assert returned["world"]["scene_type"].endswith("::rules::Level")
            assert returned["world"]["scene_references"] == [first, "foundry"], returned
            fixed_native(log, game, window_env, pid, fixed / ("after-" + change), "fallback after " + change, returned, "D")
            errors = log.read_bytes()[old_log:].decode().splitlines()
            warnings = [line for line in errors if line.startswith("T0311:")]
            assert len(warnings) == 1 and issue in warnings[0] and "::bonus::Level" in warnings[0] and "Level instead" in warnings[0], errors
            if change != "scene":
                enter_reward(captures, window)


def enter_reward(folder, window):
    key(folder, "down F")
    def entered():
        serial = sum(1 for path in folder.glob("transition-*.png"))
        frame = capture(folder, f"transition-{serial}", window)
        return frame if (frame["world"]["scene_type"] or "").endswith("::bonus::Level") else None
    wait_for(entered, "played into bonus::Level", timeout=30)
    key(folder, "up F")



def prove_chrome(folder, log):
    tool, revision, env, bindgen = installed(folder, log)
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
    detached = separate_ship_rules(first)
    run(log, [tool, "check"], first, env)
    parent = (first / "src/lib.rs").read_bytes()
    repin = folder / "repin.json"
    repin.write_text(json.dumps(repin_fixture(folder, log, first, env, revision, detached)))
    add_reward(second)
    run(log, [tool, "check"], second, env)
    sheet = first / "assets/ship/ship.png"
    edited = folder / "edited.png"
    run(log, ["ffmpeg", "-v", "error", "-i", sheet, "-vf",
              "lutrgb=r=255:g=0:b=255", "-frames:v", "1", edited], ROOT)
    empty, empty_rules, initial_rules, first_assets = sheetless_game(folder, log, tool, env)
    saved_rules = folder / "with-first-sheet.rs"
    saved_rules.write_bytes(initial_rules)
    for game, template, rules, asset, replacement in [
        (first, "2d", detached, sheet, edited),
        (second, "platformer", second / "src/rules.rs", sheet, edited),
        (empty, "first-sheet", empty_rules, first_assets / "ship", saved_rules),
    ]:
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
                      template, profile, rules, asset, replacement, repin], ROOT)
    assert (first / "src/lib.rs").read_bytes() == parent



def prove_review_commands(folder, log):
    tool, revision, env, _ = installed(folder, log)
    run(log, [tool, "new", "review-ship", "--template", "2d"], folder, env)
    game = folder / "review-ship"
    root = game / "src/lib.rs"
    rules = game / "src/rules.rs"
    route = ["run", "--locked", "--offline", "--manifest-path", str(ROOT / "Cargo.toml"),
             "--package", "xtask", "--", "play"]
    (game / ".cargo").mkdir()
    (game / ".cargo/config.toml").write_text(f"[alias]\nplay = {json.dumps(route)}\n")
    alias = ["cargo", "play"]
    alias_env = dict(os.environ, CARGO_TARGET_DIR=str(ROOT / "target"),
                     CARGO_HOME=env["CARGO_HOME"],
                     CARGO_CACHE_AUTO_CLEAN_FREQUENCY=env["CARGO_CACHE_AUTO_CLEAN_FREQUENCY"])
    for command, command_env in [([tool, "check"], env), (alias + ["--check"], alias_env)]:
        for spelling in [["--message-format=json"], ["--message-format", "json"]]:
            output = run(log, command + spelling, game, command_env)
            record = json.loads(next(line for line in output.splitlines() if line.startswith('{')))
            assert record["success"] and len(record["digest"]) == 64
        original = root.read_text()
        added = '\nmacro_rules! conflicting { () => { fn rules() {} } }\nconflicting!();\n'
        line = len(original.splitlines()) + 2
        root.write_text(original + added)
        refused = run(log, command, game, command_env, expect=1)
        root.write_text(original)
        assert any(f"src/lib.rs:{at}:" in refused for at in (line, line + 1)), refused
        assert "root item rules conflicts" in refused, refused
        assert "Give it another name" in refused
        original = rules.read_text()
        line = len(original.splitlines()) + 2
        rules.write_text(original + '\nmacro_rules! conditional { () => {{ cfg!(debug_assertions) }} }\n'
                         'fn profile_flag() -> bool { conditional!() }\n')
        refused = run(log, command, game, command_env, expect=1)
        assert f"src/rules.rs:{line}: cfg:" in refused, refused
        rules.write_text(original)
    plan = folder / "capture.json"
    plan.write_text(json.dumps({"frames": 12, "cues": {2: [{"key": ["D", True]}]}}))
    evidence = EVIDENCE / "review-command-captures"
    for command, command_env, mode, name in [
        (alias, alias_env, "fixed", "alias-fixed"),
        ([tool, "run"], env, "realtime", "installed-realtime"),
    ]:
        output = evidence / name
        run(log, command + [f"--capture-{mode}", output, "--capture-plan", plan], game, command_env)
        record = read_json(output / "frames.json")
        assert record["mode"] == mode and record["pictures"]
        assert record["inputs"] == [{"frame": 2, "key": "D", "down": True}]
        assert record["world"][-1]["pose"][0] > record["world"][0]["pose"][0]
    # With real Cargo, repin all three Git declarations without touching the old lock.
    old_revision = subprocess.check_output(["git", "rev-parse", revision + "^"], cwd=ROOT, text=True).strip()
    mirror_revision(log, folder / "engine.git", old_revision)
    edit(game / "Cargo.toml", f'rev = "{revision}"', f'rev = "{old_revision}"')
    build = game / "build-proof"
    build.mkdir()
    (build / "original").write_bytes(b"pre-existing build data")
    refusal_env = dict(env, CARGO_TARGET_DIR=str(build))
    for state in ["stale", "regenerated"]:
        if state == "regenerated":
            run(log, ["cargo", "generate-lockfile"], game, env)
        before = snapshot(game)
        for args in [["run"], ["run", "--web"], ["check"], ["shot", "frame.png"]]:
            refused = run(log, [tool, *args], game, refusal_env, expect=1)
            assert f"tool thrum 0.1.0 at {revision}" in refused and f"game thrum 0.1.0 at {old_revision}" in refused
            assert f"--rev {old_revision} thrum-cli" in refused
            assert snapshot(game) == before


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("proof", choices=["new", "mac-metal", "chrome-webgpu", "restart", "review"])
    args = parser.parse_args()
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    log = EVIDENCE / f"{args.proof}.log"
    log.write_text(f"WP23 {args.proof}, {time.strftime('%Y-%m-%d %H:%M:%S %z')}\n")
    LEASE_BUILDS.unlink(missing_ok=True)
    # mac-metal and restart lease a display around each window only, after their builds.
    with tempfile.TemporaryDirectory(prefix="thrum-wp23-") as directory:
        folder = Path(directory).resolve()
        if args.proof == "new":
            prove_new(folder, log)
        elif args.proof == "mac-metal":
            prove_mac(folder, log)
        elif args.proof == "restart":
            prove_restart(folder, log)
        elif args.proof == "review":
            prove_review_commands(folder, log)
        else:
            prove_chrome(folder, log)
    if LEASE_BUILDS.exists():
        (EVIDENCE / f"{args.proof}-lease-builds.json").write_text(
            json.dumps(lease_build.check_lease(LEASE_BUILDS), indent=2) + "\n")


if __name__ == "__main__":
    main()
