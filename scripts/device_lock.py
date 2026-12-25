#!/usr/bin/env python3
"""Whose turn it is on each device of this Mac.

    python3 scripts/device_lock.py gpu [chrome] [simulator] [--wait 15m] -- COMMAND...
    python3 scripts/device_lock.py quiet [--wait 15m] -- COMMAND...

waits for each named device, runs COMMAND while holding it and exits as COMMAND does, or exits 75
when a device stayed busy for the whole wait. Name the devices for a command that draws, such as a
capture, a film or a check in a page: a few of those run side by side. `quiet` is for a command that
measures. It holds every device, and nothing else draws until it ends. Those that draw and those that
measure take turns of about ten minutes while both wait, because every change of turn waits for the last
command to end. The simulator has one screen and takes one command at a time.

A device is a lock file of this user's, shared by every checkout, with `./dev gpu-tests` and
`./dev long-tests` (tools/xtask/src/gpu_slot.rs), which draw; the lock ends with this process.
`thrum view`, `thrum shot` and `thrum run` compile the engine and the game before the wait begins.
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

try:
    import fcntl
except ImportError:
    fcntl = None  # Windows runs no command that draws.

DEVICES = ("gpu", "chrome", "simulator")
QUIET = "quiet"
# How many commands may draw on a device at the same time.
SIDE_BY_SIDE = {"gpu": 6, "chrome": 4, "simulator": 1}
# How long, in seconds, those that draw have the GPU while others wait to measure, and the other way round.
TURN = 10 * 60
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


def lock(file, how):
    """Lock this file, unless somebody has it."""
    try:
        fcntl.flock(file, how | fcntl.LOCK_NB)
        return True
    except BlockingIOError:
        return False


def taken(file):
    """Whether somebody holds this file. Another run that only looks, as this one does, is gone a moment later."""
    for _ in range(3):
        if lock(file, fcntl.LOCK_EX):
            fcntl.flock(file, fcntl.LOCK_UN)
            return False
        time.sleep(0.01)
    return True


class Waiting:
    """A wait for one device. `alone` and `share` return the files that hold it, or None when the time is up."""

    def __init__(self, name, wait):
        self.name, self.wait = name, wait
        self.began, self.told, self.files = time.monotonic(), False, []
        self.path = directory() / f"{name}.lock"
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.device = self.file(".lock")
        # Whoever is next holds this while it waits, so a run that asks again at once comes after it.
        self.next = self.file(".next")
        # Those that wait to draw share this.
        self.draw = self.file(".draw")
        # Those that measure share this from when they ask for their turn until they end. It holds the time at which
        # their turn began.
        self.quiet = self.file(".quiet")

    def file(self, suffix):
        self.files.append(self.path.with_suffix(suffix).open("a+"))
        return self.files[-1]

    def until(self, ready):
        while not (found := ready()):
            if time.monotonic() - self.began >= self.wait:
                return None
            if not self.told:
                self.told = True
                holder = self.path.read_text().strip()
                print(f"waiting up to {self.wait:.0f} s for {self.name}: {holder}", file=sys.stderr, flush=True)
            time.sleep(min(0.25, self.wait))
        return found

    def alone(self):
        got = self.until(lambda: lock(self.next, fcntl.LOCK_EX)) and self.until(lambda: lock(self.device, fcntl.LOCK_EX))
        return got and [self.device]

    def share(self, places):
        """Take one of a few places, and share the device with who has the others."""
        fcntl.flock(self.draw, fcntl.LOCK_SH)
        files = [self.file(f".{place}") for place in range(places)]

        def ready():
            if taken(self.quiet):
                fcntl.flock(self.next, fcntl.LOCK_UN)
                return None
            return lock(self.next, fcntl.LOCK_EX) and next((file for file in files if lock(file, fcntl.LOCK_EX)), None)

        place = self.until(ready)
        return place and self.until(lambda: lock(self.device, fcntl.LOCK_SH)) and [self.device, place]

    def turn_is_over(self, turn):
        """Whether those that measure have had their time, and somebody waits to draw."""
        since = self.path.with_suffix(".quiet").read_text()
        return bool(since) and time.time() - float(since) >= turn and taken(self.draw)

    def measure(self, turn):
        """Have the device alone. Everybody else who measures has the same turn."""
        others_since, asks = time.monotonic(), False

        def ready():
            nonlocal others_since, asks
            over, now = self.turn_is_over(turn), time.monotonic()
            if asks and not over:
                return lock(self.next, fcntl.LOCK_EX) and lock(self.device, fcntl.LOCK_EX)
            if asks:
                fcntl.flock(self.next, fcntl.LOCK_UN)
                fcntl.flock(self.quiet, fcntl.LOCK_UN)
                others_since, asks = now, False
            elif taken(self.quiet):
                if over:  # Those that draw are next, once this one ends.
                    others_since = now
                else:
                    fcntl.flock(self.quiet, fcntl.LOCK_SH)
                    asks = True
            elif not taken(self.draw) or now - others_since >= turn:
                fcntl.flock(self.quiet, fcntl.LOCK_SH)
                self.quiet.truncate(0)
                asks = True
                return ready()
            return False

        if not self.until(ready):
            return None
        if not self.path.with_suffix(".quiet").read_text():
            self.quiet.write(str(time.time()))
            self.quiet.flush()
        return [self.device, self.quiet]


def take(name, wait, alone=False, turn=None):
    """The lock files that hold one device, or None when it stayed busy. Closing them gives it back."""
    waiting = Waiting(name, wait)
    if alone and turn is not None:
        files = waiting.measure(turn)
    elif alone or SIDE_BY_SIDE[name] == 1:
        files = waiting.alone()
    else:
        files = waiting.share(SIDE_BY_SIDE[name])
    for file in waiting.files:
        if file not in (files or []):
            file.close()
    if files:
        # Whoever waits next reads who holds it.
        files[0].truncate(0)
        files[0].write(f"held by process {os.getpid()} in {os.getcwd()}{'' if alone else ', beside others that draw'}\n")
        files[0].flush()
    return files


def compiles_first(argv):
    """Whether COMMAND is a tool of a game that can compile what it needs before it draws. The engine alone takes
    minutes the first time, and nobody else may draw meanwhile."""
    return len(argv) > 1 and Path(argv[0]).stem == "thrum" and argv[1] in ("view", "shot", "run")


def run(devices, argv, wait):
    alone = QUIET in devices
    wanted = {*DEVICES, QUIET} if alone else set(devices)
    already = held()
    if alone and already and QUIET not in already:
        print(f"the command around this one holds {', '.join(sorted(already))} beside others that draw, so nothing "
              "inside it can be alone: start the outer command under quiet", file=sys.stderr)
        return 2
    if wanted - already and compiles_first(argv):
        code = subprocess.call(argv, env=dict(os.environ, THRUM_ONLY_COMPILE="1"))
        if code:
            return code if code > 0 else 128 - code
    handles = []
    # In one order everywhere, so two runs that each want two devices cannot hold one apiece.
    for name in DEVICES:
        if name in wanted - already:
            # The rest is soon free once nobody draws on the first.
            files = take(name, wait, alone, None if handles else min(TURN, wait / 2))
            if files is None:
                print(f"unjudged: {name} was busy for {wait:.0f} s", file=sys.stderr)
                return UNJUDGED
            handles += files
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
