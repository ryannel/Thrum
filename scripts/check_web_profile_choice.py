#!/usr/bin/env python3
"""PLATFORM-RUNTIME-WEB WP4.2: hosted engine clients learn their profile choice in hardware Chrome.

Usage: python3 scripts/check_web_profile_choice.py [--output DIR]
Builds CONTENT-LOOP WP24's fixture stores and the proving page, then drives two engine clients
hosted through thrum_app::web (one without the compressed-texture opt-in, one with it through
PageGame) across real device loss, restores with fewer families, a failed attempt and its
retry, a named loader refusal and a 404. Writes `browser.json` to the output folder (default
`tmp/web-profile-choice`). Needs hardware Chrome WebGPU; take the `chrome` lock.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--output", default="tmp/web-profile-choice")
    args = parser.parse_args()
    output = (REPO / args.output).resolve()
    if output.exists():
        shutil.rmtree(output)
    output.mkdir(parents=True)
    stores = output / "stores"
    fixture = subprocess.run(
        ["cargo", "run", "--locked", "-q", "-p", "thrum-cook", "--example", "texture-profile-stores", "--", str(stores)],
        cwd=REPO, check=True, capture_output=True, text=True,
    ).stdout
    (stores / "fixture.json").write_text(json.dumps(json.loads(fixture), indent=2) + "\n")
    # The page script picks the compiler that has the Wasm target itself.
    env = dict(os.environ)
    env.pop("RUSTC", None)
    subprocess.run(["sh", "examples/v1-game/web/build.sh", "--proving"], cwd=REPO, env=env, check=True)
    web = Path(env.get("THRUM_V1_WEB_OUTPUT") or Path(env.get("CARGO_TARGET_DIR") or REPO / "target") / "v1-game-web-proving")
    subprocess.run(
        ["node", "scripts/web_profile_choice_browser.mjs", str(web), str(stores), str(output)],
        cwd=REPO, check=True,
    )
    shutil.rmtree(stores / "source", ignore_errors=True)
    print(f"pass {output / 'browser.json'}")


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode or 1)
