#!/usr/bin/env python3
"""Build the import-free audio mix module and run silent audio proofs."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
from datetime import datetime, timezone

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
WASM = TARGET / "wasm32-unknown-unknown/release/thrum_audio.wasm"
NATIVE = TARGET / "release/examples/audio-proof"
NODE = ROOT / "scripts/audio_module.mjs"
PAGE = ROOT / "scripts/audio_page.mjs"
FIXTURES = ROOT / "crates/thrum-audio/tests/fixtures/audio"
# The runs both mixes make, each with its retained digest beside the tests.
RUNS = ("reference", "turning")
CARGO_CHANNEL = "stable"
CARGO = ("rustup", "run", CARGO_CHANNEL, "cargo")


def run(*command, capture=False, timeout=600, env=None):
    result = subprocess.run(
        command, cwd=ROOT, text=True, check=True, timeout=timeout, env=env,
        stdout=subprocess.PIPE if capture else None,
    )
    return result.stdout.strip() if capture else None


def cargo_env():
    rustc = run("rustup", "which", "--toolchain", CARGO_CHANNEL, "rustc", capture=True)
    return dict(os.environ, RUSTC=rustc, RUSTC_WRAPPER=os.environ.get("RUSTC_WRAPPER", ""))


def build_module():
    run(*CARGO, "rustc", "--locked", "--offline", "--target-dir", TARGET,
        "-p", "thrum-audio", "--release", "--lib", "--target", "wasm32-unknown-unknown",
        "--features", "mix-module", "--crate-type", "cdylib", env=cargo_env())


def build_native():
    run(*CARGO, "build", "--locked", "--offline", "--target-dir", TARGET,
        "-p", "thrum-audio", "--release", "--example", "audio-proof", env=cargo_env())


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def metadata():
    return {
        "revision": run("git", "rev-parse", "HEAD", capture=True),
        "utc": datetime.now(timezone.utc).isoformat(),
        "host": platform.platform(),
        "rustc": run("rustup", "run", "stable", "rustc", "--version", capture=True),
        "node": run("node", "--version", capture=True),
        "wasm": str(WASM.relative_to(ROOT)),
        "wasm_sha256": sha256(WASM),
    }


def digest(name):
    return (ROOT / f"crates/thrum-audio/tests/{name}.digest").read_text().strip()


def mismatch(name, frames, actual, expected):
    original = run(NATIVE, f"{name}-bits", str(frames), capture=True).splitlines()
    observed = run("node", NODE, WASM, FIXTURES, f"{name}-bits", str(frames), capture=True).splitlines()
    for sample, (native, wasm) in enumerate(zip(original, observed)):
        if native != wasm:
            return f"frame {sample // 2}, channel {sample % 2}, native 0x{native}, wasm 0x{wasm}"
    if len(original) != len(observed):
        return f"native returned {len(original)} samples and Wasm returned {len(observed)}"
    return f"current native and Wasm bits agree at digest {actual}, retained digest is {expected}"


def module():
    build_module()
    run("node", PAGE, WASM, FIXTURES, timeout=60)
    build_native()
    data = metadata()
    data.update(target="stand_in:chrome-webgpu", imports=[], runs={})
    for name in RUNS:
        expected = digest(name)
        row = data["runs"][name] = {"retained_digest": expected, "pulls": {}, "native_pulls": {}}
        for frames in (128, 512):
            actual = run("node", NODE, WASM, FIXTURES, name, str(frames), capture=True)
            row["pulls"][frames] = actual
            native = run(NATIVE, name, str(frames), capture=True)
            row["native_pulls"][frames] = native
            if actual != expected or native != expected:
                row["first_difference"] = mismatch(name, frames, actual, expected)
                print(json.dumps(data, indent=2), flush=True)
                raise ValueError(f"the mix module's {name} digest differs")
    print(json.dumps(data, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("module",))
    parser.parse_args()
    try:
        module()
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
