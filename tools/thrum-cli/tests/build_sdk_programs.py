#!/usr/bin/env python3
"""Find the SDK programs that this package's tests start, and build them when no check has.

`./dev check` builds each of them anyway. Those with the dev link are in its build of the tests behind a
feature, whose folder and Cargo arguments it gives in THRUM_FEATURE_BUILD. Asking Cargo for that build again
waits for it and compiles nothing. Those without are in the workspace's own build, which ends before this
starts. On its own, this builds both kinds in the workspace's folder.

Each is started once here, because macOS scans a new program before its first start and holds it for seconds
on a busy Mac.
"""

import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[3]
SDK = (ROOT / "tools/thrum-cli/support/sdk-package.txt").read_text().strip()
PLAIN = {"sdk-fixture-dev-link": "THRUM_SDK_PLAIN", "sdk-fixture-serve-contract": "THRUM_SDK_SERVE"}
DEV = {
    "sdk-fixture-dev-link-enabled": "THRUM_SDK_DEV",
    "sdk-fixture-playtest": "THRUM_SDK_PLAYTEST",
    "sdk-fixture-explore": "THRUM_SDK_EXPLORE",
}
# The SDK's own unit tests, one of which plays a match for `thrum mcp`.
TESTS = "THRUM_SDK_TESTS"


def programs(command, env):
    """The programs that one Cargo command makes, by the variable that names each to the tests."""
    cargo = [os.environ.get("CARGO", "cargo"), *command, "--locked", "--offline", "--message-format=json"]
    built = subprocess.run(cargo, text=True, stdout=subprocess.PIPE, cwd=ROOT, env=env)
    found = {}
    for event in map(json.loads, filter(None, built.stdout.splitlines())):
        if built.returncode and event["reason"] == "compiler-message":
            print(event["message"]["rendered"] or event["message"]["message"], file=sys.stderr)
        if event["reason"] != "compiler-artifact" or not event["executable"]:
            continue
        target = event["target"]
        if event["profile"]["test"]:
            variable = TESTS if "lib" in target["kind"] and target["name"] == SDK.replace("-", "_") else None
        else:
            variable = (PLAIN | DEV).get(target["name"])
        if variable:
            found[variable] = event["executable"]
    built.check_returncode()
    return found


def every_program():
    env = dict(os.environ)
    if given := env.pop("THRUM_FEATURE_BUILD", None):
        folder, *arguments = given.splitlines()
        workspace = Path(env.get("CARGO_TARGET_DIR") or ROOT / "target") / "debug"
        found = programs(["test", "--no-run", *arguments], env | {"CARGO_TARGET_DIR": folder})
        # That build has these too, with the dev link in them.
        return found | {variable: str(workspace / name) for name, variable in PLAIN.items()}
    build = ["build", "--profile", "test", "-p", SDK]
    bins = lambda names: [part for name in names for part in ("--bin", name)]
    # The features with which `./dev check` builds the SDK in this folder, and with which `./dev quick` does.
    workspace = ["-p", "dev-features"]
    lines = [*workspace, "--features", "dev-features/lines"]
    return (programs([*build, *bins(PLAIN), *workspace], env)
            | programs([*build, *bins(DEV), *lines], env)
            | programs(["test", "--no-run", "-p", SDK, "--lib", *lines], env))


def main():
    found = every_program()
    wanted = {*PLAIN.values(), *DEV.values(), TESTS}
    if missing := wanted - set(found):
        raise RuntimeError(f"Cargo built no program for {', '.join(sorted(missing))}")
    for variable, path in found.items():
        # With no commands to read, each ends at once.
        arguments = {TESTS: ["--list"], "THRUM_SDK_SERVE": ["peer"]}.get(variable, [])
        subprocess.run([path, *arguments], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL, timeout=60)
    lines = "".join(f"{variable}={path}\n" for variable, path in sorted(found.items()))
    if nextest_env := os.environ.get("NEXTEST_ENV"):
        with open(nextest_env, "a", encoding="utf-8") as output:
            output.write(lines)
    else:
        print(lines, end="")


if __name__ == "__main__":
    main()
