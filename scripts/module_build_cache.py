#!/usr/bin/env python3
"""Build caches for builders and scheduled checks (GATE-TIME WP34).

In a builder's turn the checkout's `target` is a link to its module's cache, so every tool that builds under
`target/` reuses it. One checkout owns a module's cache. A builder's turn in another checkout takes it over,
which removes the old checkout's link and every workspace-package output and renames the output folder, so no
link made before the takeover, however it survived, leads into the new owner's output: Cargo judges path packages fresh by
modification time and a compiled workspace crate carries its checkout's path, so only registry and Git
dependency output passes between checkouts. Nothing is taken over or removed while Cargo holds a build lock in
the cache or a process started from a file in it is running. A cap, an idle period and a free-space floor bound
the caches. See docs/plans/GATE-TIME/DESIGN.md#module-build-cache-for-builder-checkouts.

This is the only reader of ORCHESTRATE_BUILD_OUTPUT. Every other tool builds under its checkout's `target/`.
Usage: module_build_cache.py dev-start | attach | report | release
"""

import ctypes
import fcntl
import json
import os
import re
import secrets
import shutil
import subprocess
import sys
import time
from pathlib import Path

VARIABLE = "ORCHESTRATE_BUILD_OUTPUT"
GIB = 1024 ** 3
DEFAULT_CAP = 24 * GIB
DEFAULT_IDLE = 48 * 3600
DEFAULT_FLOOR = 30 * 10 ** 9
# rustc's incremental state in one checkout, and how often its size is added up.
DEFAULT_INCREMENTAL = 8 * GIB
INCREMENTAL_EVERY = 3600
# Files Cargo flocks in each output folder while it builds there.
CARGO_LOCKS = (".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock")
# Folders inside an output folder that never hold another output folder.
UNIT_FOLDERS = {"build", "deps", ".fingerprint", "incremental", "examples", "doc", "nextest"}
OWNER = "owner.json"
USED = "used"
LOCK = "lock"
TARGET = "target"


def say(message):
    print(f"module build cache: {message}", file=sys.stderr, flush=True)


def size_setting(env, name, default):
    value = env.get(name, "").strip()
    return int(value) if value else default


def settings(env):
    return {"cap": size_setting(env, "THRUM_BUILD_CACHE_CAP", DEFAULT_CAP),
            "idle": size_setting(env, "THRUM_BUILD_CACHE_IDLE", DEFAULT_IDLE),
            "floor": size_setting(env, "THRUM_BUILD_CACHE_FLOOR", DEFAULT_FLOOR)}


def git_paths(cwd):
    out = subprocess.run(["git", "rev-parse", "--path-format=absolute", "--show-toplevel", "--git-dir",
                          "--git-common-dir"], cwd=cwd, capture_output=True, text=True)
    if out.returncode != 0:
        return None
    top, git_dir, common = (Path(line).resolve() for line in out.stdout.splitlines()[:3])
    return top, git_dir, common


SCHEDULED = {"workspace-tests", "gpu-tests", "long-tests", "cross-target"}


def scheduled_cache(root, common, cache, env):
    """Match the scheduler's private checkout, attempt lease and dedicated output together."""
    state = common / "orchestrate"
    name = root.parent.name
    return (name in SCHEDULED
            and root == state / "main-checks" / name / "checkout"
            and env.get("ORCHESTRATE_ATTEMPT_LEASE") == str(root.parent / ".checkout.attempt")
            and cache == state / "build-output" / ("MAIN-CHECK-" + name.upper()))


def eligible(cwd, env):
    """The checkout and module cache of a builder's turn, or a reason it builds in its own `target/`."""
    value = env.get(VARIABLE, "")
    if not value:
        return None, f"{VARIABLE} is unset"
    paths = git_paths(cwd)
    if paths is None:
        return None, "not a Git checkout"
    root, git_dir, common = paths
    cache = Path(value).resolve()
    if git_dir == common:
        return None, "the repository's main checkout"
    if scheduled_cache(root, common, cache, env):
        return (root, cache), None
    if env.get("ORCHESTRATE_ROLE") != "build":
        return None, "not a builder's turn"
    if root.is_relative_to(common):
        return None, "a merge-cache, merged-batch or main-branch-check checkout"
    if root.is_relative_to(cache.parent) or cache.is_relative_to(root):
        return None, "the checkout and the cache overlap"
    return (root, cache), None


# Busy: a held Cargo lock or a running process started from a file in the cache.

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
    """Take every Cargo lock in the cache without waiting. Returns the held files, or None if Cargo holds one."""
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
                return None, path
            held.append(fd)
    return held, None


def release_locks(held):
    for fd in held:
        os.close(fd)


def process_paths():
    if sys.platform == "darwin":
        lib = ctypes.CDLL("/usr/lib/libproc.dylib")
        count = lib.proc_listallpids(None, 0)
        pids = (ctypes.c_int * (count * 2 + 64))()
        count = lib.proc_listallpids(pids, ctypes.sizeof(pids))
        buffer = ctypes.create_string_buffer(4096)
        for pid in pids[:max(count, 0)]:
            if pid > 0 and lib.proc_pidpath(pid, buffer, 4096) > 0:
                yield pid, os.fsdecode(buffer.value)
    else:
        for entry in Path("/proc").iterdir():
            if entry.name.isdigit():
                try:
                    yield int(entry.name), os.readlink(entry / "exe")
                except OSError:
                    continue


def running_from(cache):
    real = os.path.realpath(cache) + os.sep
    for pid, path in process_paths():
        if os.path.realpath(path).startswith(real):
            return pid, path
    return None


def busy(cache):
    """Hold the cache's Cargo locks if it is idle. Returns (held locks, None) or (None, why it is in use)."""
    held, locked = hold_cargo_locks(output_dir(cache))
    if held is None:
        return None, f"Cargo holds {locked}"
    process = running_from(cache)
    if process:
        release_locks(held)
        return None, f"process {process[0]} runs {process[1]}"
    return held, None


# Owner records and the link.

def read_owner(cache):
    try:
        return json.loads((cache / OWNER).read_text())
    except (OSError, ValueError):
        return {}


def output_dir(cache):
    """The cache's output folder. Each owner gets a fresh name, so a link that outlived its checkout's ownership
    (a cleared and recreated cache, a moved worktree) leads nowhere rather than into another owner's output.
    A cache from before generations, or a test's bare cache, uses `target`."""
    return cache / (read_owner(cache).get("target") or TARGET)


def new_output_name(cache):
    while True:
        name = f"{TARGET}-{secrets.token_hex(6)}"
        if not (cache / name).exists():
            return name


HISTORY = 64


def write_owner(cache, checkout, previous, target):
    """Record the owner. The history keeps every recent owner, because a dependency's dep-info names an OUT_DIR
    file under the `target` link of the checkout that built it, which may be several takeovers back."""
    history = [p for p in read_owner(cache).get("history", []) if p not in (checkout, previous)]
    history = (history + [p for p in dict.fromkeys((previous, checkout)) if p])[-HISTORY:]
    temporary = cache / f"{OWNER}.{os.getpid()}"
    temporary.write_text(json.dumps({"checkout": checkout, "previous": previous, "history": history,
                                     "target": target}) + "\n")
    temporary.replace(cache / OWNER)


def links_to(link, cache):
    return link.is_symlink() and os.path.realpath(link) == os.path.realpath(output_dir(cache))


def attached(root):
    """Whether `root/target` is the link its module's cache records as its owner's (for merge verification)."""
    link = Path(root) / TARGET
    if not link.is_symlink():
        return False
    output = Path(os.readlink(link))
    if not output.is_absolute() or not output.name.startswith(TARGET):
        return False
    owner = read_owner(output.parent).get("checkout")
    return owner is not None and Path(owner) == Path(root).resolve() and links_to(link, output.parent)


def unlink_owner(cache, checkout):
    if checkout and links_to(Path(checkout) / TARGET, cache):
        (Path(checkout) / TARGET).unlink()
        return True
    return False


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


# A takeover keeps only registry and Git dependency output.

def bound_incremental(target, cap, now=None):
    """Remove the incremental state of the crates built longest ago until the rest fits in `cap`.

    rustc tidies only the crates it is building, so without this a checkout keeps the state of every
    feature set and profile it ever built. Adding up the sizes takes a moment, so it is done once an hour,
    and never while Cargo is building there. Returns the bytes removed.
    """
    now = time.time() if now is None else now
    stamp = target / ".incremental-bound"
    if not target.is_dir() or (stamp.exists() and now - stamp.stat().st_mtime < INCREMENTAL_EVERY):
        return 0
    held, _ = hold_cargo_locks(target)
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


def dependency_paths(text):
    text = text.replace("\\\n", " ")
    paths = []
    for line in text.splitlines():
        if not line or line.startswith("#"):
            continue
        # A rule is "outputs: inputs"; spaces in paths are escaped.
        rule = re.split(r"(?<!\\):\s", line, maxsplit=1)
        if len(rule) == 2:
            paths += [part.replace("\\ ", " ") for part in re.split(r"(?<!\\)\s+", rule[1]) if part]
    return paths


def third_party_roots(env):
    home = Path(env.get("CARGO_HOME") or Path.home() / ".cargo")
    roots = set()
    for base in {str(home), os.path.realpath(home)}:
        roots |= {os.path.join(base, "registry", "src") + os.sep, os.path.join(base, "git", "checkouts") + os.sep}
    return tuple(roots)


def third_party_unit(unit, outputs, roots):
    """A compiled unit whose every source is a registry or Git dependency file, or a file Cargo built."""
    deps = list((unit / "out").glob("*.d")) if (unit / "out").is_dir() else []
    if not deps:
        return None  # A build script's run: judged by its package's compiled units.
    for dep in deps:
        try:
            paths = dependency_paths(dep.read_text())
        except (OSError, UnicodeDecodeError):
            return False
        if not paths or any(not p.startswith(roots + outputs) for p in paths):
            return False
    return True


def scrub_profile(folder, outputs, roots):
    kept = removed = 0
    for entry in list(folder.iterdir()):
        if entry.name in CARGO_LOCKS:
            continue
        if entry.name != "build" or entry.is_symlink() or not entry.is_dir():
            remove(entry)
            removed += 1
            continue
        for package in list(entry.iterdir()):
            units = [u for u in package.iterdir() if u.is_dir() and not u.is_symlink()] if (
                package.is_dir() and not package.is_symlink()) else []
            judged = [third_party_unit(u, outputs, roots) for u in units]
            if units and len(units) == len(list(package.iterdir())) and True in judged and False not in judged:
                kept += 1
            else:
                remove(package)
                removed += 1
    return kept, removed


def scrub(cache, owners, env):
    """Leave no workspace-package output usable in any output folder of the cache. `owners` are the checkouts
    whose `target` link has led to it."""
    target = output_dir(cache)
    if not target.is_dir() or target.is_symlink():
        remove(target)
        target.mkdir()
        return 0, 0
    folders = output_folders(target)
    # Anything under the cache folder, whatever an earlier owner's output folder was called, is built output.
    outputs = [os.path.realpath(cache) + os.sep, str(cache) + os.sep]
    outputs += [str(Path(owner) / TARGET) + os.sep for owner in owners if owner]
    roots = third_party_roots(env)
    ancestors = {a for f in folders for a in f.parents if a.is_relative_to(target)}
    kept = removed = 0

    def walk(folder):
        nonlocal kept, removed
        for entry in list(folder.iterdir()):
            if entry in folders and not entry.is_symlink():
                k, r = scrub_profile(entry, tuple(outputs), roots)
                kept, removed = kept + k, removed + r
            elif entry in ancestors and not entry.is_symlink():
                walk(entry)
            else:
                remove(entry)
                removed += 1

    walk(target)
    return kept, removed


# The bound.

def last_use(path):
    stamps = []
    for candidate in (path, path / USED, path / "build"):
        try:
            stamps.append(candidate.stat().st_mtime)
        except OSError:
            pass
    if (path / "build").is_dir():
        for package in (path / "build").iterdir():
            try:
                stamps.append(package.stat().st_mtime)
            except OSError:
                pass
    return max(stamps, default=0)


def reclaim_report(removed, kept, free):
    say(f"reclaimed {removed}: kept {kept} bytes, {free} bytes free")


def enforce_cap(cache, config, free=None):
    target = output_dir(cache)
    total = size(cache)
    if total <= config["cap"]:
        return
    held, why = busy(cache)
    if held is None:
        say(f"{cache.name} holds {total} bytes over its cap of {config['cap']}, left in use ({why})")
        return
    try:
        removed = []
        for folder in sorted(output_folders(target) if target.is_dir() else [], key=last_use):
            if total <= config["cap"]:
                break
            freed = size(folder)
            remove(folder)
            total -= freed
            removed.append(f"{folder.relative_to(cache)} ({freed} bytes)")
        if total > config["cap"]:
            remove(target)
            target.mkdir()
            total = size(cache)
            removed.append(f"{cache.name}/{TARGET} (the whole cache)")
        reclaim_report(", ".join(removed) or "nothing", total, free_space(cache, free))
    finally:
        release_locks(held)


def free_space(path, free=None):
    return free(path) if free else shutil.disk_usage(path).free


def take_other(other):
    """Lock another module's cache for removal, or None if it is in use."""
    try:
        fd = os.open(other / LOCK, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    except OSError:
        return None
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        os.close(fd)
        return None
    held, _ = busy(other)
    if held is None:
        os.close(fd)
        return None
    return fd, held


def remove_other(other, reason, free):
    taken = take_other(other)
    if taken is None:
        return False
    fd, held = taken
    try:
        unlink_owner(other, read_owner(other).get("checkout"))
        freed = size(other)
        release_locks(held)
        held = []
        shutil.rmtree(other, ignore_errors=True)
    finally:
        release_locks(held)
        os.close(fd)
    kept = sum(size(p) for p in other.parent.iterdir() if p.is_dir())
    reclaim_report(f"{other.name}, {reason} ({freed} bytes)", kept, free_space(other.parent, free))
    return True


def reclaim(cache, config, *, now=None, free=None):
    """Bring this module's cache under its cap and remove other modules' idle caches."""
    now = time.time() if now is None else now
    enforce_cap(cache, config, free)
    others = sorted((p for p in cache.parent.iterdir() if p.is_dir() and not p.is_symlink() and p != cache),
                    key=last_use)
    for other in others:
        if now - last_use(other) > config["idle"]:
            remove_other(other, f"unused for {int(now - last_use(other))} s", free)
    for other in others:
        if other.exists() and free_space(cache.parent, free) < config["floor"]:
            remove_other(other, f"under the {config['floor']}-byte free-space floor", free)


# Commands.

class CacheLock:
    def __init__(self, cache):
        self.cache = cache

    def __enter__(self):
        self.fd = os.open(self.cache / LOCK, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
        fcntl.flock(self.fd, fcntl.LOCK_EX)
        return self

    def __exit__(self, *_):
        os.close(self.fd)


def use(cache):
    (cache / USED).touch()


def attach(root, cache, env, *, quiet=False):
    """Make `root/target` the module cache's link, taking the cache over if this checkout does not own it."""
    cache.mkdir(parents=True, exist_ok=True)
    config = settings(env)
    link = root / TARGET
    with CacheLock(cache):
        reclaim(cache, config)
        record = read_owner(cache)
        owner = record.get("checkout")
        # Scheduled checkouts are deleted between runs and rebuilt at the same
        # path. A missing link means a new checkout even when the path matches.
        # Keep the dependency cache, never a previous tip's workspace units.
        scheduled = cache.name.startswith("MAIN-CHECK-")
        if scheduled and not link.is_symlink() and link.exists():
            return "plain"
        if owner == str(root) and record.get("target") and (not scheduled or links_to(link, cache)):
            if not links_to(link, cache):
                if link.exists() or link.is_symlink():
                    remove(link)
                output_dir(cache).mkdir(exist_ok=True)
                link.symlink_to(output_dir(cache))
            use(cache)
            if not quiet:
                say(f"{root} owns {cache}")
            return "owner"
        held, why = busy(cache)
        if held is None:
            if link.is_symlink():
                link.unlink()
            say(f"{cache} is in use ({why}); building in {root}/{TARGET} without it")
            return "plain"
        try:
            unlink_owner(cache, owner)
            kept, removed = scrub(cache, [owner, record.get("previous"), *record.get("history", [])], env)
            # A fresh name for the new owner's output: every link made before now, recorded or not, dangles.
            name = new_output_name(cache)
            output_dir(cache).rename(cache / name)
            for stray in cache.iterdir():  # Output folders an interrupted takeover left behind.
                if stray.name.startswith(TARGET) and stray.name != name:
                    remove(stray)
            write_owner(cache, str(root), owner, name)
            if link.exists() or link.is_symlink():
                remove(link)
            link.symlink_to(cache / name)
        finally:
            release_locks(held)
        use(cache)
        say(f"{root} took over {cache} from {owner or 'no checkout'}: kept {kept} dependency packages, "
            f"removed {removed} workspace or unrecognised outputs")
        return "took over"


def release(root, cache):
    with CacheLock(cache):
        owner = read_owner(cache).get("checkout")
        if owner != str(root):
            say(f"{root} does not own {cache} (owner: {owner})")
            return 1
        unlink_owner(cache, owner)
        write_owner(cache, None, owner, read_owner(cache).get("target"))
    say(f"{root} released {cache}; its {TARGET}/ is plain until its next ./dev")
    return 0


def report(cache, env):
    config = settings(env)
    root = cache.parent
    print(f"build caches in {root}: cap {config['cap']} bytes each, removed after {config['idle']} s unused, "
          f"free-space floor {config['floor']} bytes, {free_space(root) if root.exists() else 0} bytes free")
    for module in sorted(p for p in root.iterdir() if p.is_dir()) if root.exists() else []:
        owner = read_owner(module)
        print(f"{module.name}: {size(module)} bytes, owner {owner.get('checkout')}, "
              f"last used {time.ctime(last_use(module))}")
        target = output_dir(module)
        for folder in output_folders(target) if target.is_dir() else []:
            print(f"  {folder.relative_to(target)}: {size(folder)} bytes, last built {time.ctime(last_use(folder))}")
    return 0


def main(argv, env=None, cwd=None):
    env = os.environ if env is None else env
    command = argv[0] if argv else "attach"
    place, why = eligible(Path(cwd or os.getcwd()), env)
    if command == "dev-start":
        cap = size_setting(env, "THRUM_INCREMENTAL_CAP", DEFAULT_INCREMENTAL)
        removed = bound_incremental(Path(cwd or os.getcwd()) / TARGET, cap)
        if removed:
            say(f"removed {removed / GIB:.1f} GiB of old incremental state")
        if place is None:
            return 0
        try:
            attach(*place, env, quiet=True)
        except Exception as error:  # A failed attach must leave a plain, private target/.
            link = place[0] / TARGET
            if link.is_symlink():
                link.unlink()
            say(f"could not attach ({error!r}); building in {link}")
        return 0
    if command == "report":
        value = env.get(VARIABLE)
        if not value:
            say(f"{VARIABLE} is unset: no module build cache")
            return 0
        return report(Path(value).resolve(), env)
    if place is None:
        say(f"no module build cache here: {why}")
        return 0 if command == "attach" else 1
    if command == "attach":
        attach(*place, env)
        return 0
    if command == "release":
        return release(*place)
    say(f"unknown command {command!r}; use attach, report or release")
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
