#!/usr/bin/env python3
"""Prove that a repeat `thrum` command of an unchanged outside game compiles nothing (GAME-SDK WP45).

The installed tool runs each command twice in a row in games made with `thrum new`. A `cargo` stand-in,
which the tool finds beside the compiler it is given, runs the real Cargo with `CARGO_TERM_VERBOSE` so
Cargo names every unit it finds fresh or dirty, and records each call. It ends the tool as soon as a
game build finishes, so no window opens. The record lists, per command and game, the units each run
compiled, its wall time and the Mac's load. The check fails when a second run compiled anything.
"""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time

import sdk_outside_game as outside

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / ".orchestrate" / "evidence" / "GAME-SDK" / "WP45"

# (game, template, commands); each command runs twice in a row.
PLAN = [
    ("repeat-2d", "2d", [["check"], ["run"], ["run", "--web"]]),
    ("repeat-platformer", "platformer", [["check"], ["run"]]),
    ("repeat-top-down", "top-down", [["check"], ["run"]]),
    ("repeat-multiplayer", "multiplayer", [["check"], ["run"], ["serve"]]),
]

# Cargo's verbose status lines for work done on a unit.
WORK = re.compile(r"^\s*(Compiling|Checking|Documenting|Building|Running)\s+(.*)$")
FRESH = re.compile(r"^\s*Fresh\s+(.*)$")
DIRTY = re.compile(r"^\s*Dirty\s+(.*)$")

CARGO_STAND_IN = r'''#!{python} -I
"""Cargo stand-in for sdk_repeat_run.py: records each call and stops the tool after a game build."""
import json, os, re, signal, subprocess, sys, time
record = os.environ["SDK_REPEAT_RECORD"]
arguments = sys.argv[1:]
watched = ("RUSTC_BOOTSTRAP", "RUSTC_WRAPPER", "RUSTDOC", "THRUM_WEB_RULES_PROBE", "CARGO_TARGET_DIR")
env = dict(os.environ, CARGO_TERM_VERBOSE="true", CARGO_TERM_COLOR="never", CARGO_TERM_PROGRESS_WHEN="never")
start = time.monotonic()
child = subprocess.Popen([{cargo!r}] + arguments, env=env, stderr=subprocess.PIPE)
lines = []
for raw in child.stderr:
    sys.stderr.buffer.write(raw)
    sys.stderr.buffer.flush()
    lines.append(raw.decode(errors="replace").rstrip("\n"))
code = child.wait()
subcommand = next((a for a in arguments if not a.startswith("-")), "")
row = {{"arguments": arguments, "subcommand": subcommand, "exit": code,
        "seconds": round(time.monotonic() - start, 3),
        "env": {{key: os.environ[key] for key in watched if key in os.environ}},
        "stderr": lines}}
with open(record, "a") as sink:
    sink.write(json.dumps(row) + "\n")
if subcommand == "build" and os.environ.get("SDK_REPEAT_STOP_AFTER_BUILD") == "1":
    # The command's game build is over: stop the tool before it opens a window or serves.
    os.kill(os.getppid(), signal.SIGKILL)
sys.exit(code)
'''


def stand_in_folder(folder, env):
    """A folder holding the stable toolchain's rustc and a recording cargo, which the tool puts first on PATH."""
    shim = folder / "toolchain"
    shim.mkdir()
    rustc = Path(subprocess.check_output(
        ["rustup", "which", "--toolchain", "stable", "rustc"], text=True).strip())
    for name in ("rustc", "rustdoc", "cargo-clippy", "clippy-driver"):
        (shim / name).symlink_to(rustc.parent / name)
    cargo = shim / "cargo"
    cargo.write_text(CARGO_STAND_IN.format(python=sys.executable, cargo=str(rustc.parent / "cargo")))
    cargo.chmod(0o755)
    env["RUSTC"] = str(shim / "rustc")
    return shim


def summarise(row):
    work, fresh, dirty = [], 0, []
    for line in row["stderr"]:
        if match := WORK.match(line):
            verb, rest = match.groups()
            # `Running` also reports the tool's own rustc lines; keep the unit's first word.
            work.append(f"{verb} {rest.split(' `')[0][:160]}")
        elif FRESH.match(line):
            fresh += 1
        elif match := DIRTY.match(line):
            dirty.append(match.group(1)[:240])
    return {"cargo": " ".join(row["arguments"][:8]), "subcommand": row["subcommand"],
            "exit": row["exit"], "seconds": row["seconds"], "env": row["env"],
            "fresh": fresh, "work": work, "dirty": dirty}


class Load:
    """Samples the one-minute load average while a command runs."""

    def __init__(self):
        self.samples, self.stop = [os.getloadavg()[0]], threading.Event()
        self.thread = threading.Thread(target=self.sample, daemon=True)
        self.thread.start()

    def sample(self):
        while not self.stop.wait(1.0):
            self.samples.append(os.getloadavg()[0])

    def end(self):
        self.stop.set()
        self.thread.join()
        return {"start": round(self.samples[0], 2), "max": round(max(self.samples), 2),
                "mean": round(sum(self.samples) / len(self.samples), 2), "cpus": os.cpu_count()}


def run_once(log, tool, game, command, env, record):
    if record.exists():
        record.unlink()
    run_env = dict(env, SDK_REPEAT_RECORD=str(record), SDK_REPEAT_STOP_AFTER_BUILD="1")
    load = Load()
    start = time.monotonic()
    with log.open("a") as sink:
        sink.write(f"\n$ (in {game.name}) thrum {' '.join(command)}\n")
        sink.flush()
        result = subprocess.run([str(tool), *command], cwd=game, env=run_env, stdout=sink,
                                stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, timeout=3600)
    seconds = round(time.monotonic() - start, 3)
    rows = [json.loads(line) for line in record.read_text().splitlines()] if record.exists() else []
    builds = [row for row in rows if row["subcommand"] == "build"]
    expected = -signal.SIGKILL if command[0] in ("run", "serve") else 0
    if result.returncode != expected or (command[0] != "check" and not builds):
        raise RuntimeError(f"thrum {' '.join(command)} in {game.name} ended {result.returncode}, "
                           f"expected {expected} after a game build; see {log}")
    calls = [summarise(row) for row in rows]
    return {"seconds": seconds, "load": load.end(), "calls": calls,
            "compiled": [unit for call in calls for unit in call["work"]]}


def binding_generator(log, game, env, folder):
    """Put the wasm-bindgen matching this game's fresh resolution first on the tool's PATH."""
    resolved = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--filter-platform", "wasm32-unknown-unknown"],
        cwd=game, env=env, text=True, stderr=subprocess.DEVNULL))
    (version,) = {p["version"] for p in resolved["packages"] if p["name"] == "wasm-bindgen"}
    command = folder / "path" / "wasm-bindgen"
    if command.exists() and subprocess.run([command, "--version"], capture_output=True,
                                           text=True).stdout.split()[1:2] == [version]:
        return
    # Cached outside the scratch folder, by version, so later proofs reuse it.
    install = Path(tempfile.gettempdir()) / "thrum-binding-generators" / version
    binary = install / "bin/wasm-bindgen"
    if not binary.is_file():
        setup = dict(os.environ, CARGO_TARGET_DIR=str(install.parent / "build"))
        outside.run(log, ["cargo", "install", "--locked", "--debug", "--version", f"={version}",
                          "--root", install, "--bin", "wasm-bindgen", "wasm-bindgen-cli"], folder, setup)
    command.unlink(missing_ok=True)
    shutil.copy2(binary, command)


def refusal(log, tool, game, env, folder):
    """A copied multiplayer game whose root gains a macro that emits `fn rules` is refused."""
    copy = folder / "repeat-multiplayer-refused"
    if copy.exists():
        shutil.rmtree(copy)
    shutil.copytree(game, copy, ignore=shutil.ignore_patterns("target"))
    root = copy / "src/lib.rs"
    lines = root.read_text().splitlines(keepends=True)
    insert = len(lines)
    lines += ["\nmacro_rules! emit_rules {\n", "    () => {\n",
              "        #[allow(dead_code)]\n", "        fn rules() {}\n", "    };\n", "}\n",
              "emit_rules!();\n"]
    root.write_text("".join(lines))
    run_env = dict(env, CARGO_TARGET_DIR=str(folder / "targets" / copy.name),
                   SDK_REPEAT_RECORD=str(folder / "refusal.jsonl"))
    output = outside.run(log, [tool, "check"], copy, run_env, expect=1)
    found = re.search(r"(\S+\.rs):(\d+): root item rules conflicts with the rules module\. Give it another name\.",
                      output)
    if not found or Path(found.group(1)).name != "lib.rs" or int(found.group(2)) <= insert:
        raise AssertionError(f"root-name refusal missing its file, line or words: {output!r}")
    passed = outside.run(log, [tool, "check"], game, dict(env, SDK_REPEAT_RECORD=str(folder / "after.jsonl")))
    return {"refused": found.group(0).replace(str(folder), "<scratch>"), "unchanged_game_after": passed.strip()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--keep", type=Path, help="reuse or keep this scratch folder (for iterating)")
    parser.add_argument("--tool", type=Path, help="use this thrum binary instead of installing HEAD's")
    parser.add_argument("--only", help="run only this template")
    args = parser.parse_args()
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    log = EVIDENCE / "sdk-repeat-run.log"
    log.write_text(f"WP45 repeat runs, {time.strftime('%Y-%m-%d %H:%M:%S %z')}\n")
    if args.keep:
        args.keep.mkdir(parents=True, exist_ok=True)
        scratch = None
        folder = args.keep.resolve()
    else:
        scratch = tempfile.TemporaryDirectory(prefix="thrum-wp45-")
        folder = Path(scratch.name).resolve()
    try:
        state = folder / "installed.json"
        if state.exists():
            saved = json.loads(state.read_text())
            tool, revision, env = Path(saved["tool"]), saved["revision"], saved["env"]
        else:
            for stale in ("path", "installed", "cargo-home", "engine.git", "toolchain"):
                path = folder / stale
                if path.is_symlink() or path.is_file():
                    path.unlink()
                elif path.exists():
                    shutil.rmtree(path)
            tool, revision, env, _ = outside.installed(folder, log)
            stand_in_folder(folder, env)
            state.write_text(json.dumps({"tool": str(tool), "revision": revision, "env": env}))
        if args.tool:
            tool = args.tool.resolve()
        identity = subprocess.run([str(tool), "--version"], env=env, capture_output=True, text=True).stdout.strip()
        report = {"revision": revision, "tool": identity, "cargo": subprocess.check_output(
            [str(Path(env["RUSTC"]).parent / "rustc"), "--version"], text=True).strip(), "games": {}}
        failures = []
        for name, template, commands in PLAN:
            if args.only and template != args.only:
                continue
            game = folder / name
            if not game.exists():
                outside.run(log, [tool, "new", name, "--template", template], folder, env)
            game_env = dict(env, CARGO_TARGET_DIR=str(folder / "targets" / name))
            results = report["games"][template] = {}
            for command in commands:
                label = " ".join(command)
                if "--web" in command:
                    binding_generator(log, game, game_env, folder)
                runs = []
                for attempt in (1, 2):
                    record = folder / f"{name}-{label.replace(' ', '_')}-{attempt}.jsonl"
                    runs.append(run_once(log, tool, game, command, game_env, record))
                results[label] = {"first": runs[0], "second": runs[1]}
                inspected = [any(call["subcommand"] == "rustdoc" for call in run["calls"]) for run in runs]
                results[label]["root_inspection_ran"] = inspected
                if runs[1]["compiled"]:
                    failures.append(f"{template} `thrum {label}` second run compiled: {runs[1]['compiled'][:12]}")
                if template == "multiplayer" and command == ["check"] and not all(inspected):
                    failures.append("multiplayer `thrum check` did not inspect the root module in both runs")
                print(f"{template:12} thrum {label:10} first {runs[0]['seconds']:8.1f}s "
                      f"{len(runs[0]['compiled']):4} compiled | second {runs[1]['seconds']:7.1f}s "
                      f"{len(runs[1]['compiled']):3} compiled", flush=True)
            if template == "multiplayer":
                results["refusal"] = refusal(log, tool, game, env, folder)
                print(f"multiplayer refusal: {results['refusal']['refused']}", flush=True)
        report["failures"] = failures
        (EVIDENCE / "sdk-repeat-run.json").write_text(json.dumps(report, indent=1) + "\n")
        if failures:
            print("\n".join(failures), file=sys.stderr)
            return 1
        print(f"every second run compiled nothing; record {EVIDENCE.relative_to(ROOT)}/sdk-repeat-run.json")
        return 0
    finally:
        if scratch:
            scratch.cleanup()


if __name__ == "__main__":
    sys.exit(main())
