#!/usr/bin/env python3
"""Build a Linux match service and assemble a standalone operator's package."""

import argparse
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
from rust_compiler import CHANNEL

ROOT = Path(__file__).resolve().parents[1]
RECIPE = ROOT / "crates/thrum-matches/deploy"
ARCHITECTURES = {"aarch64": "arm64", "x86_64": "amd64"}


def validate_host(path):
    if not (path / "host").is_file() or not os.access(path / "host", os.X_OK):
        raise ValueError(f"{path} must contain an executable program named host")
    for entry in path.rglob("*"):
        if entry.is_symlink():
            if entry.readlink().is_absolute() or not entry.resolve(strict=True).is_relative_to(path):
                raise ValueError(f"{entry} points outside the exported host folder")
        elif not (entry.is_file() or entry.is_dir()):
            raise ValueError(f"{entry} is neither a file nor a directory")


def package(output, host, machine):
    target = f"{machine}-unknown-linux-gnu"
    target_dir = (ROOT / os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
    service = target_dir / target / "release/thrum-matches"
    subprocess.run(
        ["rustup", "run", CHANNEL, "cargo", "build", "--locked", "--release",
         "--target", target, "--target-dir", target_dir, "-p", "thrum-matches", "--bin", "thrum-matches"],
        cwd=ROOT, check=True,
    )
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".match-package-", dir=output.parent) as temp:
        staging = Path(temp) / "package"
        staging.mkdir()
        shutil.copy2(service, staging / "thrum-matches")
        for name in ("Dockerfile", "compose.yaml", ".dockerignore"):
            shutil.copyfile(RECIPE / name, staging / name)
        (staging / ".env").write_text(
            f"THRUM_PACKAGE_PLATFORM=linux/{ARCHITECTURES[machine]}\n"
            + (RECIPE / "match.env.example").read_text()
        )
        if host is not None:
            shutil.copytree(host, staging / "host", symlinks=True)
        if os.path.lexists(output):
            raise FileExistsError(output)
        staging.chmod(0o755)
        staging.rename(output)
    print(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="new directory for the operator's package")
    parser.add_argument("--host-dir", type=Path, help="optional exported host folder to include")
    args = parser.parse_args()
    machine = platform.machine()
    if sys.platform != "linux" or machine not in ARCHITECTURES:
        parser.error("run on Linux arm64 or amd64 with the same architecture as the exported host")
    try:
        # Keep the last component unresolved so a dangling output symlink is rejected too.
        output = args.output.parent.resolve() / args.output.name
        if os.path.lexists(output):
            raise FileExistsError(output)
        host = args.host_dir.resolve(strict=True) if args.host_dir is not None else None
        if host is not None:
            validate_host(host)
            if output.is_relative_to(host):
                raise ValueError("the package cannot be created inside its exported host folder")
        package(output, host, machine)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
