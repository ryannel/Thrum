#!/usr/bin/env python3
"""One heavy run at a time on each device of this Mac.

    python3 scripts/device_lock.py gpu [chrome] [simulator] [--wait 15m] -- COMMAND...

waits for each named device, runs COMMAND while holding it and exits as COMMAND does, or exits 75
when a device stayed busy for the whole wait. `quiet` holds all three, for a measurement that nothing
else may disturb. A device is a lock file of this user's, shared by every checkout, with `./dev
gpu-tests` and `./dev long-tests` (tools/xtask/src/gpu_slot.rs); the lock ends with this process.
COMMAND finds what is held for it in THRUM_LOCKS_HELD, and a lock taken again inside it is not
waited for.
"""
import argparse
import os
from pathlib import Path
import signal
import subprocess
import sys
import time

DEVICES = ("gpu", "chrome", "simulator")
UNJUDGED = 75
HELD = "THRUM_LOCKS_HELD"
SINCE = "THRUM_LOCKS_SINCE"


def directory():
    named = os.environ.get("THRUM_LOCK_DIR")
    return Path(named) if named else Path.home() / "Library/Application Support/Thrum/locks"


def held():
    """The devices a command around this process holds for it."""
    return {name for name in os.environ.get(HELD, "").split(",") if name}


def held_seconds():
    return max(0.0, time.time() - float(os.environ.get(SINCE) or time.time()))


def wrap(devices, argv, wait=None):
    """The command that runs `argv` holding `devices`, one name or several: `argv` itself when they are held."""
    names = [devices] if isinstance(devices, str) else list(devices)
    if (set(DEVICES) if "quiet" in names else set(names)) <= held():
        return [str(argument) for argument in argv]
    options = ["--wait", str(wait)] if wait else []
    return [sys.executable, str(Path(__file__).resolve()), *names, *options, "--", *map(str, argv)]


def seconds(text):
    scale = {"s": 1, "m": 60, "h": 3600}.get(text[-1:])
    return float(text[:-1]) * scale if scale else float(text)


def take(name, wait):
    """The held lock file of one device, or None when it stayed busy."""
    import fcntl

    path = directory() / f"{name}.lock"
    path.parent.mkdir(parents=True, exist_ok=True)
    deadline, told = time.monotonic() + wait, False
    handle = path.open("a+")
    # Whoever is next holds a second lock while it waits, so a run that asks again at once comes after it.
    with path.with_suffix(".next").open("a+") as following:
        for wanted in (following, handle):
            while True:
                try:
                    fcntl.flock(wanted, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    break
                except BlockingIOError:
                    if time.monotonic() >= deadline:
                        handle.close()
                        return None
                    if not told:
                        told = True
                        print(f"waiting up to {wait:.0f} s for {name}: {path.read_text().strip()}",
                              file=sys.stderr, flush=True)
                    time.sleep(min(0.25, wait))
    # Whoever waits next reads who holds it.
    handle.truncate(0)
    handle.write(f"held by process {os.getpid()} in {os.getcwd()}\n")
    handle.flush()
    return handle


def run(devices, argv, wait):
    wanted = set(DEVICES) if "quiet" in devices else set(devices)
    already = held()
    handles = []
    # In one order everywhere, so two runs that each want two devices cannot hold one apiece.
    for name in DEVICES:
        if name in wanted - already:
            handle = take(name, wait)
            if handle is None:
                print(f"unjudged: {name} was busy for {wait:.0f} s", file=sys.stderr)
                return UNJUDGED
            handles.append(handle)
    env = dict(os.environ, **{HELD: ",".join(sorted(already | wanted)),
                              SINCE: os.environ.get(SINCE) or str(time.time())})
    child = subprocess.Popen(argv, env=env)
    for name in ("SIGTERM", "SIGHUP", "SIGINT"):
        if hasattr(signal, name):
            signal.signal(getattr(signal, name), lambda number, _: child.send_signal(number))
    code = child.wait()
    return code if code >= 0 else 128 - code


def main():
    argv = sys.argv[1:]
    split = argv.index("--") if "--" in argv else len(argv)
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("devices", nargs="+", choices=[*DEVICES, "quiet"])
    parser.add_argument("--wait", type=seconds, default=15 * 60, help="longest wait for each device, such as 10m")
    args = parser.parse_args(argv[:split])
    if not argv[split + 1:]:
        parser.error("give the command after --")
    return run(args.devices, argv[split + 1:], args.wait)


if __name__ == "__main__":
    sys.exit(main())
