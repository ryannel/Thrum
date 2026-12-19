"""The display sleeper: puts the built-in display to sleep as soon as nothing needs it and the owner is away.

macOS restarts its own display-sleep timer after every wake and every released hold, so runs spread through a night
keep the panel lit between and after their holds. The sleeper removes that lit time and nothing else. It is one
small per-user process, separate from the display host and the pointer guard: it shares no process, lock or
connection with either, never signals them, holds no assertion and shows no window, so no fault in it can end the
host, spend a display creation or keep the panel awake. A lease and the status command start it (``ensure``) when
none is running; one kernel lock admits one sleeper. It lasts until logout or its ``stop`` command.

It puts the display to sleep when all of these have held, without a break, for the **sleep margin** (30 seconds):

1. The built-in panel is online and lit, and Screen Sharing is not connected.
2. Nothing holds the display: the system reports that no process prevents display idle sleep and that no user
   activity is declared (``IOPMCopyAssertionsStatus``'s ``PreventUserIdleDisplaySleep`` and ``UserIsActive``). That
   is the system's own state, never the presence of a row in the assertion list.
3. The owner is away: their last keyboard, trackpad or mouse input is older than the **owner-away time**, which is
   macOS's own display-sleep time for the current power source, read on every pass and never written. With display
   sleep set to never, the sleeper never acts. A per-user setting may name another time.
4. The wake gate is free. The gate is one per-user kernel lock: a lease holds it (shared) from before it reads the
   panel's state until its helper's assertion is active, and the sleeper holds it (alone) while it takes every
   reading again and makes the sleep call, so no lease starts into a panel that is going dark.

A lease wakes the panel itself (``await_panel``): a lease that finds the built-in panel asleep declares user activity
under Thrum's name, inside the wake gate, and starts only once the panel reports lit; leases that find it asleep
**gather** for the gather time from the first that asked and start together on one wake.

It sleeps the display with ``pmset displaysleepnow``: an action anyone can take from a shell, with no setting
written, no root and no permission. It fails towards lit: on a pass where a reading cannot be taken it makes no
sleep call, records the failure and goes on, and macOS's own timer is all that is left. It does not fight: after
three sleeps in ten minutes each followed within ten seconds by a lit panel with no input from the owner and nothing
holding the display, it stands down until the owner's next input.

The margin, the gather time and the owner-away time live in ``settings.json`` in its per-user folder, for the lead to
change; the running sleeper reads them on every pass. Each sleep and each standing down is one line of
``sleeper.log``.

Commands: ``run`` is the sleeper; ``status`` prints its report; ``stop`` ends it. A state folder other than the
per-user one never touches the real display: it runs against the faked world in its ``world.json``, or not at all.
"""

import argparse
from contextlib import contextmanager
import ctypes
import fcntl
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import time

DEFAULTS = {"margin_s": 30.0, "gather_s": 60.0, "owner_away_s": None}
# How often a pass runs: while the panel is lit, while it is dark or absent, and while a sleep is being watched.
POLL_LIT = 2.0
POLL_DARK = 5.0
POLL_WATCH = 1.0
# Not fighting: a lit panel within this long of a sleep, this many times within this window, stands the sleeper down.
BOUNCE_S = 10.0
BOUNCES = 3
BOUNCE_WINDOW_S = 600.0
# How long a lease waits for the gate while the sleeper takes its last readings, before it goes on without it.
GATE_WAIT_S = 5.0
LOST_RACE_EXIT = 3
SCREEN_SHARING_PROCESS = b"screensharingd"

PANEL_ABSENT = "no built-in panel is online"
PANEL_ASLEEP = "the panel is asleep"
SCREEN_SHARING = "Screen Sharing is connected"
PREVENTED = "display sleep is prevented"
USER_ACTIVE = "user activity is declared"
NEVER = "display sleep is set to never"
OWNER_HERE = "the owner's last input is newer than the owner-away time"
GATE_HELD = "the wake gate is held"
STOOD_DOWN = "stood down until the owner's next input"


def state_directory():
    """Per user and outside any checkout, beside the display host's own folder and sharing nothing with it."""
    return Path.home() / "Library/Application Support/Thrum/virtual-display/display-sleeper"


def paths(state):
    return {"lock": state / "sleeper.lock", "gate": state / "wake-gate.lock", "status": state / "status.json",
            "log": state / "sleeper.log", "stderr": state / "sleeper.stderr", "settings": state / "settings.json",
            "world": state / "world.json", "events": state / "world-events.jsonl"}


def settings(state):
    """The numbers in force: the per-user settings over the defaults. An unreadable file leaves the defaults."""
    values = dict(DEFAULTS)
    try:
        values.update({key: value for key, value in json.loads(paths(state)["settings"].read_text()).items()
                       if key in DEFAULTS})
    except (OSError, ValueError, AttributeError):
        pass
    return values


class Unreadable(Exception):
    """A reading could not be taken on this pass."""

    def __init__(self, reading, error):
        super().__init__(f"{reading}: {error}")
        self.reading = reading


# ---- The real system, through CoreGraphics, IOKit and libproc. Nothing here needs a grant. ----

class Live:
    """The built-in panel, the system's assertion state, the owner's last input, the display-sleep time and the
    sleep call. No call here writes a setting, needs root or asks for a permission."""

    def __init__(self):
        cg = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
        cf = ctypes.CDLL("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")
        iokit = ctypes.CDLL("/System/Library/Frameworks/IOKit.framework/IOKit")
        self.proc = ctypes.CDLL("/usr/lib/libproc.dylib")
        self.cg, self.cf, self.iokit = cg, cf, iokit
        u32, i32, vp = ctypes.c_uint32, ctypes.c_int32, ctypes.c_void_p
        cg.CGGetOnlineDisplayList.argtypes = [u32, ctypes.POINTER(u32), ctypes.POINTER(u32)]
        cg.CGGetOnlineDisplayList.restype = i32
        for name in ("CGDisplayIsBuiltin", "CGDisplayIsAsleep"):
            getattr(cg, name).argtypes = [u32]
            getattr(cg, name).restype = u32
        cg.CGEventSourceSecondsSinceLastEventType.argtypes = [i32, u32]
        cg.CGEventSourceSecondsSinceLastEventType.restype = ctypes.c_double
        iokit.IOPMCopyAssertionsStatus.argtypes = [ctypes.POINTER(vp)]
        iokit.IOPMCopyAssertionsStatus.restype = i32
        iokit.IOPMCopyActivePMPreferences.argtypes = []
        iokit.IOPMCopyActivePMPreferences.restype = vp
        iokit.IOPSCopyPowerSourcesInfo.argtypes = []
        iokit.IOPSCopyPowerSourcesInfo.restype = vp
        iokit.IOPSGetProvidingPowerSourceType.argtypes = [vp]
        iokit.IOPSGetProvidingPowerSourceType.restype = vp
        cf.CFRelease.argtypes = [vp]
        cf.CFDictionaryGetValue.argtypes = [vp, vp]
        cf.CFDictionaryGetValue.restype = vp
        cf.CFNumberGetValue.argtypes = [vp, ctypes.c_int, vp]
        cf.CFNumberGetValue.restype = ctypes.c_bool
        cf.CFStringCreateWithCString.argtypes = [vp, ctypes.c_char_p, u32]
        cf.CFStringCreateWithCString.restype = vp
        cf.CFStringGetCString.argtypes = [vp, ctypes.c_char_p, ctypes.c_long, u32]
        cf.CFStringGetCString.restype = ctypes.c_bool
        self.proc.proc_listallpids.argtypes = [vp, ctypes.c_int]
        self.proc.proc_listallpids.restype = ctypes.c_int
        self.proc.proc_name.argtypes = [ctypes.c_int, vp, u32]
        self.proc.proc_name.restype = ctypes.c_int
        self.keys = {name: cf.CFStringCreateWithCString(None, name.encode(), 0x08000100)
                     for name in ("PreventUserIdleDisplaySleep", "UserIsActive", "Display Sleep Timer")}

    def panel(self):
        """{"online": a built-in panel is in the online display list, "asleep": it is asleep}."""
        ids = (ctypes.c_uint32 * 32)()
        count = ctypes.c_uint32()
        if self.cg.CGGetOnlineDisplayList(32, ids, ctypes.byref(count)):
            raise RuntimeError("CGGetOnlineDisplayList failed")
        built_in = [display for display in ids[:count.value] if self.cg.CGDisplayIsBuiltin(display)]
        if not built_in:
            return {"online": False, "asleep": None}
        return {"online": True, "asleep": bool(self.cg.CGDisplayIsAsleep(built_in[0]))}

    def _int(self, dictionary, key):
        value = self.cf.CFDictionaryGetValue(dictionary, self.keys[key])
        number = ctypes.c_int64()
        if not value or not self.cf.CFNumberGetValue(value, 4, ctypes.byref(number)):  # kCFNumberSInt64Type
            raise RuntimeError(f"no {key} in the system's report")
        return number.value

    def holds(self):
        """The system's own state: whether display idle sleep is prevented and whether user activity is declared."""
        status = ctypes.c_void_p()
        error = self.iokit.IOPMCopyAssertionsStatus(ctypes.byref(status))
        if error or not status:
            raise RuntimeError(f"IOPMCopyAssertionsStatus returned {error}")
        try:
            return {"prevented": bool(self._int(status, "PreventUserIdleDisplaySleep")),
                    "user_active": bool(self._int(status, "UserIsActive"))}
        finally:
            self.cf.CFRelease(status)

    def owner_idle(self):
        """Seconds since the last keyboard, trackpad or mouse event, from the HID system's own state."""
        seconds = self.cg.CGEventSourceSecondsSinceLastEventType(1, 0xFFFFFFFF)  # HIDSystemState, any input
        if not seconds >= 0:
            raise RuntimeError(f"the HID system reported {seconds}")
        return seconds

    def display_sleep(self):
        """macOS's display-sleep time for the current power source, in seconds; 0 when set to never."""
        prefs = self.iokit.IOPMCopyActivePMPreferences()
        if not prefs:
            raise RuntimeError("IOPMCopyActivePMPreferences returned nothing")
        info = self.iokit.IOPSCopyPowerSourcesInfo()
        try:
            source = self.iokit.IOPSGetProvidingPowerSourceType(info) if info else None
            name = ctypes.create_string_buffer(64)
            if not source or not self.cf.CFStringGetCString(source, name, 64, 0x08000100):
                raise RuntimeError("the providing power source cannot be read")
            key = self.cf.CFStringCreateWithCString(None, name.value, 0x08000100)
            try:
                current = self.cf.CFDictionaryGetValue(prefs, key)
            finally:
                self.cf.CFRelease(key)
            if not current:
                raise RuntimeError(f"no preferences for {name.value.decode()}")
            return self._int(current, "Display Sleep Timer") * 60
        finally:
            if info:
                self.cf.CFRelease(info)
            self.cf.CFRelease(prefs)

    def screen_sharing(self):
        """Whether a Screen Sharing session is connected: launchd runs screensharingd for each connection."""
        count = self.proc.proc_listallpids(None, 0)
        pids = (ctypes.c_int * (count + 64))()
        count = self.proc.proc_listallpids(pids, ctypes.sizeof(pids))
        if count <= 0:
            raise RuntimeError("proc_listallpids failed")
        name = ctypes.create_string_buffer(64)
        for pid in pids[:count]:
            if self.proc.proc_name(pid, name, 64) > 0 and name.value == SCREEN_SHARING_PROCESS:
                return True
        return False

    def sleep(self):
        """Sleep the display now. Returns the exit status of ``pmset displaysleepnow``."""
        return subprocess.run(["/usr/bin/pmset", "displaysleepnow"], stdin=subprocess.DEVNULL,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=10).returncode

    def wake(self):
        """Declare user activity under Thrum's name, as ``caffeinate -u`` does under its own, which lights a sleeping
        panel. Returns the declaration's assertion, which the lease releases once its helper's assertion is active."""
        self.iokit.IOPMAssertionDeclareUserActivity.argtypes = [ctypes.c_void_p, ctypes.c_int,
                                                                ctypes.POINTER(ctypes.c_uint32)]
        self.iokit.IOPMAssertionDeclareUserActivity.restype = ctypes.c_int32
        name = self.cf.CFStringCreateWithCString(None, WAKE_NAME.encode(), 0x08000100)
        assertion = ctypes.c_uint32()
        try:
            error = self.iokit.IOPMAssertionDeclareUserActivity(name, 0, ctypes.byref(assertion))  # kIOPMUserActiveLocal
        finally:
            self.cf.CFRelease(name)
        if error:
            raise RuntimeError(f"IOPMAssertionDeclareUserActivity returned {error}")
        return assertion.value

    def release(self, assertion):
        self.iokit.IOPMAssertionRelease.argtypes = [ctypes.c_uint32]
        self.iokit.IOPMAssertionRelease.restype = ctypes.c_int32
        self.iokit.IOPMAssertionRelease(assertion)

    def cycle(self):
        """Put the display to sleep once, as AGENTS.md's cycle does, so that the next wake lights it."""
        return self.sleep()


class FileWorld:
    """A faked system read from a state folder's ``world.json``.

    Keys: ``panel`` ({"online", "asleep"}), ``prevented``, ``user_active``, ``last_input`` (on the sleeper's clock)
    or ``idle_s``, ``display_sleep_s`` (0 for never), ``screen_sharing``, ``assertions`` (listed rows, which the
    sleeper never reads), ``fail`` (readings that raise) and ``after_sleep`` ("asleep" or "lit"). Each sleep call is
    appended to ``world-events.jsonl`` with whether the wake gate was held alone at that moment.
    """

    def __init__(self, path, clock=time.monotonic):
        self.path = Path(path)
        self.events = self.path.with_name("world-events.jsonl")
        self.clock = clock

    def _read(self):
        return json.loads(self.path.read_text())

    def _check(self, world, name):
        if name in world.get("fail", []):
            raise RuntimeError(f"injected {name} failure")

    def _write(self, world):
        partial = self.path.with_suffix(".partial")
        partial.write_text(json.dumps(world))
        partial.replace(self.path)

    def _event(self, event, **extra):
        with self.events.open("a") as stream:
            stream.write(json.dumps({"event": event, "t": self.clock(), "unix": time.time(), "pid": os.getpid(),
                                     **extra}) + "\n")

    def panel(self):
        world = self._read()
        self._check(world, "panel")
        if world.get("record_reads"):
            self._event("panel", gate_held=gate_held(self.path.parent), **world["panel"])
        return dict(world["panel"])

    def wake(self):
        """A declared user activity. ``wake`` in the world says what it does: "lit" (the default), "dark", or
        "lit_after_cycle" (dark until the display has been cycled)."""
        world = self._read()
        self._check(world, "wake")
        mode = world.get("wake", "lit")
        lit = mode == "lit" or (mode == "lit_after_cycle" and world.get("cycled"))
        token = len(world.get("wake_assertions", [])) + 1
        world["wake_assertions"] = [*world.get("wake_assertions", []), token]
        if lit:
            world["panel"] = {**world["panel"], "asleep": False}
        self._write(world)
        self._event("wake", name=WAKE_NAME, assertion=token, gate_held=gate_held(self.path.parent), lit=bool(lit))
        return token

    def release(self, token):
        world = self._read()
        world["wake_assertions"] = [held for held in world.get("wake_assertions", []) if held != token]
        self._write(world)
        self._event("wake_released", assertion=token)

    def cycle(self):
        world = self._read()
        world.update(cycled=True, panel={**world["panel"], "asleep": True})
        self._write(world)
        self._event("cycle")
        return 0

    def holds(self):
        world = self._read()
        self._check(world, "holds")
        return {"prevented": bool(world.get("prevented")), "user_active": bool(world.get("user_active"))}

    def owner_idle(self):
        world = self._read()
        self._check(world, "owner_idle")
        if "last_input" in world:
            return self.clock() - world["last_input"]
        return world["idle_s"]

    def display_sleep(self):
        world = self._read()
        self._check(world, "display_sleep")
        return world["display_sleep_s"]

    def screen_sharing(self):
        world = self._read()
        self._check(world, "screen_sharing")
        return bool(world.get("screen_sharing"))

    def sleep(self):
        world = self._read()
        gate = paths(self.path.parent)["gate"]
        with gate.open("a") as probe:
            try:
                fcntl.flock(probe.fileno(), fcntl.LOCK_SH | fcntl.LOCK_NB)
                gate_alone = False
                fcntl.flock(probe.fileno(), fcntl.LOCK_UN)
            except BlockingIOError:
                gate_alone = True
        with self.events.open("a") as stream:
            stream.write(json.dumps({"event": "sleep", "t": self.clock(), "unix": time.time(), "pid": os.getpid(),
                                     "gate_held": gate_alone}) + "\n")
        if world.get("after_sleep", "asleep") == "asleep":
            world["panel"] = {**world["panel"], "asleep": True}
            partial = self.path.with_suffix(".partial")
            partial.write_text(json.dumps(world))
            partial.replace(self.path)
        return 0


def system_for(state, clock=time.monotonic):
    """The real system only for the per-user state folder; any other folder gets its faked world or nothing."""
    state = Path(state)
    if state.resolve() == state_directory().resolve():
        return Live()
    world = paths(state)["world"]
    return FileWorld(world, clock) if world.exists() else None


# ---- The wake gate. ----

def _open_gate(state):
    state.mkdir(parents=True, exist_ok=True, mode=0o700)
    return os.open(paths(state)["gate"], os.O_CREAT | os.O_RDWR | getattr(os, "O_NOFOLLOW", 0), 0o600)


@contextmanager
def wake_gate(state=None, wait=GATE_WAIT_S):
    """A lease's hold on the wake gate, shared with every other lease. Yields whether the gate is held: a lease
    whose gate cannot be taken within ``wait`` seconds, or at all, goes on without it."""
    fd = None
    held = False
    try:
        fd = _open_gate(Path(state or state_directory()))
        deadline = time.monotonic() + wait
        while True:
            try:
                fcntl.flock(fd, fcntl.LOCK_SH | fcntl.LOCK_NB)
                held = True
                break
            except BlockingIOError:
                if time.monotonic() >= deadline:
                    break
                time.sleep(0.02)
    except OSError:
        pass
    try:
        yield held
    finally:
        if fd is not None:
            os.close(fd)


def gate_held(state):
    """Whether a lease holds the gate now, by trying it alone and letting it go at once."""
    fd = _open_gate(state)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        return False
    except BlockingIOError:
        return True
    finally:
        os.close(fd)


@contextmanager
def gate_alone(state):
    """The sleeper's hold on the gate for its last readings and the sleep call. Yields False when a lease holds it."""
    fd = _open_gate(state)
    try:
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            yield False
            return
        yield True
    finally:
        os.close(fd)


# ---- A lease's wake, and gathering. ----

WAKE_NAME = "Thrum lease wake"
# How long a lease waits for the panel to report lit after a wake, and the pause in the cycle before it wakes again.
WAKE_LIT_WAIT_S = 5.0
CYCLE_PAUSE_S = 3.0
GATHER_POLL_S = 0.25


class PanelDark(Exception):
    """The built-in panel stayed dark after a wake, a cycle and a second wake."""

    def __init__(self, row):
        super().__init__(json.dumps(row))
        self.row = row


class LeftGather(BaseException):
    """A waiting lease whose launching run is gone. A BaseException, as a lease's own end is."""

    def __init__(self, reason):
        super().__init__(reason)
        self.reason = reason


def _waiters(folder):
    """The leases waiting now: each holds its own file locked; a file nobody holds is left over and removed."""
    rows = []
    for path in sorted(folder.glob("waiting-*.json")):
        try:
            fd = os.open(path, os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0))
        except OSError:
            continue
        try:
            try:
                fcntl.flock(fd, fcntl.LOCK_SH | fcntl.LOCK_NB)
            except BlockingIOError:
                try:
                    rows.append(json.loads(path.read_text()))
                except (OSError, ValueError):
                    rows.append({"pid": None})  # Held, and being written: it waits all the same.
                continue
            try:
                path.unlink()
            except OSError:
                pass
        finally:
            os.close(fd)
    return rows


def gathering(state=None):
    """The leases waiting for the panel, for the status command."""
    folder = Path(state or state_directory()) / "gather"
    return _waiters(folder) if folder.is_dir() else []


@contextmanager
def _waiting(folder, row):
    """Hold this lease's place among the waiting until it leaves, however it leaves."""
    folder.mkdir(parents=True, exist_ok=True, mode=0o700)
    name = f"{os.getpid()}-{time.monotonic_ns()}.json"
    partial, path = folder / f"joining-{name}", folder / f"waiting-{name}"
    fd = os.open(partial, os.O_CREAT | os.O_RDWR | getattr(os, "O_NOFOLLOW", 0), 0o600)
    try:
        # Locked before it is visible, so no other lease takes it for a file left over.
        fcntl.flock(fd, fcntl.LOCK_EX)
        os.write(fd, json.dumps(row).encode())
        os.replace(partial, path)
        yield path
    finally:
        for leftover in (partial, path):
            try:
                leftover.unlink()
            except OSError:
                pass
        os.close(fd)


def await_panel(state, system, *, areas, now=time.time, sleep=time.sleep, alive=lambda: True):
    """Make the built-in panel lit for a lease's start. Called inside the wake gate, before the lease asks for an area.

    A panel that is lit, absent or unreadable, or Screen Sharing connected: no wake and no wait. A sleeping panel:
    wait for the gather time from the first lease that asked, or until as many leases wait as the shared display has
    run areas, or until anything else lights it; then wake it once for every lease waiting, under the wake lock, and
    wait for it to report lit. When one wake does not light it, cycle the display once and wake again; when it is
    still dark, raise PanelDark. Returns (row for the ready receipt, the wake's assertion or None); the caller
    releases the assertion once its helper's own is active. ``now`` and ``sleep`` are the lease's clock.
    """
    state = Path(state)
    asked = now()
    row = {"asked": round(asked, 3), "waited_s": 0.0, "woke": False}
    try:
        panel = system.panel()
    except Exception as failure:  # noqa: BLE001 - an unreadable panel leaves the lease as it was before WP21
        return {**row, "panel": "unreadable", "error": f"{type(failure).__name__}: {failure}"}, None
    if not panel.get("online"):
        return {**row, "panel": "absent"}, None
    if not panel.get("asleep"):
        return {**row, "panel": "lit"}, None
    try:
        sharing = system.screen_sharing()
    except Exception:  # noqa: BLE001 - not knowing, the lease wakes as it would without Screen Sharing
        sharing = False
    if sharing:
        return {**row, "panel": "screen_sharing"}, None
    gather_s = float(settings(state)["gather_s"] or 0)
    folder = state / "gather"
    row.update(panel="asleep", gather_s=gather_s)
    started_by = "gather_time"
    with _waiting(folder, {"pid": os.getpid(), "asked": round(asked, 3)}) as mine:
        others = [other for other in _waiters(folder) if other.get("pid") != os.getpid()]
        anchor = min([asked, *[other.get("anchor", other.get("asked", asked)) for other in others]])
        mine.write_text(json.dumps({"pid": os.getpid(), "asked": round(asked, 3), "anchor": round(anchor, 3),
                                    "starts_by": round(anchor + gather_s, 3)}))
        row.update(anchor=round(anchor, 3), starts_by=round(anchor + gather_s, 3))
        while gather_s > 0:
            if not alive():
                raise LeftGather("run_gone")
            if not _asleep(system, default=True):
                started_by = "lit"
                break
            if len(_waiters(folder)) >= areas:
                started_by = "areas"
                break
            if now() >= anchor + gather_s:
                break
            sleep(GATHER_POLL_S)
        assertion = None
        if started_by != "lit":
            lock = os.open(folder / "wake.lock", os.O_CREAT | os.O_RDWR | getattr(os, "O_NOFOLLOW", 0), 0o600)
            try:
                fcntl.flock(lock, fcntl.LOCK_EX)
                if _asleep(system, default=True):
                    try:
                        assertion = _wake(system, now, sleep, row)
                    except PanelDark:
                        raise
                    except Exception as failure:  # noqa: BLE001 - a wake that cannot be made leaves the lease as before
                        row["error"] = f"{type(failure).__name__}: {failure}"
                else:
                    started_by = "lit"
            finally:
                os.close(lock)
    row.update(started_by=started_by, woke=assertion is not None, waited_s=round(now() - asked, 3))
    return row, assertion


def _asleep(system, default=None):
    """Whether the panel is online and asleep. With a ``default``, a reading that fails gives it."""
    try:
        panel = system.panel()
    except Exception:  # noqa: BLE001
        if default is None:
            raise
        return default
    return bool(panel.get("online") and panel.get("asleep"))


def _lit_within(system, now, sleep, seconds):
    end = now() + seconds
    while True:
        if not _asleep(system, default=True):
            return True
        if now() >= end:
            return False
        sleep(GATHER_POLL_S)


def _wake(system, now, sleep, row):
    """One wake; when it does not light the panel, one cycle and a second wake. Returns the assertion to release."""
    assertion = system.wake()
    row["wakes"] = 1
    if _lit_within(system, now, sleep, WAKE_LIT_WAIT_S):
        return assertion
    system.release(assertion)
    system.cycle()
    sleep(CYCLE_PAUSE_S)
    assertion = system.wake()
    row.update(wakes=2, cycled=True)
    if _lit_within(system, now, sleep, WAKE_LIT_WAIT_S):
        return assertion
    system.release(assertion)
    raise PanelDark({"result": "deferred", "operation": "wake the built-in panel",
                     "reason": "the built-in panel stayed dark after a wake, a cycle and a second wake",
                     "panel": "built-in", "wakes": 2,
                     "remedy": "A leased window presents nothing while the panel sleeps. Look at the Mac's "
                               "display and power state; the lease started no command and holds no area."})


# ---- The sleeper. ----

def blockers(readings, away_s, stood_down):
    """Why the display may not be put to sleep now: an empty list when every rule holds."""
    panel = readings["panel"]
    if not panel["online"]:
        return [PANEL_ABSENT]
    if panel["asleep"]:
        return [PANEL_ASLEEP]
    reasons = []
    if readings.get("screen_sharing"):
        reasons.append(SCREEN_SHARING)
    if readings["prevented"]:
        reasons.append(PREVENTED)
    if readings["user_active"]:
        reasons.append(USER_ACTIVE)
    if not away_s:
        reasons.append(NEVER)
    elif readings["owner_idle_s"] < away_s:
        reasons.append(OWNER_HERE)
    if stood_down:
        reasons.append(STOOD_DOWN)
    return reasons


class Sleeper:
    def __init__(self, system, state, clock=time.monotonic, now=time.time, checkout=""):
        self.system = system
        self.state = Path(state)
        self.clock = clock
        self.now = now
        self.margin_since = None
        self.watch = None
        self.bounces = []
        self.stood_down_at = None
        self.report = {"pid": os.getpid(), "started": round(now(), 3), "checkout": checkout, "settings": None,
                       "owner_away_s": None, "display_sleep_s": None, "waiting_for": [], "margin_since": None,
                       "sleeps": 0, "last_sleep": None, "last_refusal": None, "last_failure": None, "failures": 0,
                       "stood_down": None}
        self._written = None

    # -- records --
    def write(self):
        text = json.dumps(self.report, indent=1)
        if text == self._written:
            return
        where = paths(self.state)["status"]
        partial = where.with_suffix(".partial")
        partial.write_text(text + "\n")
        partial.replace(where)
        self._written = text

    def log(self, **row):
        with paths(self.state)["log"].open("a") as stream:
            stream.write(json.dumps({"time": round(self.now(), 3), "pid": os.getpid(), **row}) + "\n")

    def refuse(self, reasons, readings=None):
        """Restart the margin; record a change of reason as the last refusal."""
        self.margin_since = None
        self.report["margin_since"] = None
        if reasons != self.report["waiting_for"]:
            self.report["waiting_for"] = reasons
            self.report["last_refusal"] = {"time": round(self.now(), 3), "reasons": reasons,
                                           **({"owner_idle_s": round(readings["owner_idle_s"], 1)}
                                              if readings and "owner_idle_s" in readings else {})}

    def fail(self, failure):
        self.margin_since = None
        self.report["margin_since"] = None
        self.report["failures"] += 1
        self.report["last_failure"] = {"time": round(self.now(), 3), "reading": getattr(failure, "reading", None),
                                       "error": str(failure)}

    # -- readings --
    def _take(self, name, call):
        try:
            return call()
        except Exception as failure:  # noqa: BLE001 - any failure of a reading means no sleep on this pass
            raise Unreadable(name, f"{type(failure).__name__}: {failure}") from failure

    def read(self, full):
        """The panel, and when it is lit (or ``full``), every other reading. Screen Sharing comes last and only when
        the others allow a sleep, because it costs the most."""
        readings = {"panel": self._take("panel", self.system.panel)}
        if not full and (not readings["panel"]["online"] or readings["panel"]["asleep"]):
            return readings
        readings.update(self._take("holds", self.system.holds))
        readings["owner_idle_s"] = self._take("owner_idle", self.system.owner_idle)
        readings["display_sleep_s"] = self._take("display_sleep", self.system.display_sleep)
        return readings

    def away_time(self, readings, values):
        """The owner-away time: the per-user setting when present, otherwise macOS's own display-sleep time."""
        setting = values.get("owner_away_s")
        if isinstance(setting, (int, float)) and not isinstance(setting, bool) and setting > 0:
            return float(setting)
        return float(readings["display_sleep_s"] or 0)

    def judge(self, readings, values):
        if "owner_idle_s" not in readings:
            return blockers(readings, 0, False)
        if self.stood_down_at is not None and readings["owner_idle_s"] < self.clock() - self.stood_down_at:
            self.stood_down_at = None
            self.bounces = []
            self.report["stood_down"] = None
            self.log(event="resumed", reason="the owner's input")
        away = self.away_time(readings, values)
        self.report["owner_away_s"] = away
        self.report["display_sleep_s"] = readings["display_sleep_s"]
        reasons = blockers(readings, away, self.stood_down_at is not None)
        if not reasons:
            readings["screen_sharing"] = self._take("screen_sharing", self.system.screen_sharing)
            reasons = blockers(readings, away, False)
        if not reasons and gate_held(self.state):
            reasons = [GATE_HELD]
        return reasons

    # -- one pass --
    def step(self):
        """One pass. Returns the seconds to the next."""
        values = settings(self.state)
        self.report["settings"] = values
        t = self.clock()
        try:
            if self.watch is not None:
                self.watch_sleep(t)
            readings = self.read(full=False)
            reasons = self.judge(readings, values)
        except Unreadable as failure:
            self.fail(failure)
            self.write()
            return POLL_LIT
        if reasons:
            self.refuse(reasons, readings)
        else:
            self.report["waiting_for"] = []
            if self.margin_since is None:
                self.margin_since = t
                self.report["margin_since"] = round(self.now(), 3)
            elif t - self.margin_since >= float(values["margin_s"]):
                self.try_sleep(values)
        self.write()
        if self.watch is not None:
            return POLL_WATCH
        lit = readings["panel"]["online"] and not readings["panel"]["asleep"]
        return POLL_LIT if lit else POLL_DARK

    def try_sleep(self, values):
        """Take the gate alone, take every reading again and, if every rule still holds, sleep the display."""
        with gate_alone(self.state) as alone:
            if not alone:
                self.refuse([GATE_HELD])
                return
            try:
                readings = self.read(full=True)
                away = self.away_time(readings, values)
                reasons = blockers(readings, away, self.stood_down_at is not None)
                if not reasons:
                    readings["screen_sharing"] = self._take("screen_sharing", self.system.screen_sharing)
                    reasons = blockers(readings, away, False)
            except Unreadable as failure:
                self.fail(failure)
                return
            if reasons:
                self.refuse(reasons, readings)
                return
            t = self.clock()
            error = self.system.sleep()
        row = {"time": round(self.now(), 3), "owner_idle_s": round(readings["owner_idle_s"], 1),
               "owner_away_s": away, "margin_s": float(values["margin_s"]), "exit": error}
        self.report["sleeps"] += 1
        self.report["last_sleep"] = row
        self.margin_since = None
        self.report["margin_since"] = None
        self.watch = {"at": t, "seen_asleep": False}
        self.log(event="sleep", **{key: value for key, value in row.items() if key != "time"})

    def watch_sleep(self, t):
        """After a sleep: was the panel lit again within ten seconds, with no owner input and nothing holding it?"""
        since = t - self.watch["at"]
        readings = self.read(full=True)
        lit = readings["panel"]["online"] and not readings["panel"]["asleep"]
        if not lit:
            self.watch["seen_asleep"] = True
            if since >= BOUNCE_S:
                self.watch = None
            return
        if not self.watch["seen_asleep"] and since < BOUNCE_S:
            return  # The panel may take a moment to report the sleep.
        self.watch = None
        if since > BOUNCE_S + POLL_WATCH or readings["prevented"] or readings["user_active"] or \
                readings["owner_idle_s"] < since:
            return
        self.bounces = [at for at in self.bounces if t - at <= BOUNCE_WINDOW_S] + [t]
        if len(self.bounces) >= BOUNCES and self.stood_down_at is None:
            self.stood_down_at = t
            row = {"time": round(self.now(), 3), "reason": f"{BOUNCES} sleeps in {BOUNCE_WINDOW_S / 60:g} minutes were "
                   f"each followed within {BOUNCE_S:g} seconds by a lit panel with no input from the owner and "
                   "nothing holding the display", "until": "the owner's next input"}
            self.report["stood_down"] = row
            self.log(event="stood_down", **{key: value for key, value in row.items() if key != "time"})


def lock_owner(state):
    """(held, PID the running sleeper published or None)."""
    try:
        with paths(state)["lock"].open("rb") as stream:
            try:
                fcntl.flock(stream.fileno(), fcntl.LOCK_SH | fcntl.LOCK_NB)
            except BlockingIOError:
                text = stream.read(32).strip()
                return True, int(text) if text.isdigit() else None
    except OSError:
        pass
    return False, None


def run(state, checkout="", sleep=time.sleep):
    state = Path(state)
    state.mkdir(parents=True, exist_ok=True, mode=0o700)
    system = system_for(state)
    if system is None:
        return 0
    fd = os.open(paths(state)["lock"], os.O_CREAT | os.O_RDWR | getattr(os, "O_NOFOLLOW", 0), 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        os.close(fd)
        return LOST_RACE_EXIT
    os.ftruncate(fd, 0)
    os.pwrite(fd, f"{os.getpid()}\n".encode(), 0)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    signal.signal(signal.SIGHUP, signal.SIG_IGN)
    sleeper = Sleeper(system, state, checkout=checkout)
    outcome = "stopped"
    try:
        while True:
            sleep(sleeper.step())
    except SystemExit:
        raise
    except BaseException as failure:
        outcome = f"{type(failure).__name__}: {failure}"
        raise
    finally:
        sleeper.report.update(ended=round(time.time(), 3), outcome=outcome)
        try:
            sleeper.write()
        except OSError:
            pass
        os.close(fd)


def command(state):
    return [sys.executable, "-I", str(Path(__file__).resolve()), "run", "--state", str(state),
            "--checkout", str(Path(__file__).resolve().parent.parent)]


_STARTED = []


def ensure(state=None, spawn=None):
    """Start a sleeper when none is running. Never waits on it.

    Returns {"display_sleeper": "running" | "started" | "not started" | "failed", ...}.
    """
    state = Path(state or state_directory())
    held, pid = lock_owner(state)
    if held:
        return {"display_sleeper": "running", "pid": pid}
    if system_for(state, clock=lambda: 0.0) is None:
        return {"display_sleeper": "not started", "reason": "a private state folder with no faked world"}
    try:
        state.mkdir(parents=True, exist_ok=True, mode=0o700)
        with paths(state)["stderr"].open("a") as log:
            child = (spawn or subprocess.Popen)(command(state), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                                stderr=log, start_new_session=True, close_fds=True)
    except OSError as failure:
        return {"display_sleeper": "failed", "reason": f"could not start the display sleeper: {failure}",
                "log": str(paths(state)["stderr"])}
    _STARTED.append(child)  # Kept so the caller's exit, not a collection, lets the sleeper go.
    return {"display_sleeper": "started", "pid": child.pid}


def report(state=None, started=None):
    """Whether a sleeper is running, the numbers in force and its last sleep or refusal, for the status command."""
    state = Path(state or state_directory())
    held, pid = lock_owner(state)
    status = paths(state)["status"]
    try:
        recorded = json.loads(status.read_text()) if status.exists() else None
    except (OSError, ValueError):
        recorded = None
    values = settings(state)
    row = {"running": held, "pid": pid, **({"start": started} if started else {}),
           "margin_s": values["margin_s"], "gather_s": values["gather_s"],
           "owner_away_s": values["owner_away_s"] or "macOS's display-sleep time", "log": str(paths(state)["log"]),
           "leases_waiting": gathering(state)}
    if recorded is not None:
        row["owner_away_s_in_force"] = recorded.get("owner_away_s")
        row.update({key: recorded.get(key) for key in ("waiting_for", "margin_since", "sleeps", "last_sleep",
                                                       "last_refusal", "last_failure", "failures", "stood_down",
                                                       "checkout", "ended", "outcome")})
    return row


def stop(state=None, wait=10.0):
    """End the running sleeper. Signals only the process that holds the sleeper's own lock."""
    state = Path(state or state_directory())
    held, pid = lock_owner(state)
    if not held or not pid:
        return {"result": "no sleeper", "note": "No display sleeper is running; nothing was stopped."}
    os.kill(pid, signal.SIGTERM)
    deadline = time.monotonic() + wait
    while lock_owner(state)[0] and time.monotonic() < deadline:
        time.sleep(0.05)
    return {"result": "stopped" if not lock_owner(state)[0] else "still running", "pid": pid}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("command", choices=("run", "status", "stop"))
    parser.add_argument("--state", type=Path, default=None, help=argparse.SUPPRESS)
    parser.add_argument("--checkout", default="", help=argparse.SUPPRESS)
    args = parser.parse_args(argv)
    state = args.state or state_directory()
    if args.command == "run":
        return run(state, args.checkout)
    if args.command == "stop":
        result = stop(state)
        print(json.dumps(result, indent=1))
        return 0 if result["result"] != "still running" else 1
    print(json.dumps(report(state), indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
