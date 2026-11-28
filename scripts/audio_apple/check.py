#!/usr/bin/env python3
"""AUDIO WP3 silent Mac/Remote I/O proofs. Run the simulator case under its repository lock."""

import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import time

ROOT = Path.cwd().resolve()
SOURCES = Path(__file__).resolve().parent
EVIDENCE = ROOT / ".orchestrate" / "evidence" / "AUDIO" / "WP3"
SCRATCH = ROOT / "tmp" / "audio-wp3"
IDENTITY = "org.thrum.audio.wp3"


def run(*cmd, env=None, capture=False):
    result = subprocess.run(
        cmd, env=env, check=True, text=True, stdout=subprocess.PIPE if capture else None
    )
    return result.stdout.strip() if capture else None


def read_rust_artifacts(target, cargo, rustc):
    args = [cargo, "build", "--offline", "--locked", "--release", "--lib",
            "-p", "thrum-audio", "--target", target, "--message-format=json-render-diagnostics"]
    env = os.environ | {
        "CARGO_TARGET_DIR": str(SCRATCH / "cargo"),
        "RUSTC": str(rustc),
        "RUSTC_WRAPPER": "",
        "RUSTC_WORKSPACE_WRAPPER": "",
    }
    output = run(*args, capture=True, env=env)
    names = {"thrum_audio", "thrum_audio_format", "objc2_core_audio"}
    artifacts = {}
    deps = set()
    for line in output.splitlines():
        item = json.loads(line)
        if item["reason"] == "compiler-message":
            print(item["message"]["rendered"], file=sys.stderr, end="")
        if item["reason"] == "compiler-artifact":
            name = item["target"]["name"]
            libraries = [Path(f) for f in item["filenames"] if f.endswith(".rlib")]
            deps.update(library.parent for library in libraries)
            if name in names and libraries:
                artifacts[name] = str(libraries[0])
    return [value for path in sorted(deps) for value in ("-L", f"dependency={path}")] + [
        value for name, path in sorted(artifacts.items()) for value in ("--extern", f"{name}={path}")
    ]


def compile_probe(target, destination, crate_type):
    # Cargo otherwise resolves rustc from PATH, which can select Homebrew's
    # compiler even when rustup selected Cargo from the stable toolchain.
    rustc = Path(run("rustup", "which", "--toolchain", "stable", "rustc", capture=True))
    cargo = rustc.with_name("cargo")
    args = read_rust_artifacts(target, cargo, rustc)
    run(rustc, SOURCES / "probe.rs", "--edition=2024",
        "--target", target, "--crate-type", crate_type, "-C", "opt-level=3", *args,
        "-o", destination, env=os.environ | {"THRUM_ROOT": str(ROOT)})


def wait_for(turn, path, witness, deadline=30):
    end = time.monotonic() + deadline
    while time.monotonic() < end:
        turn.check()
        if path.exists() and witness in path.read_text():
            return
        time.sleep(.1)
    raise RuntimeError(f"Missing {witness!r} in {path}; got {path.read_text() if path.exists() else 'no log'}")


def simulator(report, directory):
    app = SCRATCH / "ThrumAudioProof.app"
    app.mkdir(exist_ok=True)
    archive = SCRATCH / "probe-ios.a"
    compile_probe("aarch64-apple-ios-sim", archive, "staticlib")
    run("xcrun", "--sdk", "iphonesimulator", "clang", "-target", "arm64-apple-ios17.0-simulator",
        "-Wno-deprecated-declarations", "-fobjc-arc", SOURCES / "ProbeApp.m", archive,
        "-framework", "UIKit", "-framework", "Foundation", "-framework", "CoreFoundation",
        "-framework", "AudioToolbox", "-framework", "AVFAudio", "-o", app / "ThrumAudioProof")
    metadata = {
        "CFBundleExecutable": "ThrumAudioProof",
        "CFBundleIdentifier": IDENTITY,
        "CFBundleName": "Thrum Audio Proof",
        "CFBundlePackageType": "APPL",
        "CFBundleVersion": "1",
        "CFBundleShortVersionString": "1.0",
        "CFBundleSupportedPlatforms": ["iPhoneSimulator"],
        "LSRequiresIPhoneOS": True,
        "MinimumOSVersion": "17.0",
        "UIDeviceFamily": [1],
        "UILaunchScreen": {},
        "UIApplicationSceneManifest": {"UIApplicationSupportsMultipleScenes": False},
    }
    (app / "Info.plist").write_bytes(plistlib.dumps(metadata))
    run("codesign", "--force", "--sign", "-", app)
    sys.path.insert(0, str(SOURCES.parent))
    from simulator_lifecycle import supervise

    with supervise() as turn:
        run_simulator(report, directory, app, turn)
    report["shutdown_verified"] = True


def run_simulator(report, directory, app, turn):
    devices = json.loads(run("xcrun", "simctl", "list", "devices", "-j", capture=True))["devices"]
    identifier = turn.udid
    runtime, device = next(
        (runtime, device) for runtime, group in devices.items() for device in group
        if device["udid"] == identifier
    )
    report["simulator"] = {"runtime": runtime, **device}

    def sim(*args, capture=False, check=True):
        result = turn.run(["xcrun", "simctl", *args], capture=capture, check=check)
        return result.stdout.strip() if capture else None

    sim("install", identifier, app)
    container = Path(sim("get_app_container", identifier, IDENTITY, "data", capture=True))
    source = container / "Documents"
    log = source / "probe.log"
    log.unlink(missing_ok=True)
    try:
        initial = sim("launch", "--terminate-running-process", identifier, IDENTITY, capture=True)
        report["initial_launch"] = initial
        scenarios = [
            ("READY FOR UIKIT BACKGROUND", "UIKIT DID ENTER BACKGROUND"),
            ("READY FOR INTERRUPTED UIKIT BACKGROUND", "UIKIT BACKGROUND DURING INTERRUPTION"),
        ]
        for ready, background in scenarios:
            wait_for(turn, log, ready)
            sim("launch", identifier, "com.apple.Preferences")
            wait_for(turn, log, background)
            time.sleep(.25)
            foreground = sim("launch", identifier, IDENTITY, capture=True)
            assert initial == foreground, (initial, foreground)
            report.setdefault("foreground_launches", []).append(foreground)
        wait_for(turn, log, "PASS")
    finally:
        if source.is_dir():
            for artifact in source.iterdir():
                if artifact.name == "probe.log" or artifact.suffix == ".f32le":
                    shutil.copyfile(artifact, directory / artifact.name)
        sim("uninstall", identifier, IDENTITY, check=False)


def main(mode):
    SCRATCH.mkdir(parents=True, exist_ok=True)
    directory = EVIDENCE / mode / str(time.time_ns())
    directory.mkdir(parents=True)
    report = {
        "target": "ios-sim" if mode == "simulator" else "mac-metal",
        "commit": run("git", "rev-parse", "HEAD", capture=True),
        "working_changes": run("git", "status", "--porcelain", capture=True),
        "machine": run("sysctl", "-n", "machdep.cpu.brand_string", capture=True),
        "macOS": run("sw_vers", "-productVersion", capture=True),
        "load_start": os.getloadavg(),
    }
    print(f"Evidence: {directory}", flush=True)
    try:
        if mode == "simulator":
            simulator(report, directory)
        else:
            binary = SCRATCH / f"probe-{mode}"
            compile_probe("aarch64-apple-darwin", binary, "bin")
            run(binary, mode, directory)
        log = (directory / "probe.log").read_text()
        assert log.endswith("PASS\n"), log
        print(log, end="")
        report["pass"] = True
    finally:
        report["load_end"] = os.getloadavg()
        (directory / "metadata.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1] not in ("mac-output", "mac-lifecycle", "simulator"):
        raise SystemExit("usage: check.py mac-output|mac-lifecycle|simulator")
    main(sys.argv[1])
