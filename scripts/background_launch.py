"""Per-child unattended defaults. Interactive commands never call these helpers."""

import argparse
import ctypes
from contextlib import contextmanager
import fcntl
import json
import os
import platform
from pathlib import Path
import select
import subprocess
import sys
import time
import tempfile
import uuid


def requested(base=None):
    child = os.environ if base is None else base
    return child.get("THRUM_BACKGROUND", fallback(child)) == "1"


def fallback(child):
    return "1" if child.get("ORCHESTRATE_ROLE") in {"build", "review"} else "0"


def environment(base=None):
    """Preserve the selected display and an explicit attended override."""
    child = dict(os.environ if base is None else base)
    child.setdefault("THRUM_BACKGROUND", "1")
    return child


VIRTUAL_ID = "THRUM_VIRTUAL_DISPLAY_ID"


def built_in_display(base):
    """Keep the particular geometry or hardware that a proof already requires."""
    child = dict(base, THRUM_REQUIRE_BUILTIN_DISPLAY="1")
    child.pop("THRUM_DISPLAY", None)
    child.pop(VIRTUAL_ID, None)
    return child


def attended(base=None, *, built_in=False):
    """A physical panel or foreground-input take is not an unattended run."""
    child = dict(os.environ if base is None else base, THRUM_BACKGROUND="0")
    child.pop("THRUM_DISPLAY", None)
    child.pop(VIRTUAL_ID, None)
    return built_in_display(child) if built_in else child


def physical_panel(proof, base=None):
    """Admit an attended physical proof without changing an unattended request."""
    child = dict(os.environ if base is None else base)
    if child.get("THRUM_BACKGROUND") != "0" or child.get(VIRTUAL_ID):
        raise DisplayDeferred(
            f"{proof} requires an attended built-in display. "
            "Run outside the temporary display wrapper with THRUM_BACKGROUND=0."
        )
    return built_in_display(dict(child, THRUM_BACKGROUND="0"))


def open_background(bundle, *args, base=None):
    """LaunchServices does not reliably forward the parent's shell environment."""
    child = environment(base)
    command = ["/usr/bin/open", "-g", "-n", "-W"]
    for key in ("THRUM_BACKGROUND", "THRUM_DISPLAY", VIRTUAL_ID):
        if key in child:
            command.extend(("--env", f"{key}={child[key]}"))
    return [*command, bundle, "--args", *args]


def display_metadata(base=None):
    child = os.environ if base is None else base
    if requested(child) and child.get(VIRTUAL_ID):
        return {"display_id": int(child[VIRTUAL_ID]), "display_name": child["THRUM_DISPLAY"],
                "refresh_timing": "simulated"}
    return {}


SCREEN_SHARING_DISPLAY_NAME = "Screen Sharing Virtual Display"
REMOVAL_WAIT = 8.0
SCREEN_SHARING_REMOVAL_WAIT = 0.5


def online_displays():
    cg = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
    query = cg.CGGetOnlineDisplayList
    query.argtypes = [ctypes.c_uint32, ctypes.POINTER(ctypes.c_uint32), ctypes.POINTER(ctypes.c_uint32)]
    query.restype = ctypes.c_int32
    displays = (ctypes.c_uint32 * 128)()
    count = ctypes.c_uint32()
    if query(len(displays), displays, ctypes.byref(count)):
        raise RuntimeError("CGGetOnlineDisplayList failed")
    return set(displays[:count.value])


def _screen_sharing_lock_path():
    return Path("/tmp") / f"thrum-virtual-display-slot-{os.getuid()}.lock"


def _acquire_screen_sharing_lock():
    path = _screen_sharing_lock_path()
    flags = os.O_CREAT | os.O_RDWR | getattr(os, "O_NOFOLLOW", 0)
    fd = os.open(path, flags, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
    except BaseException:
        os.close(fd)
        raise
    return fd


def _compile_helper(directory):
    source = Path(__file__).with_name("virtual_display.m")
    binary = Path(directory) / "virtual-display"
    subprocess.run(["/usr/bin/clang", "-fobjc-arc", "-O2", "-Wall", "-Wextra", "-Werror",
                    "-framework", "AppKit", "-framework", "CoreGraphics", "-framework", "IOKit",
                    source, "-o", binary], check=True)
    return binary


def _query_screens(binary, timeout=20):
    output = subprocess.check_output([binary, "screens"], text=True, timeout=timeout)
    return json.loads(output).get("screens", [])


def _screen_sharing_active(binary):
    return any(screen.get("name") == SCREEN_SHARING_DISPLAY_NAME for screen in _query_screens(binary))


def _wait_for_removal(display_id, *, timeout=REMOVAL_WAIT, allow_lingering=False):
    deadline = time.monotonic() + timeout
    while display_id in online_displays():
        if time.monotonic() >= deadline:
            if allow_lingering:
                return False
            raise RuntimeError(f"Display {display_id} is still online after its helper exited")
        time.sleep(.025)
    return True


@contextmanager
def virtual_display(base=None, *, existing=False, hidpi=True):
    """Own one extended display until this outermost native command ends.

    Only the launcher holds the helper's stdin writer. Its private process group
    gives the helper authority to reap inherited native children on launcher death.
    """
    child = environment(base)
    if sys.platform != "darwin" or not requested(child) or existing or display_metadata(child):
        yield child, display_metadata(child)
        return
    owner = os.getpid()
    if os.getpgrp() != owner:
        os.setpgid(0, 0)
    source = Path(__file__).with_name("virtual_display.m")
    scratch = source.parent.parent / "tmp" / "virtual-display"
    scratch.mkdir(parents=True, exist_ok=True)
    directory = tempfile.TemporaryDirectory(dir=scratch)
    lock_fd = None
    helper = None
    ready = {}
    try:
        binary = _compile_helper(directory.name)
        screen_sharing = _screen_sharing_active(binary)
        if screen_sharing:
            lock_fd = _acquire_screen_sharing_lock()
        name = f"T-{uuid.uuid4().hex[:10]}"
        popen_kwargs = dict(
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            start_new_session=True,
        )
        if lock_fd is not None:
            popen_kwargs["pass_fds"] = (lock_fd,)
        helper = subprocess.Popen([binary, str(owner), name, child.get("THRUM_VIRTUAL_DISPLAY_FAULT", ""),
                                   "2" if hidpi else "1"], **popen_kwargs)
        if not select.select([helper.stdout], [], [], 20)[0]:
            raise RuntimeError("Timed out waiting for the virtual display helper")
        line = helper.stdout.readline()
        if not line:
            raise RuntimeError(f"Virtual display helper exited before discovery ({helper.wait(timeout=2)})")
        ready = json.loads(line)
        if ready["result"] != "ready":
            print(line.rstrip(), file=sys.stderr, flush=True)
            raise DisplayDeferred(line.rstrip())
        deadline = time.monotonic() + 8
        # NSScreen caches its initial view in a short command's AppKit process.
        # Ask fresh clients within one deadline, the same view that the next game
        # will have. A busy WindowServer can delay an individual client without
        # making the display undiscoverable.
        while True:
            remaining = deadline - time.monotonic()
            try:
                screens = _query_screens(binary, timeout=max(.5, min(3, remaining)))
            except subprocess.TimeoutExpired:
                screens = []
            found = any(screen.get("id") == ready["display_id"] and screen.get("name") == name
                        for screen in screens)
            lingering = [screen for screen in screens
                         if screen_sharing and screen.get("name", "").startswith("T-")
                         and screen.get("id") != ready["display_id"]]
            if found and not lingering:
                break
            if time.monotonic() >= deadline:
                operation = ("wait for prior T-* virtual display replacement"
                             if found and lingering else "wait for NSScreen ID and localized name")
                failure = json.dumps({
                    "result": "deferred", "operation": operation,
                    "macOS": platform.mac_ver()[0],
                    "remedy": "Rerun on a macOS build supporting CGVirtualDisplay or update the repository helper.",
                    "display_id": ready["display_id"],
                })
                print(failure, file=sys.stderr, flush=True)
                raise DisplayDeferred(failure)
            time.sleep(.05)
        child.update(THRUM_DISPLAY=name, THRUM_BACKGROUND="1", **{VIRTUAL_ID: str(ready["display_id"])})
        print(json.dumps(ready), file=sys.stderr, flush=True)
        yield child, ready
    finally:
        try:
            if helper is not None:
                helper.stdin.close()
                try:
                    rc = helper.wait(timeout=24)
                    result = helper.stdout.read().strip()
                finally:
                    helper.stdout.close()
                if display_id := ready.get("display_id"):
                    record = json.loads(result) if result else {"display_id": display_id}
                    drained_failed = record.get("drained") is False
                    clean_exit = (rc == 0 and record.get("drained") is True) or (
                        rc == 75 and not drained_failed
                    )
                    if rc not in (0, 75):
                        raise RuntimeError(f"Virtual display helper failed (exit {rc})")
                    if drained_failed:
                        raise RuntimeError(f"Virtual display helper failed to drain windows (display {display_id})")
                    if rc == 0 and record.get("drained") is not True:
                        raise RuntimeError(
                            f"Virtual display helper exited 0 without drain receipt (display {display_id})"
                        )
                    teardown_screen_sharing = _screen_sharing_active(binary)
                    allow_lingering = teardown_screen_sharing and clean_exit
                    removed = _wait_for_removal(
                        display_id,
                        timeout=SCREEN_SHARING_REMOVAL_WAIT if allow_lingering else REMOVAL_WAIT,
                        allow_lingering=allow_lingering,
                    )
                    print(json.dumps({**record, "result": "released" if rc == 0 else "removed_after_failure",
                                      "removed": removed}), file=sys.stderr, flush=True)
                elif rc not in (0, 75):
                    raise RuntimeError(f"Virtual display helper failed (exit {rc})")
        finally:
            directory.cleanup()
            if lock_fd is not None:
                os.close(lock_fd)


class DisplayDeferred(Exception):
    """The check cannot open native windows on this version of macOS."""


@contextmanager
def native_entry(*, existing=False, force_background=False):
    """Scope an outer CLI; imported tooling can instead pass the child environment."""
    base = environment()
    if force_background:
        base["THRUM_BACKGROUND"] = "1"
    if not requested(base) or sys.platform != "darwin" or existing:
        yield
        return
    try:
        with virtual_display(base) as (child, _):
            keys = ("THRUM_BACKGROUND", "THRUM_DISPLAY", VIRTUAL_ID)
            previous = {key: os.environ.get(key) for key in keys}
            os.environ.update({key: child[key] for key in keys})
            try:
                yield
            finally:
                for key, value in previous.items():
                    if value is None:
                        os.environ.pop(key, None)
                    else:
                        os.environ[key] = value
    except DisplayDeferred as failure:
        raise SystemExit(75) from failure


def main():
    parser = argparse.ArgumentParser(description="Run an unattended native window command on a temporary macOS display.")
    parser.add_argument("--existing", action="store_true", help="use THRUM_DISPLAY or the primary screen without allocating")
    parser.add_argument("--record", type=Path, help="write the allocated display receipt here")
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command:
        parser.error("supply a command after --")
    try:
        with virtual_display(existing=args.existing) as (child, receipt):
            if args.record:
                partial = args.record.with_suffix(".partial")
                partial.write_text(json.dumps(receipt) + "\n")
                partial.replace(args.record)
            rc = subprocess.call(command, env=child)
            return 128 - rc if rc < 0 else rc
    except DisplayDeferred:
        return 75


if __name__ == "__main__":
    sys.exit(main())
