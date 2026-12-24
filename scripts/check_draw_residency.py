#!/usr/bin/env python3
"""COOKED-DRAW WP7 checks: the submitted generation's sampled texture total.

Usage: python3 scripts/check_draw_residency.py {cpu,mac,chrome} [--output DIR]
`cpu` checks the production count against hand-derived mip totals. `mac` needs a Metal device
(`THRUM_REQUIRE_GPU=1` is set) and runs the residency part of the texture device case. `chrome`
needs hardware Chrome WebGPU, builds the draw-probe page and writes `browser.json` to its output
folder (default `tmp/wp7-chrome`).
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


def env(extra=None, wasm=False):
    values = dict(os.environ, THRUM_REQUIRE_GPU="1", **(extra or {}))
    if wasm:
        # The Wasm target is installed for the compiler rust-toolchain.toml names, not a rustc found earlier on PATH.
        rustc = subprocess.run(["rustup", "which", "rustc", "--toolchain", CHANNEL], capture_output=True, text=True)
        if rustc.returncode == 0:
            values["RUSTC"] = rustc.stdout.strip()
    return values


def run(command, extra=None, wasm=False, **kwargs):
    print("+", " ".join(str(part) for part in command), flush=True)
    return subprocess.run(command, cwd=REPO, env=env(extra, wasm), check=True, **kwargs)


def nextest(selector, filter_, extra=None):
    run(["cargo", "nextest", "run", "--locked", "--offline", "-p", "thrum-asset-gpu", *selector,
         "--no-capture", "--no-tests=fail", "-E", filter_], extra)


def chrome(output):
    output = (REPO / output).resolve()
    if output.exists():
        shutil.rmtree(output)
    output.mkdir(parents=True)
    stores = output / "stores"
    fixture = run(["cargo", "run", "--locked", "--offline", "-q", "-p", "thrum-cook", "--example", "draw-residency-store",
                   "--", str(stores)], capture_output=True, text=True).stdout
    (stores / "fixture.json").write_text(json.dumps(json.loads(fixture), indent=2) + "\n")
    target = os.environ.get("CARGO_TARGET_DIR", str(REPO / "target"))
    cargo_target = Path(target) / "v1-game-draw-probe"
    run(["rustup", "run", CHANNEL, "cargo", "build", "-p", "v1-game", "--lib", "--release", "--target",
         "wasm32-unknown-unknown", "--locked", "--offline", "--target-dir", str(cargo_target), "--features", "draw-probe"],
        wasm=True)
    web = output / "web"
    bindgen = shutil.which("wasm-bindgen") or str(Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "bin/wasm-bindgen")
    run([bindgen, "--target", "web", "--out-dir", str(web),
         str(cargo_target / "wasm32-unknown-unknown/release/v1_game.wasm")])
    run(["node", "scripts/draw_residency_browser.mjs", str(web), str(stores / "store"), str(stores / "fixture.json"), str(output)])
    shutil.rmtree(stores / "source", ignore_errors=True)
    shutil.rmtree(web, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("suite", choices=["cpu", "mac", "chrome"])
    parser.add_argument("--output", default="tmp/wp7-chrome")
    args = parser.parse_args()
    if args.suite == "cpu":
        nextest(["--features", "draw-probe", "--lib"], "test(/^sampled_bytes::tests::/)")
    elif args.suite == "mac":
        nextest(["--features", "draw-probe", "--test", "it"], "test(=texture_profiles::texture_profiles_select_recover_and_refuse_on_metal)",
                {"THRUM_TEXTURE_PARTS": "residency"})
    else:
        chrome(args.output)
    print(f"pass {args.suite}")


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode or 1)
