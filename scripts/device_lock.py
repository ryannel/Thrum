#!/usr/bin/env python3
"""Whose turn it is on each device of this Mac.

    python3 scripts/device_lock.py gpu [chrome] [simulator] [--wait 15m] -- COMMAND...
    python3 scripts/device_lock.py quiet [--wait 15m] -- COMMAND...

waits for each named device, runs COMMAND while holding it and exits as COMMAND does, or exits 75
when a device stayed busy for the whole wait. Name the devices for a command that draws, such as a
capture, a film or a check in a page: a few of those run side by side. `quiet` is for a command that
measures. It holds every device, and nothing else draws until it ends. The simulator has one screen
and takes one command at a time.

A device is a lock file of this user's, shared by every checkout, with `./dev gpu-tests` and
`./dev long-tests` (tools/xtask/src/gpu_slot.rs), which draw; the lock ends with this process.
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
QUIET = "quiet"
# How many commands may draw on a device at the same time.
SIDE_BY_SIDE = {"gpu": 4, "chrome": 4, "simulator": 1}
UNJUDGED = 75
HELD = "THRUM_LOCKS_HELD"
SINCE = "THRUM_LOCKS_SINCE"


def directory():
    named = os.environ.get("THRUM_LOCK_DIR")
    return Path(named) if named else Path.home() / "Library/Application Support/Thrum/locks"


def held():
    """The devices a command around this process holds for it, and `quiet` when nothing else draws."""
    return {name for name in os.environ.get(HELD, "").split(",") if name}


def held_seconds():
    return max(0.0, time.time() - float(os.environ.get(SINCE) or time.time()))


def wrap(devices, argv, wait=None):
    """The command that runs `argv` holding `devices`, one name or several: `argv` itself when they are held."""
    names = [devices] if isinstance(devices, str) else list(devices)
    if set(names) <= held():
        return [str(argument) for argument in argv]
    options = ["--wait", str(wait)] if wait else []
    return [sys.executable, str(Path(__file__).resolve()), *names, *options, "--", *map(str, argv)]


def seconds(text):
    scale = {"s": 1, "m": 60, "h": 3600}.get(text[-1:])
    return float(text[:-1]) * scale if scale else float(text)


def take(name, wait, alone=False):
    """The lock files that hold one device, or None when it stayed busy. Closing them gives it back."""
    import fcntl

    path = directory() / f"{name}.lock"
    path.parent.mkdir(parents=True, exist_ok=True)
    deadline, told = time.monotonic() + wait, False

    def lock(files, how):
        """The first of these files to be free, locked, or None when the wait ran out."""
        nonlocal told
        while True:
            for file in files:
                try:
                    fcntl.flock(file, how | fcntl.LOCK_NB)
                    return file
                except BlockingIOError:
                    pass
            if time.monotonic() >= deadline:
                return None
            if not told:
                told = True
                print(f"waiting up to {wait:.0f} s for {name}: {path.read_text().strip()}", file=sys.stderr, flush=True)
            time.sleep(min(0.25, wait))

    alone = alone or SIDE_BY_SIDE[name] == 1
    device = path.open("a+")
    # A command that draws takes one of a few places, and shares the device with who has the others.
    places = [device] if alone else [path.with_suffix(f".{place}").open("a+") for place in range(SIDE_BY_SIDE[name])]
    # Whoever is next holds a lock of its own while it waits, so a run that asks again at once comes after it, and
    # those that draw cannot keep out for ever one that measures.
    with path.with_suffix(".next").open("a+") as following:
        place = lock([following], fcntl.LOCK_EX) and lock(places, fcntl.LOCK_EX)
        granted = place and lock([device], fcntl.LOCK_EX if alone else fcntl.LOCK_SH)
    for file in places:
        if not granted or file is not place:
            file.close()
    if not granted:
        device.close()
        return None
    # Whoever waits next reads who holds it.
    device.truncate(0)
    device.write(f"held by process {os.getpid()} in {os.getcwd()}{'' if alone else ', beside others that draw'}\n")
    device.flush()
    return [device, place]


def run(devices, argv, wait):
    alone = QUIET in devices
    wanted = {*DEVICES, QUIET} if alone else set(devices)
    already = held()
    if alone and already and QUIET not in already:
        print(f"the command around this one holds {', '.join(sorted(already))} beside others that draw, so nothing "
              "inside it can be alone: start the outer command under quiet", file=sys.stderr)
        return 2
    handles = []
    # In one order everywhere, so two runs that each want two devices cannot hold one apiece.
    for name in DEVICES:
        if name in wanted - already:
            taken = take(name, wait, alone)
            if taken is None:
                print(f"unjudged: {name} was busy for {wait:.0f} s", file=sys.stderr)
                return UNJUDGED
            handles += taken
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
    parser.add_argument("devices", nargs="+", choices=[*DEVICES, QUIET])
    parser.add_argument("--wait", type=seconds, default=15 * 60, help="longest wait for each device, such as 10m")
    args = parser.parse_args(argv[:split])
    if not argv[split + 1:]:
        parser.error("give the command after --")
    return run(args.devices, argv[split + 1:], args.wait)


if __name__ == "__main__":
    sys.exit(main())
