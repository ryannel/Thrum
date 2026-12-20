#!/usr/bin/env python3
"""Refresh the SDK package name's projections after editing crates/thrum/Cargo.toml."""

from pathlib import Path
import re
import tomllib

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = Path("crates/thrum/Cargo.toml")
CAPSULE = Path("tools/thrum-cli/support/sdk-package.txt")
# Cargo needs literal package names in manifests and selectors. The packaged
# CLI needs a copy too: its archive cannot read the SDK checkout when built.
PROJECTIONS = (
    "Cargo.lock",
    ".config/architecture.toml",
    ".config/long-tests.txt",
    ".config/nextest.toml",
    "crates/thrum/README.md",
    "docs/sdk/manifest.md",
    "examples/bodies-sdk/Cargo.toml",
    "examples/crowd-sdk/Cargo.toml",
    "examples/rockfall/Cargo.toml",
    "examples/skylark/Cargo.toml",
    "tools/xtask/src/selection/suites.rs",
    "tools/xtask/src/selection/suites/tests.rs",
)


def sdk_package_name(root=ROOT):
    return tomllib.loads((root / MANIFEST).read_text())["package"]["name"]


def synchronize(root):
    name = sdk_package_name(root)
    previous = (root / CAPSULE).read_text().strip()
    if name == previous:
        return
    token = re.compile(rf"(?<![\w-]){re.escape(previous)}(?![\w-])")
    for relative in PROJECTIONS:
        path = root / relative
        original = path.read_text()
        updated = token.sub(name, original)
        if updated != original:
            path.write_text(updated)
    (root / CAPSULE).write_text(name + "\n")


if __name__ == "__main__":
    synchronize(ROOT)
