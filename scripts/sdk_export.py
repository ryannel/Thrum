#!/usr/bin/env python3
"""Prove `thrum export` on each target (GAME-SDK WP27).

The installed `thrum` tool makes the multiplayer template outside the engine checkout, gives it a
cooked sound and names its web page under a non-root path and its match service, with `.page(..)`
and `.service(..)`. Each mode records under .orchestrate/evidence/GAME-SDK/WP27/<mode>/.

  artifacts  The refusals, then all four release exports, each scanned for the dev link and for this
             Mac's paths, against the `thrum run` build of the same game as the contrast, and measured.
  mac-web    The .app copied away and run with the game's folder and the checkouts unreadable, steered;
             the web folder copied under /games/swarm/ of a plain static server, played in Chrome,
             steered, and its cooked sound heard through Chrome's output tap. Takes the chrome lock.
  ios        The Xcode project copied away, built by xcodebuild for the simulator, installed,
             launched and steered by scripted touch. Takes the simulator lock.
  server     host/ put unedited into MATCH-HOSTING's operator package, a copy of which runs under its
             Linux container recipe; the .app hosts through it, Chrome opens the copied invite link,
             and the host, the app and Chrome confirm equal digests. Takes the chrome lock.

`artifacts` makes the work folder the other modes use, at this revision.
"""
import argparse
from contextlib import ExitStack, contextmanager
import hashlib
import json
import math
import os
from pathlib import Path
import re
import secrets
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time
import wave

import background_launch
import lease_build
import simulator_lifecycle
from sdk_outside_game import ROOT, capture_matching, installed, key, process, read_json, ready_window, run, wait_for, wake_display, window_process
from sdk_invite_match import CODE, Browser, chrome_rows, compare, host_divergences, host_rows, mac_rows, tap
from t2_writer_probe import package as rgba_to_png

EVIDENCE = ROOT / ".orchestrate/evidence/GAME-SDK/WP27"
WORK = Path(tempfile.gettempdir()) / "thrum-wp27-export"
PAGE_PATH = "/games/swarm/"
TARGETS = ("mac", "web", "ios", "server")
# Text only the dev link's code holds (`crates/thrum/src/dev.rs`): an export holds none of it, and the
# `thrum run` build of the same game holds all of it.
DEV_LINK = (b"expected a loopback socket address", b"no writable field at that path",
            b"expected a finite steering value")
HUM = """
/// A steady tone while the arena plays: one voice at a time, started again as each ends.
fn hum(mut audio: Audio<'_>) {
    audio.play(art::sounds::HUM).volume(0.5).limit(1);
}
"""
TAP = """(async () => {
  const output = window.thrumAudioOutput;
  if (!output) return {error: String(window.thrumSoundError || 'the sound output never opened')};
  const tap = await output.tap();
  const samples = tap.samples;
  let peak = 0, sum = 0, crossings = 0, first = -1, last = -1;
  for (let i = 0; i < samples.length; i += 2) {
    const value = samples[i];
    if (Math.abs(value) > 1e-4) { if (first < 0) first = i; last = i; }
    peak = Math.max(peak, Math.abs(value));
    sum += value * value;
    if (i >= 2 && (samples[i - 2] < 0) !== (value < 0)) crossings += 1;
  }
  const frames = samples.length / 2;
  const sounding = first < 0 ? 0 : (last - first) / 2 + 1;
  return {frames, sounding_frames: sounding, peak, rms: Math.sqrt(sum / Math.max(1, frames)),
          crossings, hertz: sounding ? crossings / 2 / (sounding / 48000) : 0, rendered: tap.rendered};
})()"""


def free_port(kind=socket.SOCK_STREAM):
    with socket.socket(socket.AF_INET, kind) as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def edit(path, old, new):
    text = path.read_text()
    assert old in text, (path, old)
    path.write_text(text.replace(old, new, 1))


def write_json(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n")


def revision():
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def hum_wav(path):
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as sound:
        sound.setnchannels(1)
        sound.setsampwidth(2)
        sound.setframerate(48000)
        sound.writeframes(b"".join(struct.pack("<h", int(12000 * math.sin(2 * math.pi * 440 * n / 48000)))
                                   for n in range(24000)))


def tools_on_path(env):
    """The installed tool's PATH, with what the iPhone, the Mac and the Linux exports call."""
    folder = Path(env["PATH"])
    for name in ("xcodebuild", "codesign", "lipo", "docker", "docker-credential-desktop",
                 "docker-credential-osxkeychain"):
        program = shutil.which(name)
        if program and not (folder / name).exists():
            (folder / name).symlink_to(program)
    return env


# ---------------------------------------------------------------- artifacts


def artifacts(output):
    if WORK.exists():
        shutil.rmtree(WORK)
    WORK.mkdir()
    log = output / "build.log"
    tool, rev, env, binding = installed(WORK, log)
    if binding:
        (Path(env["PATH"]) / "wasm-bindgen").symlink_to(binding)
    tools_on_path(env)
    page_port, service_port = free_port(), free_port()
    page = f"http://127.0.0.1:{page_port}{PAGE_PATH}"
    service = f"http://127.0.0.1:{service_port}"
    game = WORK / "swarm"
    run(log, [tool, "new", game, "--template", "multiplayer"], WORK, env)
    shutil.copyfile(ROOT / "Cargo.lock", game / "Cargo.lock")
    edit(game / "src/lib.rs", ".multiplayer(Multiplayer::players(1..=4))",
         f'.multiplayer(Multiplayer::players(1..=4).service("{service}").page("{page}"))')
    edit(game / "src/lib.rs", "    scene.each_frame(upgrade_cards);\n",
         "    scene.each_frame(upgrade_cards);\n    scene.each_frame(hum);\n")
    # The template binds its hero's stick to keys only; an iPhone player steers with a touch stick.
    edit(game / "src/rules.rs", "#[bind(Keys::WASD, Keys::ARROWS)]", "#[bind(Keys::WASD, Keys::ARROWS, Touch::stick())]")
    with (game / "src/lib.rs").open("a") as source:
        source.write(HUM)
    hum_wav(game / "assets/sounds/hum.wav")
    gitignore = (game / ".gitignore").read_text()
    assert "/export/" in gitignore, gitignore

    # Refused while the catalog is stale, naming `thrum run`; nothing is written.
    refused = run(log, [tool, "export", "--mac"], game, env, expect=1)
    assert "thrum export refused" in refused and "thrum run" in refused, refused
    assert not (game / "export").exists()
    (output / "refused-stale-catalog.txt").write_text(refused)

    # The `thrum run` build of the same game: the contrast for the scan, and the catalog made current.
    builds = output / "dev-builds.jsonl"
    builds.unlink(missing_ok=True)
    lease_build.prebuild([tool, "run"], game, env, builds)
    run(log, [tool, "check"], game, env)

    # Refused while the rules check fails, naming `thrum check`.
    rules = game / "src/rules.rs"
    kept = rules.read_text()
    rules.write_text(kept + "\npub static mut SCORE: u32 = 0;\n")
    refused = run(log, [tool, "export", "--web"], game, env, expect=1)
    rules.write_text(kept)
    assert "thrum export refused" in refused and "thrum check" in refused, refused
    (output / "refused-rules-check.txt").write_text(refused)

    timings = {}
    for target in TARGETS:
        started = time.monotonic()
        run(output / f"export-{target}.log", [tool, "export", f"--{target}"], game, env)
        timings[target] = round(time.monotonic() - started, 1)
    exports = {target: game / "export" / target for target in TARGETS}

    forbidden = sorted({str(Path.home()), str(WORK), str(WORK.resolve()), str(ROOT), str(ROOT.resolve())},
                       key=len, reverse=True)
    # Every build of the engine library this game's builds made: the `thrum run` build's holds the dev
    # link's text, and no release build's does.
    builds = Path(env["CARGO_TARGET_DIR"]).parent
    contrast = {str(path.relative_to(builds)): scan(path, forbidden)["dev_link"]
                for path in sorted(builds.rglob("libthrum-*.rlib"))}
    assert any(len(found) == len(DEV_LINK) for found in contrast.values()), contrast
    assert all(not found for path, found in contrast.items() if "/release/" in path), contrast

    records, findings, sizes = {}, {}, {}
    for target, folder in exports.items():
        record = json.loads((folder / ".thrum-export.json").read_text())
        assert record["release"] is True and record["target"] == target, record
        assert "dev" not in record["sdk_features"], record
        assert record["tool"]["revision"] == rev, record
        records[target] = record
        files = sorted(path for path in folder.rglob("*") if path.is_file())
        findings[target] = {str(path.relative_to(folder)): found for path in files
                            if (found := scan(path, forbidden))["dev_link"] or found["paths"]}
        sizes[target] = {"total_bytes": sum(path.stat().st_size for path in files), "files": len(files),
                         "artifacts": record["artifacts"], "export_seconds": timings[target]}
    write_json(output / "scan.json", {"forbidden_paths": forbidden, "dev_link_text": [m.decode() for m in DEV_LINK],
                                     "contrast_thrum_run": contrast, "exports": findings})
    write_json(output / "sizes.json", sizes)
    write_json(output / "records.json", records)
    table = ["| Export | Total bytes | Files | Seconds | Artifacts |", "|---|---:|---:|---:|---|"]
    for target, size in sizes.items():
        parts = ", ".join(f"`{name}` {bytes_:,}" for name, bytes_ in size["artifacts"].items())
        table.append(f"| `--{target}` | {size['total_bytes']:,} | {size['files']} | {size['export_seconds']} | {parts} |")
    (output / "sizes.md").write_text("\n".join(table) + "\n")
    assert not any(findings.values()), findings
    state = {"revision": rev, "tool": str(tool), "env": env, "game": str(game), "page": page,
             "page_port": page_port, "service": service, "service_port": service_port,
             "exports": {target: str(folder) for target, folder in exports.items()}}
    write_json(WORK / "state.json", state)
    return {"sizes": {target: size["total_bytes"] for target, size in sizes.items()}}


def scan(path, forbidden):
    data = Path(path).read_bytes()
    return {"dev_link": [marker.decode() for marker in DEV_LINK if marker in data],
            "paths": [prefix for prefix in forbidden if os.fsencode(prefix) in data]}


# ---------------------------------------------------------------- isolation


def load_state():
    state = json.loads((WORK / "state.json").read_text())
    # The exports stand for this tree while no engine or tool source changed since they were made.
    changed = subprocess.run(["git", "diff", "--quiet", state["revision"], "HEAD", "--", "crates", "tools", "vendor",
                              "Cargo.lock"], cwd=ROOT).returncode
    assert changed == 0, f"engine or tool source changed since the exports ({state['revision']}): run `artifacts` again"
    return state


def isolated(name):
    folder = WORK / f"isolated-{name}"
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir()
    return folder


@contextmanager
def game_away(state):
    """The game's folder renamed for the run, and a sandbox that refuses every read of it, of the engine
    checkouts and of Cargo's homes, for the programs the proof starts."""
    game = Path(state["game"])
    hidden = game.with_name(game.name + ".away")
    common = Path(subprocess.check_output(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
                                          cwd=ROOT, text=True).strip()).parent
    denied = sorted({str(path.resolve()) for path in (game, ROOT, common, Path(state["env"]["CARGO_HOME"]),
                                                       Path.home() / ".cargo")} | {str(hidden.resolve())})
    profile = WORK / "unreachable.sb"
    profile.write_text("(version 1)\n(allow default)\n(deny file-read* file-write*\n"
                       + "".join(f'  (subpath "{path}")\n' for path in denied) + ")\n")
    probe = subprocess.run(["/usr/bin/sandbox-exec", "-f", profile, "/bin/ls", ROOT], capture_output=True, text=True)
    assert probe.returncode != 0, "the sandbox let a program read the engine checkout"
    game.rename(hidden)
    try:
        yield {"profile": str(profile), "denied": denied, "probe": probe.stderr.strip()}
    finally:
        hidden.rename(game)


def copy_app(state, folder):
    app = next(Path(state["exports"]["mac"]).glob("*.app"))
    copy = folder / app.name
    subprocess.run(["/usr/bin/ditto", app, copy], check=True)
    subprocess.run(["/usr/bin/codesign", "--verify", "--deep", "--strict", copy], check=True)
    return copy


def mac_app(stack, log, app, folder, profile, env):
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir()
    (folder / "slots").mkdir()
    witness = folder / "pid.txt"
    program = next((app / "Contents/MacOS").iterdir())
    # The exported app compiles nothing; the guard refuses any build inside the lease regardless.
    env = lease_build.guard(env, folder.parent / "lease-builds.jsonl")
    child = stack.enter_context(window_process(log, [
        # The display stays awake for this window only: a sleeping display stops its frames.
        "/usr/bin/caffeinate", "-di", "/usr/bin/sandbox-exec", "-f", profile, program,
        "--thrum-proof-window", folder, "--thrum-slot-directory", folder / "slots",
        "--thrum-window-witness", witness], folder, env, witness))
    ready_window(log, folder, child)
    return child


def picture(folder, child, output, label, suitable, timeout=60):
    record = capture_matching(folder, child, label, suitable, timeout=timeout)
    shutil.copyfile(folder / record["picture"], output / f"{label}.png")
    write_json(output / f"{label}.json", record)
    return record


def has_text(*values):
    return lambda frame: all(any(value in line for line in frame["world"]["ui_text"]) for value in values)


def copy_site(state, folder):
    """A site folder with a copy of the web export at the game's page path."""
    site = folder / "site"
    target = site / PAGE_PATH.strip("/")
    target.parent.mkdir(parents=True)
    shutil.copytree(state["exports"]["web"], target)
    return site


@contextmanager
def static_site(state, site, log):
    """A plain static file server of the site folder."""
    with log.open("w") as sink:
        server = subprocess.Popen([sys.executable, "-m", "http.server", str(state["page_port"]), "--bind",
                                   "127.0.0.1", "--directory", site], stdout=sink, stderr=subprocess.STDOUT)
    try:
        wait_for(lambda: _listening(state["page_port"]), "static server", timeout=10)
        yield site
    finally:
        server.terminate()
        server.wait(timeout=10)


def _listening(port):
    try:
        socket.create_connection(("127.0.0.1", port), timeout=1).close()
        return True
    except OSError:
        return False


def served_requests(log):
    """(path, status) of every request the static server answered."""
    found = []
    for line in log.read_text().splitlines():
        if match := re.search(r'"GET (\S+) HTTP/[\d.]+" (\d{3})', line):
            found.append((match[1], int(match[2])))
    return found


# ---------------------------------------------------------------- mac-web


def mac_web(state, output):
    env = state["env"]
    folder = isolated("mac-web")
    app = copy_app(state, folder)
    site = copy_site(state, folder)
    result = {"app": app.name, "app_bytes": folder_bytes(app)}
    with ExitStack() as stack:
        away = stack.enter_context(game_away(state))
        result["unreachable"] = away
        stack.enter_context(background_launch.native_entry())
        window_env = background_launch.with_lease(env)
        wake_display(output / "window.log")
        window = folder / "window"
        child = mac_app(stack, output / "mac-app.log", app, window, away["profile"], window_env)
        picture(window, child, output, "mac-lobby", has_text("Play alone"))
        tap(window, "F")
        arena = picture(window, child, output, "mac-arena", has_text("Wave "))
        start = arena["world"]["pose"]
        assert start is not None, arena["world"]
        key(window, "down D")
        steered = wait_for(lambda: (frame := capture_matching(window, child, "mac-steer", lambda _: True))
                           and frame["world"]["pose"][0] > start[0] + 0.5 and frame, "the hero moving right", 20)
        key(window, "up D")
        shutil.copyfile(window / steered["picture"], output / "mac-steered.png")
        write_json(output / "mac-steered.json", steered)
        result["mac"] = {"pose_before": start, "pose_after": steered["world"]["pose"],
                         "adapter": steered["adapter"], "extent": steered["capture_extent"]}

        site_log = output / "static-server.log"
        stack.enter_context(static_site(state, site, site_log))
        browser = Browser(stack, WORK, output)
        url = state["page"] + "?sound-tap=6"
        opened = browser("open", name="tab", url=url)
        assert opened["url"] == url, opened
        lobby = browser.picture("tab", "chrome-lobby", until={"text": "Play alone"})
        browser("key", name="tab", code="KeyF")
        browser("until", name="tab", text="Wave ", timeout=60000)
        before = browser("key", name="tab", code="KeyD")["row"]["pose"]
        for _ in range(40):
            after = browser("key", name="tab", code="KeyD")["row"]["pose"]
        assert before is not None and after[0] > before[0] + 0.1, (before, after)
        browser.picture("tab", "chrome-steered")
        time.sleep(3)
        sound = browser("eval", name="tab", expression=TAP)["value"]
        write_json(output / "chrome-sound-tap.json", sound)
        assert "error" not in sound, sound
        assert sound["peak"] > 0.05 and abs(sound["hertz"] - 440) < 20, sound
        result["chrome"] = {"url": url, "pose_before": before, "pose_after": after, "sound": sound,
                            "lobby_witness_text": lobby["witness"]["ui_text"]}
    # Chrome asks every origin for /favicon.ico on its own; the page's own addresses are what must stay
    # under its path.
    served = served_requests(site_log)
    result["browser_requests"] = [row for row in served if row[0] == "/favicon.ico"]
    requests = [row for row in served if row[0] != "/favicon.ico"]
    result["requests"] = requests
    assert requests and all(path.startswith(PAGE_PATH) and status in (200, 304) for path, status in requests), requests
    for needed in ("game_bg.wasm", "sound/mix.wasm", "store/head"):
        assert any(path == PAGE_PATH + needed for path, _ in requests), (needed, requests)
    assert any(path.startswith(PAGE_PATH + "store/cas/") for path, _ in requests), requests
    result["web_bytes"] = folder_bytes(folder / "site")
    return result


def folder_bytes(folder):
    return sum(path.stat().st_size for path in Path(folder).rglob("*") if path.is_file())


# ---------------------------------------------------------------- ios


def ios_build(state, output):
    folder = isolated("ios")
    project = folder / "project"
    shutil.copytree(state["exports"]["ios"], project)
    record = json.loads((project / ".thrum-export.json").read_text())
    build = folder / "build"
    with game_away(state) as away:
        log = output / "xcodebuild.log"
        with log.open("w") as sink:
            done = subprocess.run(["xcodebuild", "-project", record["project"], "-target", record["scheme"],
                                   "-sdk", "iphonesimulator", "-configuration", "Release", f"SYMROOT={build}",
                                   "build"], cwd=project, stdout=sink, stderr=subprocess.STDOUT)
        assert done.returncode == 0 and "** BUILD SUCCEEDED **" in log.read_text(), f"xcodebuild failed: {log}"
    app = next((build / "Release-iphonesimulator").glob("*.app"))
    listing = [f"{path.stat().st_size:>12} {path.relative_to(app.parent)}" for path in sorted(app.rglob("*"))
               if path.is_file()]
    (output / "bundle-listing.txt").write_text("\n".join(listing) + "\n")
    leaks = [path.name for path in app.rglob("*") if path.is_file()
             and os.fsencode(str(Path.home())) in path.read_bytes()]
    assert not leaks, leaks
    return {"app": str(app), "bundle_identifier": record["bundle_identifier"], "app_bytes": folder_bytes(app),
            "unreachable": away}


def touch(script, lines):
    wait_for(lambda: not script.exists(), "the app reading its touch script", timeout=20)
    tmp = script.with_suffix(".writing")
    tmp.write_text("\n".join(lines) + "\n")
    tmp.rename(script)
    wait_for(lambda: not script.exists(), "the app reading its touch script", timeout=20)


def ios_live(state, output, built):
    app, bundle = Path(built["app"]), built["bundle_identifier"]
    run_folder = WORK / "ios-run"
    if run_folder.exists():
        shutil.rmtree(run_folder)
    run_folder.mkdir()
    witness, script = run_folder / "witness.json", run_folder / "touch.txt"
    log = output / "simulator.log"
    wake_display(log)
    # The simulator draws no frames while the display sleeps; hold it awake for this run only.
    with simulator_lifecycle.supervise(seconds=1500) as turn, \
            process(output / "display-hold.log", ["/usr/bin/caffeinate", "-di", "-w", str(os.getpid())], ROOT, os.environ):
        udid = turn.udid
        run(log, ["xcrun", "simctl", "install", udid, app], ROOT)
        run(log, ["xcrun", "simctl", "launch", "--terminate-running-process", udid, bundle,
                  "--thrum-ios-witness", witness, "--thrum-ios-touch-script", script], ROOT)
        try:
            lobby = wait_for(lambda: (row := read_json(witness)) and "Play alone" in row["ui_text"] and row,
                             "the lobby on the simulator", timeout=120)
            write_json(output / "ios-lobby-witness.json", lobby)
            # A touch script speaks UIKit's pixels, as winit reports a finger; the layout is in points.
            density = lobby["interface"]["viewport"].get("scale") or 1
            x, y = (axis * density for axis in button_centre(lobby, "Play alone"))
            # A press and its release in one frame never activate a button; lift on a later frame.
            # A tap that lands while the lobby is still settling is tried again.
            def in_arena():
                row = read_json(witness)
                return row and any("Wave " in line for line in row["ui_text"]) and row["pose"] is not None and row
            arena = None
            for attempt in range(3):
                touch(script, [f"down 1 {x} {y}"])
                time.sleep(0.2)
                touch(script, [f"up 1 {x} {y}"])
                try:
                    arena = wait_for(in_arena, "the arena on the simulator", timeout=15)
                    break
                except RuntimeError:
                    if attempt == 2:
                        raise
            first = simulator_capture(script, run_folder, output, "ios-arena")
            start = arena["pose"]
            width, height = (axis * density for axis in viewport(lobby))
            sx, sy = width * 0.2, height * 0.7
            touch(script, [f"down 2 {sx} {sy}"])
            for step in range(1, 9):
                touch(script, [f"move 2 {sx + 10 * density * step} {sy}"])
            samples = []

            def steered():
                row = read_json(witness)
                if not row:
                    return None
                samples.append({"tick": row["game_tick"], "pose": row["pose"], "scene": row["scene_type"]})
                return row["pose"] is not None and row["pose"][0] > start[0] + 0.5 and row

            try:
                moved = wait_for(steered, "the hero steered right by touch", timeout=20)
            finally:
                write_json(output / "ios-steer-samples.json", samples[::5] + samples[-1:])
            after = simulator_capture(script, run_folder, output, "ios-steered")
            touch(script, [f"up 2 {sx + 80 * density} {sy}"])
            write_json(output / "ios-steer.json", {"pose_before": start, "pose_after": moved["pose"],
                                                   "stick_down": [sx, sy], "stick_to": [sx + 80 * density, sy],
                                                   "units": "pixels"})
        finally:
            subprocess.run(["xcrun", "simctl", "terminate", udid, bundle], capture_output=True)
            subprocess.run(["xcrun", "simctl", "uninstall", udid, bundle], capture_output=True)
    return {"udid": udid, "pose_before": start, "pose_after": moved["pose"], "captures": [first, after]}


def button_centre(row, label):
    """The centre, in points, of the lobby's laid-out button with this label."""
    # Controls are keyed by hashes; the lobby lays its buttons out top to bottom in the order of their
    # labels, which close the witness's text after the heading.
    layout = sorted((row.get("interface") or {}).get("layout") or [], key=lambda entry: entry["origin"][::-1])
    labels = row["ui_text"][-len(layout):] if layout else []
    assert label in labels, f"no control labelled {label}: {row['ui_text']} {json.dumps(layout)[:3000]}"
    entry = layout[labels.index(label)]
    (x, y), (w, h) = entry["origin"], entry["size"]
    return x + w / 2, y + h / 2


def viewport(row):
    """The interface's size in points."""
    extent = row["interface"]["viewport"]["extent"]
    scale = row["interface"]["viewport"].get("scale") or 1
    return extent[0] / scale, extent[1] / scale


def simulator_capture(script, folder, output, label):
    target = folder / f"{label}.png"
    touch(script, [f"capture {target}"])
    meta = wait_for(lambda: read_json(target.with_suffix(".json")), f"{label} capture", timeout=30)
    shutil.copyfile(target, output / f"{label}.png")
    write_json(output / f"{label}.json", meta)
    assert target.stat().st_size > 1000, target
    return meta


# ---------------------------------------------------------------- server


def server_package(state, output):
    """The operator's package, assembled on Linux by MATCH-HOSTING's script with the export's host/ folder."""
    import match_hosting_linux as linux
    folder = isolated("server")
    host = folder / "export" / "host"
    shutil.copytree(Path(state["exports"]["server"]) / "host", host)
    image = linux.builder_image()
    with linux.linux_checkout(image, folder) as cid:
        linux.run("docker", "cp", host, f"{cid}:/export-host")
        linux.run("docker", "exec", cid, "sh", "-ec",
                  "python3 scripts/package_match_hosting.py /package --host-dir /export-host")
        (output / "linux-host-info.txt").write_text(linux.docker(
            "exec", cid, "sh", "-ec", "git rev-parse HEAD; file /package/host/host /package/host/game; ldd /package/host/host /package/host/game") + "\n")
        package = folder / "package"
        linux.run("docker", "cp", f"{cid}:/package", package)
    exported = Path(state["exports"]["server"]) / "host"
    for name in ("host", "game"):
        assert sha256(package / "host" / name) == sha256(exported / name), f"the package's host/{name} differs from the export's"
    listing = sorted(str(path.relative_to(package)) for path in package.rglob("*"))
    write_json(output / "package.json", {"listing": listing, "builder": image,
                                         "sha256": {name: sha256(exported / name) for name in ("host", "game")},
                                         "bytes": {name: (exported / name).stat().st_size for name in ("host", "game")}})
    return package


def udp_pair():
    for base in range(47400, 60000, 97):
        try:
            for port in (base, base + 1):
                with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
                    probe.bind(("127.0.0.1", port))
        except OSError:
            continue
        return base, base + 1
    raise RuntimeError("no free UDP ports for the match hosts")


def server_live(state, output, package):
    import match_hosting_linux as linux
    env = state["env"]
    outside = Path(tempfile.mkdtemp(prefix="thrum-wp27-operator-"))
    try:
        copy = outside / "package"
        shutil.copytree(package, copy, symlinks=True)
        low, high = udp_pair()
        origin = state["page"].split(PAGE_PATH)[0]
        settings = copy / ".env"
        settings.write_text(re.sub(r"^THRUM_(HTTP_PORT|UDP_BIND_IP|MATCH_PUBLIC_IP|MATCH_PORTS)=.*\n", "",
                                   settings.read_text(), flags=re.MULTILINE) + f"""
THRUM_HTTP_PORT={state["service_port"]}
THRUM_UDP_BIND_IP=127.0.0.1
THRUM_MATCH_PUBLIC_IP=127.0.0.1
THRUM_MATCH_PORTS={low}-{high}
THRUM_MATCH_ORIGINS={origin}
THRUM_MATCH_HOST_LOGS=true
THRUM_HOST_TRACE=/tmp/host-trace.jsonl
""")
        (output / "operator.env").write_text(settings.read_text())
        compose = ["docker", "compose", "-p", f"wp27-{secrets.token_hex(4)}"]
        linux.run(*compose, "up", "--build", "-d", cwd=copy)
        cid = linux.output(*compose, "ps", "-q", cwd=copy)
        try:
            platform = linux.docker("image", "inspect", "-f", "{{.Os}}/{{.Architecture}}",
                                    linux.docker("inspect", "-f", "{{.Image}}", cid))
            assert platform.startswith("linux/"), platform
            wait_for(lambda: _health(state["service_port"]), "the match service", timeout=60)
            result = server_match(state, output, cid)
            result["container_platform"] = platform
        finally:
            (output / "service.log").write_text(subprocess.run(["docker", "logs", cid], capture_output=True,
                                                               text=True).stdout)
            linux.run(*compose, "down", "--rmi", "local", cwd=copy)
    finally:
        shutil.rmtree(outside, ignore_errors=True)
    return result


def _health(port):
    try:
        import match_hosting_linux as linux
        return linux.request(port, "/health")[0] == 200
    except OSError:
        return False


def server_match(state, output, cid):
    env = state["env"]
    folder = isolated("server-play")
    app = copy_app(state, folder)
    site = copy_site(state, folder)
    with ExitStack() as stack:
        away = stack.enter_context(game_away(state))
        stack.enter_context(static_site(state, site, output / "static-server.log"))
        stack.enter_context(background_launch.native_entry())
        window_env = background_launch.with_lease(env)
        wake_display(output / "window.log")
        window = folder / "window"
        mac = mac_app(stack, output / "mac-app.log", app, window, away["profile"], window_env)
        picture(window, mac, output, "mac-lobby", has_text("Host", "Join"))
        (window / "trace.request").write_text("trace")
        tap(window, "H")
        hosting = picture(window, mac, output, "mac-invite-code", has_text("Invite code", "Copy invite link"), 180)
        lines = hosting["world"]["ui_text"]
        code = lines[lines.index("Invite code") + 1]
        assert CODE.match(code), lines
        tap(window, "Y")
        picture(window, mac, output, "mac-link-copied", has_text("Invite link copied."))
        link = subprocess.check_output(["/usr/bin/pbpaste"], text=True, timeout=5)
        assert link == state["page"] + "#" + code, (link, state["page"], code)
        (output / "clipboard-link.txt").write_text(link + "\n")

        browser = Browser(stack, WORK, output)
        opened = browser("open", name="tab", url=link)
        assert opened["url"] == link, opened
        seated = browser("until", name="tab", seated=True, text=code, timeout=180000)["row"]
        seats = [entry["seat"] for entry in seated["match"]["roster"]]
        wait_for(lambda: (rows := mac_rows(window)) and [entry["seat"] for entry in rows[max(rows)]["roster"]] == seats,
                 "the Mac roster with Chrome's seat", timeout=30)
        browser.picture("tab", "chrome-joined")
        tap(window, "F")
        browser("until", name="tab", scene="::Arena", timeout=60000)
        picture(window, mac, output, "mac-play", has_text("Wave "))
        time.sleep(30)
        browser.picture("tab", "chrome-play")
        (window / "trace.request").unlink()
        trace = output / "host-trace.jsonl"
        subprocess.run(["docker", "cp", f"{cid}:/tmp/host-trace.jsonl", trace], check=True)
        host = host_rows(trace)
        digests = [compare("mac-app", mac_rows(window), host), compare("chrome", chrome_rows(output, "tab"), host)]
        divergences = host_divergences(trace)
    write_json(output / "digest-log.json", {"host_ticks": len(host), "first_host_tick": min(host),
                                            "last_host_tick": max(host), "machines": digests,
                                            "divergences": divergences})
    assert not divergences, divergences
    for row in digests:
        assert row["mismatch_count"] == 0 and row["compared"] >= 600, row
    return {"code": code, "link": link, "compared": {row["machine"]: row["compared"] for row in digests},
            "unreachable": away}


# ---------------------------------------------------------------- entry


def lock(name, command):
    return [sys.executable, simulator_lifecycle.orchestration_script(), "lock", name, "--worktree", str(ROOT), "--",
            *map(str, command)]


def fresh(folder, keep=()):
    folder.mkdir(parents=True, exist_ok=True)
    for path in folder.iterdir():
        if path.name not in keep:
            shutil.rmtree(path) if path.is_dir() else path.unlink()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("mode", choices=("artifacts", "mac-web", "ios", "server"))
    parser.add_argument("--live", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    output = EVIDENCE / args.mode
    if args.mode == "artifacts":
        fresh(output)
        result = artifacts(output)
    elif not args.live:
        # What needs no lock first; the live part runs again under the lock it needs.
        state = load_state()
        fresh(output)
        if args.mode == "ios":
            write_json(WORK / "ios-built.json", ios_build(state, output))
        elif args.mode == "server":
            write_json(WORK / "server-package.json", {"package": str(server_package(state, output))})
        resource = "simulator" if args.mode == "ios" else "chrome"
        return subprocess.run(lock(resource, [sys.executable, __file__, args.mode, "--live"]), cwd=ROOT).returncode
    else:
        state = load_state()
        if args.mode == "mac-web":
            result = mac_web(state, output)
        elif args.mode == "ios":
            built = json.loads((WORK / "ios-built.json").read_text())
            result = {"build": built, **ios_live(state, output, built)}
        else:
            package = Path(json.loads((WORK / "server-package.json").read_text())["package"])
            result = server_live(state, output, package)
    rev = revision()
    write_json(output / "pass.json", {"revision": rev, "mode": args.mode, "pass": True, **result})
    print(f"{args.mode} passed on {rev}. Evidence under {output.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    def terminate(signum, _frame):
        raise SystemExit(128 + signum)

    signal.signal(signal.SIGTERM, terminate)
    sys.exit(main())
