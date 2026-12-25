#!/usr/bin/env python3
"""Cook RENDER-2D WP9's proof sheet once per Nextest run, outside the case timer.

The Metal device case `sprite_looks_on_metal` reads the cooked catalog and store this writes,
through `THRUM_SPRITE_LOOKS_COOKED`. Building the cooker in a clean checkout takes longer than
one case may run, so it is built here with the `test` profile and the features of `dev-features`, as
the case's own build was, which has already compiled what it needs.
"""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys


def main():
    root = Path(__file__).resolve().parents[3]
    fixture = root / "crates/thrum/tests/fixtures/sprite_looks"
    env = dict(os.environ)
    cargo = env.get("CARGO", "cargo")
    built = subprocess.run(
        [cargo, "build", "--locked", "--offline", "--profile", "test", "-p", "thrum-cook",
         "-p", "dev-features", "--bin", "thrum-cook", "--message-format=json"],
        text=True, stdout=subprocess.PIPE, cwd=root, env=env,
    )
    executables = []
    for line in built.stdout.splitlines():
        event = json.loads(line)
        if built.returncode and event["reason"] == "compiler-message":
            print(event["message"]["rendered"] or event["message"]["message"], file=sys.stderr)
        if (event["reason"] == "compiler-artifact" and event["target"]["name"] == "thrum-cook"
                and event["executable"]):
            executables.append(event["executable"])
    built.check_returncode()
    if len(executables) != 1:
        raise RuntimeError(f"expected exactly one cooker, found {executables}")
    target = Path(env.get("CARGO_TARGET_DIR", root / "target"))
    if not target.is_absolute():
        target = root / target
    cooked = target / "sprite-looks-fixture"
    if cooked.exists():
        shutil.rmtree(cooked)
    cooked.mkdir(parents=True)
    catalog = subprocess.run([executables[0], "sdk-catalog", str(fixture)], check=True,
                             stdout=subprocess.PIPE, cwd=root)
    (cooked / "catalog.json").write_bytes(catalog.stdout)
    subprocess.run([executables[0], "cook", str(fixture), str(cooked / "store")], check=True,
                   stdout=subprocess.DEVNULL, cwd=root)
    if nextest_env := os.environ.get("NEXTEST_ENV"):
        with open(nextest_env, "a", encoding="utf-8") as output:
            print(f"THRUM_SPRITE_LOOKS_COOKED={cooked}", file=output)
    else:
        print(cooked)


if __name__ == "__main__":
    main()
