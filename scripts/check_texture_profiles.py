#!/usr/bin/env python3
"""CONTENT-LOOP WP24 checks: texture profile selection, recovery, refusals and the Chrome proof.

Usage: python3 scripts/check_texture_profiles.py {selection,recovery,errors,chrome} [--output DIR]
The GPU subcommands need a Metal device (`THRUM_REQUIRE_GPU=1` is set); `chrome` needs hardware
Chrome WebGPU and writes `browser.json` to its output folder (default `tmp/wp24-chrome`).
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from rust_compiler import CHANNEL

REPO = Path(__file__).resolve().parent.parent


def env(wasm=False):
    values = dict(os.environ, THRUM_REQUIRE_GPU="1")
    if not wasm:
        return values
    # The Wasm target is installed for the compiler rust-toolchain.toml names, not a rustc found earlier on PATH.
    rustc = subprocess.run(["rustup", "which", "rustc", "--toolchain", CHANNEL], capture_output=True, text=True)
    if rustc.returncode == 0:
        values["RUSTC"] = rustc.stdout.strip()
    return values


def run(command, wasm=False, **kwargs):
    print("+", " ".join(str(part) for part in command), flush=True)
    subprocess.run(command, cwd=REPO, env=env(wasm), check=True, **kwargs)


def test(package, target, filter_):
    selector = ["--lib"] if target == "lib" else ["--test", target]
    run(["cargo", "test", "--locked", "-p", package, *selector, "--", filter_, "--nocapture"])


SUITES = {
    "selection": [
        ("thrum-render", "lib", "texture_compression"),
        ("thrum-render", "it", "device_recipe::native_portable_and_restricted_devices_on_metal"),
        ("thrum-asset", "lib", "profile_choice_orders"),
        ("thrum-asset", "lib", "profile_choice_fetched"),
        ("thrum-asset-gpu", "it", "texture_profiles::"),
    ],
    "recovery": [
        ("thrum-asset", "lib", "profile_choice_replacement"),
        ("thrum-asset-gpu", "it", "texture_profiles::"),
    ],
    "errors": [("thrum-asset-gpu", "it", "texture_profiles::")],
}


def chrome(output):
    output = (REPO / output).resolve()
    if output.exists():
        shutil.rmtree(output)
    output.mkdir(parents=True)
    stores = output / "stores"
    fixture = subprocess.run(
        ["cargo", "run", "--locked", "-q", "-p", "thrum-cook", "--example", "texture-profile-stores", "--", str(stores)],
        cwd=REPO, env=env(), check=True, capture_output=True, text=True,
    ).stdout
    (stores / "fixture.json").write_text(json.dumps(json.loads(fixture), indent=2) + "\n")
    run(["sh", "examples/v1-game/web/build.sh", "--proving"], wasm=True)
    run(["node", "scripts/texture_profiles_browser.mjs", "target/v1-game-web-proving", str(stores), str(output)])
    shutil.rmtree(stores / "source", ignore_errors=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("suite", choices=[*SUITES, "chrome"])
    parser.add_argument("--output", default="tmp/wp24-chrome")
    args = parser.parse_args()
    if args.suite == "chrome":
        chrome(args.output)
    else:
        for case in SUITES[args.suite]:
            test(*case)
    print(f"pass {args.suite}")


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode or 1)
