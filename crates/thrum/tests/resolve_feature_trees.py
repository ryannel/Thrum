"""Resolve SDK dependency queries once per Nextest run, outside the case timers."""

from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib


def queries():
    """Common Cargo tree requests from feature_closure.rs. New requests still run directly."""
    headless = ["--no-default-features"]
    play = headless + ["--features", "play"]
    silent = headless + ["--features", "play,ui,multiplayer,dev"]
    yield []
    yield headless
    yield play
    for target in ("aarch64-apple-darwin", "wasm32-unknown-unknown", "aarch64-apple-ios"):
        base = ["--target", target]
        yield base
        yield base + silent
        if target == "aarch64-apple-ios":
            continue
        yield base + headless
        for mode in ([], headless):
            yield base + mode + ["--features", "dev"]
        yield base + headless + ["--features", "multiplayer"]
        for mode in (headless, play):
            yield base + ["--format", "{p} features={f}"] + mode
        if target == "wasm32-unknown-unknown":
            direct = base + headless + ["--depth", "1"]
            yield direct
            yield direct + ["--features", "dev"]


def main():
    sdk = Path(__file__).resolve().parents[1]
    package = tomllib.loads((sdk / "Cargo.toml").read_text())["package"]["name"]
    cargo = [os.environ.get("CARGO", "cargo"), "tree", "--locked", "--offline",
             "-p", package, "--edges", "normal", "--prefix", "none"]
    answers = [(args, subprocess.check_output(cargo + args, cwd=sdk, encoding="utf-8"))
               for args in queries()]
    # Recompute on every run. Atomic publication and a content-derived name
    # keep simultaneous runs of different inputs independent.
    data = json.dumps(answers).encode()
    folder = sdk.parents[1] / "target" / "nextest" / "sdk-trees"
    folder.mkdir(parents=True, exist_ok=True)
    path = folder / (sha256(data).hexdigest() + ".json")
    with tempfile.NamedTemporaryFile(dir=folder, delete=False) as tmp:
        tmp.write(data)
    os.replace(tmp.name, path)
    with Path(os.environ["NEXTEST_ENV"]).open("a") as out:
        print(f"THRUM_SDK_FEATURE_TREES={path}", file=out)


if __name__ == "__main__":
    main()
