#!/usr/bin/env python3
"""Build the windowless host of the launch contract's tests outside the CLI test timer.

It is built as `thrum serve` builds a game: without the SDK's default features, with
`multiplayer`. Its final artifacts get a folder of their own, so a workspace build that unifies
other features into the SDK never replaces the executable under a running case. It is started once
here, because macOS scans a new program before its first start and holds it for seconds on a busy Mac.
"""

import json
import os
from pathlib import Path
import subprocess
import sys


def main():
    root = Path(__file__).resolve().parents[3]
    sdk = (root / "tools/thrum-cli/support/sdk-package.txt").read_text().strip()
    env = dict(os.environ)
    env.setdefault("CARGO_BUILD_BUILD_DIR", str(root / "target"))
    cargo = env.get("CARGO", "cargo")
    result = subprocess.run(
        [cargo, "build", "--locked", "--offline", "--profile", "test",
         "-p", sdk, "--bin", "sdk-fixture-serve-contract",
         "--no-default-features", "--features", "multiplayer",
         "--target-dir", str(root / "target" / "serve-contract-fixture"),
         "--message-format=json"],
        text=True, stdout=subprocess.PIPE, cwd=root, env=env,
    )
    executables = []
    for line in result.stdout.splitlines():
        event = json.loads(line)
        if result.returncode and event["reason"] == "compiler-message":
            print(event["message"]["rendered"] or event["message"]["message"], file=sys.stderr)
        if (event["reason"] == "compiler-artifact"
                and event["target"]["name"] == "sdk-fixture-serve-contract"
                and event["executable"]):
            executables.append(event["executable"])
    result.check_returncode()
    if len(executables) != 1:
        raise RuntimeError(f"expected exactly one windowless host, found {executables}")
    # A player's game with no commands to read ends at once.
    subprocess.run([executables[0], "peer"], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, check=True)
    if nextest_env := os.environ.get("NEXTEST_ENV"):
        with open(nextest_env, "a", encoding="utf-8") as output:
            print(f"THRUM_SDK_SERVE_FIXTURE={executables[0]}", file=output)
    else:
        print(executables[0])


if __name__ == "__main__":
    main()
