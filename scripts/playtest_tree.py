#!/usr/bin/env python3
"""Verify that a headless playtest worker build depends on no renderer, GPU, audio device or network host."""

import argparse
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]

FORBIDDEN_PACKAGES = {
    # Renderers, windowing and GPU libraries
    "metal",
    "objc2-app-kit",
    "objc2-metal",
    "objc2-quartz-core",
    "raw-window-handle",
    "thrum-app",
    "thrum-asset-gpu",
    "thrum-clouds",
    "thrum-render",
    "thrum-sea",
    "thrum-ui",
    "thrum-water",
    "wgpu",
    "wgpu-core",
    "wgpu-hal",
    "winit",
    # Audio device backends
    "cpal",
    "objc2-audio-toolbox",
    "objc2-avf-audio",
    "objc2-core-audio",
    "rodio",
    "thrum-audio",
    # Network hosts and transport stacks
    "quinn",
    "rustls",
    "thrum-matches",
    "thrum-network",
    "thrum-transport",
    "tokio",
    "web-transport-quinn",
}


def resolve_worker_packages(package: str, root: Path = ROOT) -> list[str]:
    result = subprocess.run(
        [
            "cargo",
            "tree",
            "--locked",
            "--offline",
            "-p",
            package,
            "--no-default-features",
            "--edges",
            "normal",
            "--prefix",
            "none",
            "-f",
            "{p}",
        ],
        cwd=root,
        text=True,
        capture_output=True,
        check=False,
    )
    if result.returncode != 0:
        raise RuntimeError(
            f"cargo tree failed for {package} (exit {result.returncode}):\n{result.stderr.strip()}"
        )

    packages: set[str] = set()
    for raw_line in result.stdout.splitlines():
        line = raw_line.strip()
        if not line:
            continue
        name = line.split()[0]
        packages.add(name)
    return sorted(packages)


def check_worker_tree(package: str, root: Path = ROOT) -> tuple[list[str], list[str]]:
    packages = resolve_worker_packages(package, root=root)
    if not packages:
        raise RuntimeError(f"worker dependency tree for {package} is empty")
    if package not in packages:
        raise RuntimeError(f"worker dependency tree did not list requested package {package}")
    forbidden = sorted(set(packages) & FORBIDDEN_PACKAGES)
    return packages, forbidden


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", help="Workspace package whose headless worker build is checked")
    args = parser.parse_args(argv)

    try:
        packages, forbidden = check_worker_tree(args.package)
    except RuntimeError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1

    print(f"worker package: {args.package} (--no-default-features, normal dependencies)")
    print(f"listed packages ({len(packages)}): {', '.join(packages)}")
    if forbidden:
        print(
            f"error: headless worker build includes forbidden packages: {', '.join(forbidden)}",
            file=sys.stderr,
        )
        return 1

    print("ok: no renderer, GPU library, audio device or network host in worker dependency tree")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
