#!/usr/bin/env python3
"""Build the SDK's real SESSION rehearsal outside the CLI test timer."""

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
    result = subprocess.run(
        [env.get("CARGO", "cargo"), "test", "--locked", "--offline",
         "-p", sdk, "--lib", "--no-default-features", "--features", "multiplayer,dev",
         "--no-run", "--message-format=json"],
        text=True, stdout=subprocess.PIPE, cwd=root, env=env,
    )
    executables = []
    for line in result.stdout.splitlines():
        event = json.loads(line)
        if result.returncode and event["reason"] == "compiler-message":
            print(event["message"]["rendered"] or event["message"]["message"], file=sys.stderr)
        if (event["reason"] == "compiler-artifact" and event["profile"]["test"]
                and event["target"]["name"] == "thrum" and event["executable"]):
            executables.append(event["executable"])
    result.check_returncode()
    if len(executables) != 1:
        raise RuntimeError(f"expected exactly one SDK rehearsal driver, found {executables}")
    if nextest_env := os.environ.get("NEXTEST_ENV"):
        with open(nextest_env, "a", encoding="utf-8") as output:
            print(f"THRUM_SDK_MATCH_DEV_FIXTURE={executables[0]}", file=output)
    else:
        print(executables[0])


if __name__ == "__main__":
    main()
