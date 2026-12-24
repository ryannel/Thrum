#!/usr/bin/env python3
"""Build before a display lease, and refuse a build inside one (PLATFORM-RUNTIME-MAC WP9).

A lease holds a run area of the shared display and the display-sleep assertion, so it must never span
a build. `thrum run` and MCP's `start` build the game before they open its window, and the tool has no
build-only command. So:

* `prebuild(command, ...)` runs the exact `thrum` command a leased step will run, before the lease, and
  stops it once its game build finishes, before it opens anything. A two-part Mac tool that acknowledges
  our offer waits for its concurrent rules check and returns by itself without starting a game. The leased
  run's build is then fresh, whatever arguments, features, digest and environment the tool chose.
* `guard(env, log)` returns the environment for the leased run. Every cargo build it starts is checked:
  until the run's first game build has finished, a cargo invocation that compiles anything is stopped and
  fails, so a site that forgot to build first fails instead of holding the display through a compile.
  Builds after that one (the tool's rebuild after a source edit, which hot-reload proofs assert on inside
  the window) are recorded, not refused.

Both work through cargo and rustc shims in a folder under /private/tmp. The tool runs cargo from the folder of
the compiler named by `RUSTC`, so pointing `RUSTC` at the rustc shim puts the cargo shim first. Every cargo
build appends one row to the log the caller names. Cargo itself sees the same compiler path as it would
without a lease, so switching between a window and an offscreen game keeps the build warm.
"""

import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
# Outside the checkout, which a sandboxed tool (scripts/sdk_publish_ready.py) may not read.
SHIMS = Path("/private/tmp") / f"thrum-lease-build-{os.getuid()}" / hashlib.sha256(str(ROOT).encode()).hexdigest()[:12]
MODE, LOG = "THRUM_LEASE_BUILD_MODE", "THRUM_LEASE_BUILD_LOG"
JOIN = "THRUM_LEASE_BUILD_JOIN"
REAL_RUSTC, REAL_CARGO = "THRUM_LEASE_BUILD_RUSTC", "THRUM_LEASE_BUILD_CARGO"
BUILDS = {"build", "run", "test", "check", "rustc", "rustdoc", "doc", "bench"}
REFUSED_EXIT = 101
COMPILING = re.compile(rb"^\s+Compiling (\S+)")


def _shims():
    SHIMS.mkdir(parents=True, exist_ok=True)
    scripts = {"lease_build.py": Path(__file__).read_text(),
               "rustc": f'#!/bin/sh\nexec "${REAL_RUSTC}" "$@"\n',
               "cargo": f'#!/bin/sh\nexec "{sys.executable}" -I "{SHIMS / "lease_build.py"}" cargo "$@"\n'}
    for name, text in scripts.items():
        path = SHIMS / name
        if not path.exists() or path.read_text() != text:
            scratch = path.with_suffix(f".{os.getpid()}")
            scratch.write_text(text)
            scratch.chmod(0o755)
            scratch.replace(path)
    return SHIMS


def _real_rustc(env):
    named = env.get(REAL_RUSTC) or env.get("RUSTC")
    if named and Path(named).parent != SHIMS:
        return named
    # Not at the top: the copy beside the shims runs where the checkout cannot be read, and is always told its compiler.
    from rust_compiler import CHANNEL
    return subprocess.check_output(["rustup", "which", "--toolchain", CHANNEL, "rustc"], text=True,
                                   env={key: value for key, value in env.items() if key != "RUSTC"}).strip()


def shim_env(env, mode, log):
    """`env` with cargo and rustc going through the shims in `mode` ("prebuild" or "lease")."""
    env = dict(os.environ if env is None else env)
    rustc = _real_rustc(env)
    cargo = Path(rustc).with_name("cargo")
    if not cargo.exists():
        cargo = Path(shutil.which("cargo", path=env.get("PATH")) or "cargo")
    shims = _shims()
    env.pop(JOIN, None)
    if mode == "prebuild":
        env[JOIN] = "offer"
    path = [part for part in env.get("PATH", os.defpath).split(os.pathsep) if part and Path(part) != shims]
    env.update({REAL_RUSTC: rustc, REAL_CARGO: str(cargo), MODE: mode, LOG: str(Path(log).resolve()),
                "RUSTC": str(shims / "rustc"), "PATH": os.pathsep.join([str(shims), *path])})
    return env


def guard(env, log):
    """The environment for a leased run: its first build must compile nothing."""
    return shim_env(env, "lease", log)


def rows(log):
    path = Path(log)
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text().splitlines() if line.strip()]


def prebuild(command, cwd, env, log, *, output=None, timeout=1800):
    """Run `command` until its game build finishes, then stop it before it opens a window.

    `command` is the leased step's own `thrum run …` (or, for MCP's start, the `thrum run` that builds
    the same binary). Returns the cargo row of the finished build."""
    env = shim_env(env, "prebuild", log)
    before = len(rows(log))
    output = Path(output or Path(log).with_suffix(".prebuild.log"))
    with output.open("a") as stream:
        stream.write(f"$ {' '.join(map(str, command))}\n")
        stream.flush()
        child = subprocess.Popen([str(part) for part in command], cwd=cwd, env=env, stdout=stream,
                                 stderr=subprocess.STDOUT, start_new_session=True)
        try:
            child.wait(timeout=timeout)
        finally:
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGKILL)
                child.wait()
    built = [row for row in rows(log)[before:] if row.get("event") == "prebuilt"]
    if not built or (built[-1].get("joined") and child.returncode):
        tail = output.read_text()[-3000:]
        why = "failed after the game build" if built else "finished no game build"
        raise RuntimeError(f"prebuild of {command} {why} (exit {child.returncode}):\n{tail}")
    return built[-1]


def check_lease(log):
    """The rows of a guarded run: every first build fresh, and none refused."""
    found = rows(log)
    leased = [row for row in found if row["mode"] == "lease"]
    refused = [row for row in leased if row.get("event") == "refused"]
    assert not refused, refused
    first = [row for row in leased if row["first"] and row["subcommand"] in BUILDS]
    assert all(not row["compiled"] for row in first), first
    return {"prebuilt": [row for row in found if row.get("event") == "prebuilt"],
            "first_builds_in_lease": first,
            "rebuilds_in_lease": [row for row in leased if not row["first"] and row["subcommand"] in BUILDS]}


def _subcommand(args):
    return next((arg for arg in args if not arg.startswith("-")), None)


def _json_output(args):
    return any(arg.startswith("--message-format=json") for arg in args) or any(
        arg == "--message-format" and value.startswith("json") for arg, value in zip(args, args[1:]))


def _game_build(row):
    if row["subcommand"] != "build" or row["rc"] != 0:
        return False
    args = row["args"]
    if "--bin" in args:
        return True
    # The two-part Mac host loads a game library. A rules probe or
    # unrelated library build must not end the prebuild or lower the guard.
    return "--lib" in args and any(
        flag == "--target-dir" and Path(directory).name == "thrum-mac-reload"
        for flag, directory in zip(args, args[1:])
    )


def _started(pid):
    """A process's start time, so a reused process ID is not the same run."""
    return subprocess.run(["/bin/ps", "-o", "lstart=", "-p", str(pid)], capture_output=True, encoding="utf-8",
                          errors="replace", check=False).stdout.strip()


def _append(log, row):
    with open(log, "a") as stream:
        stream.write(json.dumps(row) + "\n")


def cargo(args):
    """The cargo shim: run the real cargo, and record, stop or refuse its build."""
    real, mode, log = os.environ[REAL_CARGO], os.environ.get(MODE), os.environ.get(LOG)
    join = os.environ.pop(JOIN, None)
    # The shim beside this script has served its purpose once Cargo reaches us.
    # thrum-build-id tracks RUSTC. Passing our forwarding path would invalidate
    # the simulation crates on every switch between a window and offscreen.
    if os.environ.get("RUSTC") == str(Path(__file__).with_name("rustc")):
        os.environ["RUSTC"] = os.environ[REAL_RUSTC]
    sub = _subcommand(args)
    if sub not in BUILDS or not log:
        os.execv(real, [real, *args])
    parent = os.getppid()
    started = _started(parent)
    first = not any(row["parent"] == parent and row.get("parent_started") == started and _game_build(row)
                    for row in rows(log))
    row = {"time": time.time(), "mode": mode, "parent": parent, "parent_started": started, "cwd": os.getcwd(),
           "subcommand": sub,
           "args": args, "first": first, "compiled": [], "fresh": 0}
    json_output = _json_output(args)
    child = subprocess.Popen([real, *args], stdout=subprocess.PIPE if json_output else None,
                             stderr=None if json_output else subprocess.PIPE)
    stream, sink = (child.stdout, sys.stdout.buffer) if json_output else (child.stderr, sys.stderr.buffer)
    refused = False
    for line in stream:
        sink.write(line)
        sink.flush()
        if json_output:
            try:
                message = json.loads(line)
            except ValueError:
                continue
            if message.get("reason") == "compiler-artifact":
                if message.get("fresh"):
                    row["fresh"] += 1
                else:
                    row["compiled"].append(message["target"]["name"])
        elif (match := COMPILING.match(line)):
            row["compiled"].append(match.group(1).decode())
        if mode == "lease" and first and row["compiled"]:
            refused = True
            child.terminate()
            break
    rc = child.wait()
    row["rc"] = rc
    if refused:
        row.update(event="refused", rc=REFUSED_EXIT)
        _append(log, row)
        print(f"lease_build: cargo {sub} compiled {', '.join(row['compiled'])} inside a display lease before "
              "the run's first build finished; build before the lease (scripts/lease_build.py prebuild)",
              file=sys.stderr, flush=True)
        sys.exit(REFUSED_EXIT)
    if mode == "prebuild" and _game_build(row):
        # A two-part tool may need to finish a concurrent rules check. Only
        # that direct parent can accept the offer for its own game library.
        row["event"] = "prebuilt"
        if join == str(parent) and "--lib" in args and "--bin" not in args:
            row["joined"] = True
            _append(log, row)
            sys.exit(0)
        _append(log, row)
        os.kill(parent, signal.SIGKILL)
        sys.exit(0)
    row["event"] = "build" if first else "rebuild"
    _append(log, row)
    sys.exit(rc)


USAGE = """usage: lease_build.py prebuild -- COMMAND...
  Run a `thrum run …` COMMAND in the current folder until its game is built, then stop it before it
  opens a window, so the same command under scripts/background_launch.py builds nothing in its lease."""


if __name__ == "__main__":
    if sys.argv[1:2] == ["cargo"]:
        cargo(sys.argv[2:])
    if sys.argv[1:3] == ["prebuild", "--"] and sys.argv[3:]:
        log = ROOT / "tmp/lease-build" / f"prebuild-{os.getpid()}.jsonl"
        log.parent.mkdir(parents=True, exist_ok=True)
        row = prebuild(sys.argv[3:], Path.cwd(), None, log)
        print(f"built: cargo {' '.join(row['args'])} ({len(row['compiled'])} compiled, {row['fresh']} fresh)")
        sys.exit(0)
    sys.exit(USAGE)
