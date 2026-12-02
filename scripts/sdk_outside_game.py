#!/usr/bin/env python3
"""Prove the installed SDK from an isolated game and a Git copy of the candidate."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time
import tomllib

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / ".orchestrate" / "evidence" / "GAME-SDK" / "WP23"


def run(log, command, folder, env=None, expect=0):
    command = list(map(str, command))
    start = time.monotonic()
    with log.open("a") as sink:
        sink.write(f"\n$ {subprocess.list2cmdline(command)}\n")
        sink.flush()
        result = subprocess.run(command, cwd=folder, env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True)
        sink.write(result.stdout)
        sink.write(f"exit {result.returncode} after {time.monotonic() - start:.3f}s\n")
    if result.returncode != expect:
        raise RuntimeError(f"exit {result.returncode}, expected {expect}: {command}; see {log}")
    return result.stdout


def snapshot(folder):
    return {path.relative_to(folder).as_posix(): hashlib.sha256(path.read_bytes()).hexdigest()
            for path in folder.rglob("*") if path.is_file()}


@contextmanager
def process(log, command, folder, env):
    command = list(map(str, command))
    with log.open("a") as stream:
        stream.write(f"\n$ {subprocess.list2cmdline(command)}\n")
        stream.flush()
        process = subprocess.Popen(command, cwd=folder, env=env, stdout=stream,
                                   stderr=subprocess.STDOUT, start_new_session=True)
        try:
            yield process
        finally:
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGTERM)
                process.wait(timeout=10)


def isolated_path(folder):
    directory = folder / "path"
    directory.mkdir()
    rustc = Path(subprocess.check_output(
        ["rustup", "which", "--toolchain", "stable", "rustc"], text=True).strip())
    for name in ("cargo", "cargo-clippy", "clippy-driver", "rustc", "rustdoc"):
        (directory / name).symlink_to(rustc.parent / name)
    for name in ("git", "cc", "c++", "clang", "clang++", "ar", "ranlib", "xcrun", "xcode-select",
                 "install_name_tool", "strip", "ld", "sh", "make", "cmake", "pkg-config"):
        program = shutil.which(name)
        if program:
            (directory / name).symlink_to(program)
    env = dict(os.environ, PATH=str(directory), RUSTC=str(rustc),
               CARGO_PROFILE_DEV_DEBUG="0", CARGO_INCREMENTAL="0")
    env.update(CC="/usr/bin/clang", CXX="/usr/bin/clang++", RUSTC_WRAPPER="", CARGO_PROFILE_DEV_STRIP="none")
    for key in ("CARGO_BUILD_BUILD_DIR", "THRUM_SDK_STORE", "THRUM_SDK_CATALOG_JSON",
                "THRUM_CHECKED_RULES_DIGEST", "THRUM_SDK_CONTENT_JSON"):
        env.pop(key, None)
    if shutil.which("python3", path=env["PATH"]):
        raise RuntimeError("Python leaked into the isolated PATH")
    return env


def installed(folder, log):
    revision = run(log, ["git", "rev-parse", "HEAD"], ROOT).strip()
    mirror = folder / "engine.git"
    run(log, ["git", "clone", "--bare", "--local", ROOT, mirror], folder)
    source = mirror.as_uri()
    home = folder / "installed"
    home.mkdir()
    env = isolated_path(folder)
    env["THRUM_SOURCE_URL"] = source
    env["CARGO_TARGET_DIR"] = str(ROOT / "target" / "outside-game-tool")
    run(log, ["cargo", "install", "--locked", "--debug", "--git", source,
              "--rev", revision, "thrum-cli", "--root", home], folder, env)
    tool = home / "bin/thrum"
    identity = run(log, [tool, "--version"], folder, env)
    assert revision in identity
    payload = tool.read_bytes()
    assert os.fsencode(ROOT) not in payload, "installed tool embeds build checkout"
    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    cached = cargo_home / "git" / "checkouts"
    assert os.fsencode(cached) not in payload, "installed tool embeds Cargo Git checkout"
    env["CARGO_TARGET_DIR"] = str(ROOT / "target" / "sdk-outside-games")
    wasm_bindgen = shutil.which("wasm-bindgen")
    return tool, revision, env, wasm_bindgen


def make_default(folder, tool, log, env):
    for name, template in (("first", "2d"), ("second", "platformer")):
        run(log, [tool, "new", name, "--template", template], folder, env)


def prove_new(folder, log):
    tool, revision, env, _ = installed(folder, log)
    make_default(folder, tool, log, env)
    for name in ("first", "second"):
        game = folder / name
        manifest = (game / "Cargo.toml").read_text()
        assert list(tomllib.loads(manifest)["dependencies"]) == ["thrum"]
        (EVIDENCE / f"{name}-manifest.toml").write_text(manifest)
        run(log, [tool, "check"], game, env)
        run(log, ["cargo", "test"], game, env)
        data = json.loads(run(log, ["cargo", "metadata", "--locked", "--format-version", "1"],
                              game, env))
        upstream = {
            package["name"]: package["source"]
            for package in data["packages"]
            if package["name"] != name and
            (package["name"].startswith("thrum") or package["name"].startswith("wgpu-")
             and package["name"] in ("wgpu-core", "wgpu-hal"))
        }
        assert "thrum" in upstream and len(upstream) > 5
        assert all(source and source.startswith("git+") and source.endswith("#" + revision)
                   for source in upstream.values()), upstream
        (EVIDENCE / f"{name}-sources.json").write_text(json.dumps(upstream, indent=2) + "\n")
    before = snapshot(folder / "first")
    run(log, [tool, "new", "first"], folder, env, expect=1)
    assert snapshot(folder / "first") == before
    refusal = run(log, [tool, "new", "unknown", "--template", "missing"], folder, env, expect=1)
    assert "2d, platformer" in refusal and not (folder / "unknown").exists()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("proof", choices=["new", "mac-metal", "chrome-webgpu", "restart"])
    args = parser.parse_args()
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    log = EVIDENCE / f"{args.proof}.log"
    log.write_text(f"WP23 {args.proof}, {time.strftime('%Y-%m-%d %H:%M:%S %z')}\n")
    with tempfile.TemporaryDirectory(prefix="thrum-wp23-") as directory:
        folder = Path(directory).resolve()
        if args.proof == "new":
            prove_new(folder, log)
        else:
            raise RuntimeError(f"{args.proof} driver has not been finished")


if __name__ == "__main__":
    main()
