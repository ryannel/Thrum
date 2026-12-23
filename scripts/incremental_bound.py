"""Bound the space rustc's incremental state takes in this checkout's `target/`.

`./dev` runs this before it builds. It keeps the state of the crates built last, up to 8 GiB
(`THRUM_INCREMENTAL_CAP` in bytes), looks once an hour, and never touches a folder Cargo is building in.
"""

import os
from pathlib import Path
import shutil
import sys
import time

try:
    import fcntl
except ImportError:
    fcntl = None  # Windows: nothing is bounded there.

GIB = 1024 ** 3
DEFAULT_CAP = 8 * GIB
EVERY = 3600
# Files Cargo flocks in each output folder while it builds there.
CARGO_LOCKS = (".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock")
# Folders inside an output folder that never hold another output folder.
UNIT_FOLDERS = {"build", "deps", ".fingerprint", "incremental", "examples", "doc", "nextest"}


def output_folders(target):
    """Each folder Cargo builds into under `target`: a profile folder, holding Cargo's locks."""
    found = []
    for folder, dirs, files in os.walk(target):
        if any(name in CARGO_LOCKS for name in files):
            found.append(Path(folder))
            dirs[:] = []
        else:
            dirs[:] = [d for d in dirs if d not in UNIT_FOLDERS]
    return found


def hold_cargo_locks(target):
    """Take every Cargo lock under `target` without waiting. Returns the held files, or None if Cargo holds one."""
    held = []
    for folder in output_folders(target) if target.is_dir() else []:
        for name in CARGO_LOCKS:
            path = folder / name
            try:
                fd = os.open(path, os.O_RDWR | os.O_NOFOLLOW)
            except FileNotFoundError:
                continue
            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                os.close(fd)
                release_locks(held)
                return None
            held.append(fd)
    return held


def release_locks(held):
    for fd in held:
        os.close(fd)


def remove(path):
    if path.is_symlink() or not path.is_dir():
        path.unlink(missing_ok=True)
    else:
        shutil.rmtree(path, ignore_errors=True)


def size(path):
    total, seen = 0, set()
    for folder, _, files in os.walk(path):
        for name in files:
            try:
                info = os.lstat(os.path.join(folder, name))
            except OSError:
                continue
            if (info.st_dev, info.st_ino) not in seen:
                seen.add((info.st_dev, info.st_ino))
                total += info.st_blocks * 512
    return total


def bound_incremental(target, cap, now=None):
    """Remove the incremental state of the crates built longest ago until the rest fits in `cap`.

    rustc tidies only the crates it is building, so without this a checkout keeps the state of every
    feature set and profile it ever built. Adding up the sizes takes a moment, so it is done once an hour,
    and never while Cargo is building there. Returns the bytes removed.
    """
    now = time.time() if now is None else now
    stamp = target / ".incremental-bound"
    if not target.is_dir() or (stamp.exists() and now - stamp.stat().st_mtime < EVERY):
        return 0
    held = hold_cargo_locks(target)
    if held is None:
        return 0
    try:
        stamp.touch()
        os.utime(stamp, (now, now))
        folders = [*target.glob("*/incremental"), *target.glob("*/*/incremental")]
        crates = sorted((crate for folder in folders for crate in folder.iterdir() if crate.is_dir()),
                        key=lambda crate: crate.stat().st_mtime, reverse=True)
        kept = removed = 0
        for crate in crates:
            crate_size = size(crate)
            if kept + crate_size <= cap:
                kept += crate_size
            else:
                remove(crate)
                removed += crate_size
        return removed
    finally:
        release_locks(held)


def main():
    if fcntl is None:
        return
    cap = int(os.environ.get("THRUM_INCREMENTAL_CAP") or DEFAULT_CAP)
    removed = bound_incremental(Path("target"), cap)
    if removed:
        print(f"removed {removed / GIB:.1f} GiB of old incremental state", file=sys.stderr)


if __name__ == "__main__":
    main()
