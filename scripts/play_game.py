#!/usr/bin/env python3
"""Check and play the current Thrum game."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

import game_rules
import play_catalog


def game_package(directory):
    info = game_rules.metadata(directory)
    matches = [package for package in info["packages"]
               if Path(package["manifest_path"]).parent == directory]
    if len(matches) != 1:
        raise ValueError("run cargo play from the game folder")
    return matches[0], Path(info["target_directory"])


def binary(package):
    choices = [target["name"] for target in package["targets"] if "bin" in target["kind"]]
    if len(choices) == 1:
        return choices[0]
    if package.get("default_run") in choices:
        return package["default_run"]
    raise ValueError("the game must declare one binary or set default-run")


def launch(package, directory, digest, args, assets, inventory):
    executable = binary(package)
    environment = dict(play_catalog.cargo_environment(), THRUM_CHECKED_RULES_DIGEST=digest)
    if assets:
        environment["THRUM_SDK_STORE"] = str(assets[2])
        environment["THRUM_SDK_CATALOG_JSON"] = inventory
    if args.web:
        environment["THRUM_SDK_CONTENT_JSON"] = play_catalog.content_bundle(directory)
    command = ["cargo", "build", "--locked", "--offline", "-p", package["name"], "--bin", executable,
               "--message-format=json-render-diagnostics"]
    if args.web:
        command.extend(["--target", "wasm32-unknown-unknown"])
    result = subprocess.run(command, cwd=directory, env=environment, text=True,
                            stdout=subprocess.PIPE, check=True)
    artifacts = [json.loads(line) for line in result.stdout.splitlines()]
    entry, = (artifact for artifact in artifacts
              if artifact["reason"] == "compiler-artifact"
              and artifact["package_id"] == package["id"]
              and artifact["target"]["name"] == executable
              and "bin" in artifact["target"]["kind"])
    if args.web:
        from play_web import serve
        wasm = next(Path(path) for path in entry["filenames"] if path.endswith(".wasm"))
        with play_catalog.watching(assets) as store:
            serve(wasm, store, args.scene)
        return
    command = [entry["executable"]]
    if args.shot:
        command.extend(["--thrum-shot", str(args.shot.resolve())])
    if args.capture_fixed:
        command.extend(["--thrum-fixed", str(args.capture_fixed.resolve())])
    if args.capture_realtime:
        command.extend(["--thrum-realtime", str(args.capture_realtime.resolve())])
    if args.shot_size:
        command.extend(["--thrum-shot-size", args.shot_size])
    if args.shot_witness:
        command.extend(["--thrum-shot-witness", str(args.shot_witness.resolve())])
    if args.capture_plan:
        command.extend(["--thrum-capture-plan", str(args.capture_plan.resolve())])
    if args.window_witness:
        command.extend(["--thrum-window-witness", str(args.window_witness.resolve())])
    if args.window_pointer_proof:
        command.extend(["--thrum-window-pointer-proof", str(args.window_pointer_proof.resolve())])
    if args.scene:
        command.extend(["--thrum-scene", args.scene])
    with play_catalog.watching(assets if not args.shot else None):
        subprocess.run(command, cwd=directory, env=environment, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--web", action="store_true")
    mode.add_argument("--shot", type=Path)
    parser.add_argument("--scene")
    parser.add_argument("--capture-fixed", type=Path, help=argparse.SUPPRESS)
    parser.add_argument("--capture-realtime", type=Path, help=argparse.SUPPRESS)
    parser.add_argument("--capture-plan", type=Path, help=argparse.SUPPRESS)
    window = parser.add_mutually_exclusive_group()
    window.add_argument("--window-witness", type=Path, help=argparse.SUPPRESS)
    window.add_argument("--window-pointer-proof", type=Path, help=argparse.SUPPRESS)
    parser.add_argument("--shot-size", help=argparse.SUPPRESS)
    parser.add_argument("--shot-witness", type=Path, help=argparse.SUPPRESS)
    parser.add_argument("--message-format", choices=["text", "json"], default="text")
    args = parser.parse_args()
    directory = Path.cwd().resolve()
    try:
        package, target = game_package(directory)
        assets, inventory = play_catalog.prepare(directory, target / "sdk" / package["name"], args.check)
        if assets:
            os.environ["THRUM_SDK_STORE"] = str(assets[2])
            os.environ["THRUM_SDK_CATALOG_JSON"] = inventory
        digest = game_rules.check(directory, validate_startup=True)
        if args.check:
            if args.message_format == "json":
                print(json.dumps({"reason": "rules-check", "digest": digest, "success": True}))
            else:
                print(f"Checked rules {digest}")
        else:
            launch(package, directory, digest, args, assets, inventory)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        if args.message_format == "json":
            diagnostic = error.diagnostic if isinstance(error, play_catalog.CatalogError) else {"message": str(error)}
            print(json.dumps({"reason": "startup-refused", **diagnostic}))
        else:
            print(f"Cargo play: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
