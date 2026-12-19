"""The pointer guard: keeps the owner's pointer off the shared virtual display.

The shared display (``scripts/display_host.py``) is an extended display that nothing on the owner's screens shows,
so a pointer that slides onto it is lost. The guard is one small per-user process, separate from the display host:
it shares no process, lock or connection with the host, never signals it, holds no assertion and shows no window,
so no fault in it can end the host, spend a display creation or keep the panel awake. A lease and the status command
start it (``ensure``) when the shared display is online and no guard is running; one kernel lock admits one guard.
It runs for as long as the display is online and exits when the display leaves the display list.

It does two things:

- **It keeps the shared display at a corner.** It places the display so that it meets the owner's displays at one
  corner point and shares no length of edge with any of them, so the pointer can leave the owner's screens only
  diagonally through that point. It never moves an owner's display, changes the main display or touches mirroring.
  It places the display only while no run's window is on it, because a run compares its windows with its area, and
  again after a reconfiguration leaves an edge shared. A refused placement is recorded and not retried until the
  arrangement changes, or, when the configuration returned an error (as it does while the displays sleep), until a
  minute has passed.

The guard never configures a display in its own process. A process that has completed a display configuration stops
seeing display bounds that change afterwards (measured on 19 December 2026: its ``CGDisplayBounds`` kept its own
placement through later moves by other processes, with or without its run loop run, while a process that had never
configured one saw each move at once). So each placement runs in a short-lived child (``place``), and the guard's own
reads stay true for the whole boot. The child runs the guard's own source, read into memory when the guard started,
from ``/``, so it needs nothing of the checkout that started the guard, which may be removed while the guard runs.
- **It returns a pointer that gets there.** A pointer on the shared display is moved to the nearest point of the
  owner's displays within a second, whether or not a button is held. A pointer on an owner's display is never moved.

It reads the pointer (``CGEventCreate``/``CGEventGetLocation``), moves it (``CGWarpMouseCursorPosition``), reads the
window list's bounds and owners (``CGWindowListCopyWindowInfo``, which gives no names without Screen Recording and
needs none) and places the display (``CGConfigureDisplayOrigin`` for the session). None of these needs an
Accessibility, Input Monitoring or Screen Recording grant or asks for one: no event tap, no Accessibility API and no
screen capture. A run's window is found by its owner's environment (``KERN_PROCARGS2``, readable for the user's own
processes), which a lease marks with ``THRUM_VIRTUAL_DISPLAY_ID``.

Commands: ``run`` is the guard; ``status`` prints its report; ``place`` is the guard's one-placement child. A state folder other than the per-user one never
touches the real displays or pointer: it runs against the faked world in its ``world.json``, or not at all.
"""

import argparse
import ctypes
import fcntl
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import time

# The shared display's identity, fixed in scripts/virtual_display.m: vendor, product and serial.
SHARED_IDENTITY = (505, 1, 0x54480001)
SHARED_NAME = "Thrum Shared Display"
# How often the pointer and the display list are read, and how often a pending placement looks at the windows.
POINTER_POLL = 0.25
DISPLAY_POLL = 1.0
WINDOW_POLL = 5.0
# Corners tried in order around the main display first, then the other owner's displays: below its bottom-right
# corner, then bottom-left, then top-right and top-left. A bottom corner keeps the shared display away from the
# menu bar and the top corners where the owner reaches for menus and Control Centre, and the shared display's own
# menu bar along its top edge sits at the corner point rather than beside the owner's screen.
CORNERS = ("bottom-right", "bottom-left", "top-right", "top-left")
LOST_RACE_EXIT = 3
# Raised when a guard's behaviour changes, so a lease or the status command from newer code replaces a running guard
# from older code (a guard otherwise keeps the code it started with for as long as the display is online).
# 2: placements run in a child, so the guard keeps seeing reconfigurations after its own first placement.
# 3: the placement child runs the guard's in-memory source from /, so it outlives the guard's checkout.
VERSION = 3
# A placement the configuration refused with an error is tried again after this long even if nothing changed.
ERROR_RETRY = 60.0
PLACE_TIMEOUT = 10.0
# This file's source as it was when the module loaded: what the placement child runs, so a guard whose checkout is
# removed still places. None in that child itself, which runs from ``-c`` and has no file.
SOURCE = Path(__file__).read_text() if "__file__" in globals() else None
HISTORY = 10


def state_directory():
    """Per user and outside any checkout, beside the display host's own folder and sharing nothing with it."""
    return Path.home() / "Library/Application Support/Thrum/virtual-display/pointer-guard"


def paths(state):
    return {"lock": state / "guard.lock", "status": state / "status.json", "log": state / "guard.log",
            "world": state / "world.json", "events": state / "world-events.jsonl"}


# ---- Geometry. A rectangle is (x, y, width, height) in global points, y down from the main display's top. ----

def _span(a0, a1, b0, b1):
    return min(a1, b1) - max(a0, b0)


def contact(a, b):
    """How two rectangles meet: ("overlap", area), ("edge", length), ("corner", point) or ("apart", None)."""
    ax, ay, aw, ah = a
    bx, by, bw, bh = b
    dx = _span(ax, ax + aw, bx, bx + bw)
    dy = _span(ay, ay + ah, by, by + bh)
    if dx > 0 and dy > 0:
        return "overlap", dx * dy
    if dx == 0 and dy > 0 or dy == 0 and dx > 0:
        return "edge", max(dx, dy)
    if dx == 0 and dy == 0:
        x = ax + aw if ax + aw == bx else ax
        y = ay + ah if ay + ah == by else ay
        return "corner", (x, y)
    return "apart", None


def arrangement(shared, owners):
    """How the shared display meets the owner's displays: the worst contact and the longest shared edge."""
    contacts = [contact(shared, owner) for owner in owners]
    kinds = [kind for kind, _ in contacts]
    edge = max((value for kind, value in contacts if kind == "edge"), default=0)
    points = sorted({tuple(value) for kind, value in contacts if kind == "corner"})
    if "overlap" in kinds:
        touch = "overlap"
    elif "edge" in kinds:
        touch = "edge"
    elif points:
        touch = "corner" if len(points) == 1 else "corners"
    else:
        touch = "apart"
    return {"touch": touch, "shared_edge_points": edge, "corner_points": [list(point) for point in points]}


def corner_only(shared, owners):
    return arrangement(shared, owners)["touch"] == "corner"


def candidate(owner, corner, size):
    x, y, w, h = owner
    sw, sh = size
    return {"bottom-right": (x + w, y + h), "bottom-left": (x - sw, y + h),
            "top-right": (x + w, y - sh), "top-left": (x - sw, y - sh)}[corner]


def corner_placement(owners, size, main_index=0):
    """The shared display's origin meeting the owner's displays at one corner point, or None when none is free."""
    order = [main_index] + [index for index in range(len(owners)) if index != main_index]
    for index in order:
        for corner in CORNERS:
            x, y = candidate(owners[index], corner, size)
            if corner_only((x, y, *size), owners):
                return {"origin": [x, y], "corner": corner, "owner": index}
    return None


def inside(point, rect):
    x, y, w, h = rect
    return x <= point[0] < x + w and y <= point[1] < y + h


def nearest(point, owners):
    """The nearest point of the owner's displays, one point inside each edge."""
    best = None
    for x, y, w, h in owners:
        px = min(max(point[0], x), x + w - 1)
        py = min(max(point[1], y), y + h - 1)
        distance = (px - point[0]) ** 2 + (py - point[1]) ** 2
        if best is None or distance < best[0]:
            best = (distance, (px, py))
    return best[1]


def split(displays):
    """(the shared display or None, the owner's displays in order, the main display's index among them)."""
    shared = next((row for row in displays if row["shared"]), None)
    owners = [row for row in displays if not row["shared"] and not row.get("mirrors")]
    main = next((index for index, row in enumerate(owners) if row.get("main")), 0)
    return shared, owners, main


def run_window(row, environment):
    """Whether a window is a leased run's: an ordinary window whose owner a lease launched, or one unreadable."""
    if row.get("layer", 0) != 0:
        return False
    env = environment(row["pid"])
    if env is None:
        return True
    return bool(env.get("THRUM_VIRTUAL_DISPLAY_ID")) or env.get("THRUM_DISPLAY", "").startswith(SHARED_NAME)


# ---- The real system, through CoreGraphics with no AppKit. ----

class _Point(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]


class _Size(ctypes.Structure):
    _fields_ = [("width", ctypes.c_double), ("height", ctypes.c_double)]


class _Rect(ctypes.Structure):
    _fields_ = [("origin", _Point), ("size", _Size)]


def _rect(r):
    return [r.origin.x, r.origin.y, r.size.width, r.size.height]


class Quartz:
    """The live displays, windows and pointer. Every call here works without a privacy grant."""

    def __init__(self):
        cg = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
        cf = ctypes.CDLL("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")
        self.cg, self.cf = cg, cf
        self.libc = ctypes.CDLL(None, use_errno=True)
        u32, i32, vp = ctypes.c_uint32, ctypes.c_int32, ctypes.c_void_p
        cg.CGGetOnlineDisplayList.argtypes = [u32, ctypes.POINTER(u32), ctypes.POINTER(u32)]
        cg.CGGetOnlineDisplayList.restype = i32
        cg.CGDisplayBounds.argtypes = [u32]
        cg.CGDisplayBounds.restype = _Rect
        for name in ("CGDisplayVendorNumber", "CGDisplayModelNumber", "CGDisplaySerialNumber",
                     "CGDisplayMirrorsDisplay", "CGDisplayIsBuiltin"):
            getattr(cg, name).argtypes = [u32]
            getattr(cg, name).restype = u32
        cg.CGMainDisplayID.restype = u32
        cg.CGEventCreate.argtypes = [vp]
        cg.CGEventCreate.restype = vp
        cg.CGEventGetLocation.argtypes = [vp]
        cg.CGEventGetLocation.restype = _Point
        cg.CGWarpMouseCursorPosition.argtypes = [_Point]
        cg.CGWarpMouseCursorPosition.restype = i32
        cg.CGAssociateMouseAndMouseCursorPosition.argtypes = [ctypes.c_bool]
        cg.CGAssociateMouseAndMouseCursorPosition.restype = i32
        cg.CGBeginDisplayConfiguration.argtypes = [ctypes.POINTER(vp)]
        cg.CGBeginDisplayConfiguration.restype = i32
        cg.CGConfigureDisplayOrigin.argtypes = [vp, u32, i32, i32]
        cg.CGConfigureDisplayOrigin.restype = i32
        cg.CGCompleteDisplayConfiguration.argtypes = [vp, u32]
        cg.CGCompleteDisplayConfiguration.restype = i32
        cg.CGCancelDisplayConfiguration.argtypes = [vp]
        cg.CGCancelDisplayConfiguration.restype = i32
        cg.CGWindowListCopyWindowInfo.argtypes = [u32, u32]
        cg.CGWindowListCopyWindowInfo.restype = vp
        cg.CGRectMakeWithDictionaryRepresentation.argtypes = [vp, ctypes.POINTER(_Rect)]
        cg.CGRectMakeWithDictionaryRepresentation.restype = ctypes.c_bool
        cf.CFRelease.argtypes = [vp]
        cf.CFArrayGetCount.argtypes = [vp]
        cf.CFArrayGetCount.restype = ctypes.c_long
        cf.CFArrayGetValueAtIndex.argtypes = [vp, ctypes.c_long]
        cf.CFArrayGetValueAtIndex.restype = vp
        cf.CFDictionaryGetValue.argtypes = [vp, vp]
        cf.CFDictionaryGetValue.restype = vp
        cf.CFNumberGetValue.argtypes = [vp, ctypes.c_int, vp]
        cf.CFNumberGetValue.restype = ctypes.c_bool
        cf.CFStringCreateWithCString.argtypes = [vp, ctypes.c_char_p, u32]
        cf.CFStringCreateWithCString.restype = vp
        self.keys = {name: cf.CFStringCreateWithCString(None, name.encode(), 0x08000100)
                     for name in ("kCGWindowLayer", "kCGWindowOwnerPID", "kCGWindowBounds")}
        self._environments = {}

    def displays(self):
        cg = self.cg
        ids = (ctypes.c_uint32 * 64)()
        count = ctypes.c_uint32()
        if cg.CGGetOnlineDisplayList(64, ids, ctypes.byref(count)):
            raise RuntimeError("CGGetOnlineDisplayList failed")
        main = cg.CGMainDisplayID()
        rows = []
        for display in ids[:count.value]:
            identity = (cg.CGDisplayVendorNumber(display), cg.CGDisplayModelNumber(display),
                        cg.CGDisplaySerialNumber(display))
            rows.append({"id": display, "rect": _rect(cg.CGDisplayBounds(display)),
                         "shared": identity == SHARED_IDENTITY, "main": display == main,
                         "mirrors": cg.CGDisplayMirrorsDisplay(display), "builtin": bool(cg.CGDisplayIsBuiltin(display))})
        return rows

    def pointer(self):
        event = self.cg.CGEventCreate(None)
        if not event:
            raise RuntimeError("CGEventCreate failed")
        try:
            point = self.cg.CGEventGetLocation(event)
        finally:
            self.cf.CFRelease(event)
        return (point.x, point.y)

    def warp(self, point):
        error = self.cg.CGWarpMouseCursorPosition(_Point(*point))
        # Reassociating the mouse after a warp ends the quarter-second pause macOS gives local events.
        self.cg.CGAssociateMouseAndMouseCursorPosition(True)
        return error

    def place(self, display, origin):
        cg = self.cg
        config = ctypes.c_void_p()
        error = cg.CGBeginDisplayConfiguration(ctypes.byref(config))
        if error:
            return error
        error = cg.CGConfigureDisplayOrigin(config, display, int(origin[0]), int(origin[1]))
        if error:
            cg.CGCancelDisplayConfiguration(config)
            return error
        # For the login session. No fade: a fade on the shared display makes the whole configuration fail with
        # kCGErrorNotImplemented (1006), measured on 18 December 2026.
        return cg.CGCompleteDisplayConfiguration(config, 1)  # kCGConfigureForSession

    def windows(self):
        cf = self.cf
        array = self.cg.CGWindowListCopyWindowInfo(1 | 16, 0)  # on screen only, excluding desktop elements
        if not array:
            return []
        rows = []
        try:
            for index in range(cf.CFArrayGetCount(array)):
                entry = cf.CFArrayGetValueAtIndex(array, index)
                layer, pid = ctypes.c_int64(), ctypes.c_int64()
                rect = _Rect()
                number = cf.CFDictionaryGetValue(entry, self.keys["kCGWindowLayer"])
                owner = cf.CFDictionaryGetValue(entry, self.keys["kCGWindowOwnerPID"])
                bounds = cf.CFDictionaryGetValue(entry, self.keys["kCGWindowBounds"])
                if not (number and owner and bounds):
                    continue
                cf.CFNumberGetValue(number, 4, ctypes.byref(layer))
                cf.CFNumberGetValue(owner, 4, ctypes.byref(pid))
                if not self.cg.CGRectMakeWithDictionaryRepresentation(bounds, ctypes.byref(rect)):
                    continue
                rows.append({"pid": pid.value, "layer": layer.value, "rect": _rect(rect)})
        finally:
            cf.CFRelease(array)
        return rows

    def environment(self, pid):
        """The THRUM_ variables of a process's environment, or None when it cannot be read."""
        libc = self.libc
        size = ctypes.c_size_t(1 << 20)
        buffer = ctypes.create_string_buffer(size.value)
        mib = (ctypes.c_int * 3)(1, 49, pid)  # CTL_KERN, KERN_PROCARGS2
        if libc.sysctl(mib, 3, buffer, ctypes.byref(size), None, ctypes.c_size_t(0)):
            return None
        env = {}
        for part in buffer.raw[:size.value].split(b"\0"):
            if part.startswith(b"THRUM_") and b"=" in part:
                key, _, value = part.decode("utf-8", "replace").partition("=")
                env[key] = value
        return env


class FileWorld:
    """A faked system read from a state folder's ``world.json``: displays, windows, environments and the pointer.

    Moves are written back to the world and appended to ``world-events.jsonl``. ``place`` is "accept", "refuse"
    (an error), "snap" (macOS keeps the display sharing an edge) or "move-owner" (an owner's display moves too).
    With ``configure_freezes`` set, a process that has placed a display through its world reads the display list as
    it was just after that placement from then on, as CoreGraphics does on the real system.
    """

    def __init__(self, path):
        self.path = Path(path)
        self.events = self.path.with_name("world-events.jsonl")
        self.frozen = None

    def _read(self):
        return json.loads(self.path.read_text())

    def _write(self, world):
        partial = self.path.with_suffix(".partial")
        partial.write_text(json.dumps(world))
        partial.replace(self.path)

    def _event(self, **row):
        with self.events.open("a") as stream:
            stream.write(json.dumps({"t": time.time(), "pid": os.getpid(), **row}) + "\n")

    def displays(self):
        if self.frozen is not None:
            return json.loads(json.dumps(self.frozen))
        return self._read()["displays"]

    def pointer(self):
        return tuple(self._read()["pointer"])

    def windows(self):
        return self._read().get("windows", [])

    def environment(self, pid):
        env = self._read().get("environments", {}).get(str(pid), {})
        return env

    def warp(self, point):
        world = self._read()
        self._event(event="warp", fro=world["pointer"], to=list(point), buttons=world.get("buttons", 0))
        world["pointer"] = list(point)
        self._write(world)
        return 0

    def place(self, display, origin):
        world = self._read()
        mode = world.get("place", "accept")
        self._event(event="place", display=display, origin=list(origin), mode=mode)
        if mode == "refuse":
            return 1001  # kCGErrorFailure
        for row in world["displays"]:
            if row["id"] == display:
                if mode == "snap":
                    owner = next(other for other in world["displays"] if other.get("main"))
                    x, y, w, h = owner["rect"]
                    row["rect"][:2] = [x + w, y + h - 100]
                else:
                    row["rect"][:2] = list(origin)
            elif mode == "move-owner" and not row.get("main"):
                row["rect"][0] += 10
        self._write(world)
        if world.get("configure_freezes"):
            self.frozen = world["displays"]
        return 0


def system_for(state):
    """The real system only for the per-user state folder; any other folder gets its faked world or nothing."""
    state = Path(state)
    if state.resolve() == state_directory().resolve():
        return Quartz()
    world = paths(state)["world"]
    return FileWorld(world) if world.exists() else None


# ---- The guard. ----

class Guard:
    def __init__(self, system, state, clock=time.monotonic, now=time.time, checkout="", placer=None):
        self.system = system
        self.state = Path(state)
        self.clock = clock
        self.now = now
        self.placer = placer or (lambda display, origin: place_in_child(self.state, display, origin))
        self.displays = []
        self.next_displays = self.next_windows = float("-inf")
        self.refused_key = None
        self.retry_at = None
        self.report = {"pid": os.getpid(), "version": VERSION, "started": round(now(), 3), "checkout": checkout,
                       "placement": None,
                       "placed": [], "refusal": None, "waiting_for": [], "returns": 0, "last_return": None}
        self._written = None

    def write(self):
        text = json.dumps(self.report, indent=1)
        if text == self._written:
            return
        where = paths(self.state)["status"]
        partial = where.with_suffix(".partial")
        partial.write_text(text + "\n")
        partial.replace(where)
        self._written = text

    def read_displays(self):
        self.displays = self.system.displays()
        shared, owners, _ = split(self.displays)
        if shared is not None and owners:
            self.report["placement"] = {"shared": shared["rect"], "owners": [row["rect"] for row in owners],
                                        **arrangement(shared["rect"], [row["rect"] for row in owners])}
        return shared, owners

    def key(self):
        return tuple(tuple(row["rect"]) for row in sorted(self.displays, key=lambda row: row["id"]))

    def step(self):
        """One tick: the display list when due, a pending placement when due, then the pointer. False to exit."""
        t = self.clock()
        if t >= self.next_displays:
            self.next_displays = t + DISPLAY_POLL
            shared, owners = self.read_displays()
            if shared is None:
                return False
            if owners and self.report["placement"]["touch"] not in ("corner", "corners", "apart"):
                if self.refused_key is not None and (self.refused_key != self.key() or
                                                     self.retry_at is not None and t >= self.retry_at):
                    self.refused_key = None  # A reconfiguration, or an error's wait over: try again by the same rule.
                if self.refused_key is None and t >= self.next_windows:
                    self.next_windows = t + WINDOW_POLL
                    self.place(shared, owners)
            else:
                self.report["waiting_for"] = []
        self.return_pointer()
        self.write()
        return True

    def place(self, shared, owners):
        busy = [row for row in self.system.windows()
                if contact(row["rect"], shared["rect"])[0] == "overlap" and run_window(row, self.system.environment)]
        self.report["waiting_for"] = sorted({row["pid"] for row in busy})
        if busy:
            return
        _, _, main = split(self.displays)
        rects = [row["rect"] for row in owners]
        target = corner_placement(rects, shared["rect"][2:], main)
        before = {row["id"]: list(row["rect"]) for row in owners}
        if target is None:
            self.refuse({"reason": "no corner of the owner's displays is free"})
            return
        error = self.placer(shared["id"], target["origin"])
        shared_after, owners_after = self.read_displays()
        row = {"time": round(self.now(), 3), "from": shared["rect"][:2], "asked": target["origin"],
               "corner": target["corner"], "error": error}
        if shared_after is None:
            return
        moved = [row_["id"] for row_ in owners_after if before.get(row_["id"]) != row_["rect"]]
        row["got"] = shared_after["rect"][:2]
        if error:
            self.refuse({**row, "reason": f"the display configuration returned error {error}"})
            self.retry_at = self.clock() + ERROR_RETRY
        elif moved:
            self.refuse({**row, "reason": "an owner's display moved with the shared display", "moved": moved})
        elif not corner_only(shared_after["rect"], [r["rect"] for r in owners_after]):
            self.refuse({**row, "reason": "macOS kept another arrangement", **self.report["placement"]})
        else:
            self.report["refusal"] = None
            self.report["placed"] = (self.report["placed"] + [row])[-HISTORY:]

    def refuse(self, row):
        self.refused_key = self.key()
        self.retry_at = None
        self.report["refusal"] = {"time": round(self.now(), 3), **row}

    def return_pointer(self):
        shared, owners, _ = split(self.displays)
        if shared is None or not owners:
            return
        point = self.system.pointer()
        if not any(inside(point, row["rect"]) for row in [shared, *owners]):
            # Outside every display as last read: the displays have moved since, so read them now rather than at
            # the next display poll.
            shared, owners = self.read_displays()
            if shared is None or not owners:
                return
        if not inside(point, shared["rect"]) or any(inside(point, row["rect"]) for row in owners):
            return
        # Read the arrangement afresh before any move, so a moment-old one never moves a pointer on the owner's
        # screens. The read is true because this process never configures a display (see place_in_child).
        shared, owners = self.read_displays()
        point = self.system.pointer()
        if shared is None or not owners or not inside(point, shared["rect"]) or \
                any(inside(point, row["rect"]) for row in owners):
            return
        target = nearest(point, [row["rect"] for row in owners])
        error = self.system.warp(target)
        self.report["returns"] += 1
        self.report["last_return"] = {"time": round(self.now(), 3), "from": list(point), "to": list(target),
                                      "error": error}


def place_in_child(state, display, origin):
    """Place the shared display from a short-lived child, so the guard's own view of display bounds stays live.
    Returns the configuration's error code, or a negative number when the child gave none."""
    try:
        done = subprocess.run([sys.executable, "-I", "-c", SOURCE, "place", "--state", str(Path(state).resolve()),
                               "--display", str(display), "--x", str(int(origin[0])), "--y", str(int(origin[1]))],
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=PLACE_TIMEOUT,
                              cwd="/")
    except (OSError, subprocess.TimeoutExpired):
        return -1
    text = done.stdout.strip()
    return int(text) if done.returncode == 0 and text.lstrip("-").isdigit() else -2


def place_once(state, display, origin):
    """The ``place`` child: one display configuration for the session, through this state folder's system."""
    system = system_for(state)
    if system is None:
        return -3
    return system.place(display, origin)


def lock_owner(state):
    """(held, PID the running guard published or None)."""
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


def shared_online(system):
    return system is not None and split(system.displays())[0] is not None


def run(state, checkout="", sleep=time.sleep):
    state = Path(state)
    state.mkdir(parents=True, exist_ok=True, mode=0o700)
    system = system_for(state)
    if not shared_online(system):
        return 0
    fd = os.open(paths(state)["lock"], os.O_CREAT | os.O_RDWR | getattr(os, "O_NOFOLLOW", 0), 0o600)
    for attempt in range(5):
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            break
        except BlockingIOError:
            # A status probe holds a shared lock for an instant; only a running guard holds it for longer.
            if attempt == 4:
                os.close(fd)
                return LOST_RACE_EXIT
            time.sleep(0.05)
    os.ftruncate(fd, 0)
    os.pwrite(fd, f"{os.getpid()}\n".encode(), 0)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    signal.signal(signal.SIGHUP, signal.SIG_IGN)
    guard = Guard(system, state, checkout=checkout)
    outcome = "display_gone"
    try:
        while guard.step():
            sleep(POINTER_POLL)
    except BaseException as failure:
        outcome = f"{type(failure).__name__}: {failure}"
        raise
    finally:
        guard.report.update(ended=round(time.time(), 3), outcome=outcome)
        try:
            guard.write()
        except OSError:
            pass
        os.close(fd)
    return 0


def command(state):
    return [sys.executable, "-I", str(Path(__file__).resolve()), "run", "--state", str(Path(state).resolve()),
            "--checkout", str(Path(__file__).resolve().parent.parent)]


_STARTED = []


def ensure(state=None, spawn=None):
    """Start a guard when the shared display is online and none is running. Never waits on it.

    Returns {"pointer_guard": "running" | "started" | "not started" | "failed", ...}.
    """
    state = Path(state or state_directory())
    held, pid = lock_owner(state)
    replaced = None
    if held:
        running = running_version(state, pid)
        if running is None or running >= VERSION or not pid:
            return {"pointer_guard": "running", "pid": pid}
        # A guard from older code: end it (a guard ends cleanly on SIGTERM and holds nothing else) and start ours.
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass
        deadline = time.monotonic() + 3.0
        while lock_owner(state)[0] and time.monotonic() < deadline:
            time.sleep(0.05)
        if lock_owner(state)[0]:
            return {"pointer_guard": "running", "pid": pid, "reason": "an older guard did not end"}
        replaced = {"pid": pid, "version": running}
    system = system_for(state)
    if system is None:
        return {"pointer_guard": "not started", "reason": "a private state folder with no faked world"}
    if not shared_online(system):
        return {"pointer_guard": "not started", "reason": "the shared display is not online"}
    try:
        state.mkdir(parents=True, exist_ok=True, mode=0o700)
        with paths(state)["log"].open("a") as log:
            child = (spawn or subprocess.Popen)(command(state), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                                stderr=log, start_new_session=True, close_fds=True, cwd="/")
    except OSError as failure:
        return {"pointer_guard": "failed", "reason": f"could not start the pointer guard: {failure}",
                "log": str(paths(state)["log"])}
    _STARTED.append(child)  # Kept so the caller's exit, not a collection, lets the guard go.
    if replaced:
        return {"pointer_guard": "replaced", "pid": child.pid, "replaced": replaced}
    return {"pointer_guard": "started", "pid": child.pid}


def running_version(state, pid):
    """The running guard's version from its status file (1 for a guard that records none), or None when the file
    is not that guard's yet."""
    try:
        recorded = json.loads(paths(state)["status"].read_text())
    except (OSError, ValueError):
        return None
    if recorded.get("pid") != pid or recorded.get("ended"):
        return None
    return recorded.get("version", 1)


def report(state=None, started=None):
    """Whether a guard is running and how the shared display is placed, for the status command."""
    state = Path(state or state_directory())
    held, pid = lock_owner(state)
    status = paths(state)["status"]
    try:
        recorded = json.loads(status.read_text()) if status.exists() else None
    except (OSError, ValueError):
        recorded = None
    row = {"running": held, "pid": pid, **({"start": started} if started else {})}
    system = system_for(state)
    try:
        displays = system.displays() if system is not None else []
    except Exception as failure:  # A report never fails the status command.
        displays, row["displays_error"] = [], str(failure)
    shared, owners, _ = split(displays)
    if shared is None:
        row["placement"] = {"online": False}
    elif owners:
        rects = [owner["rect"] for owner in owners]
        row["placement"] = {"online": True, "shared": shared["rect"], "owners": rects,
                            **arrangement(shared["rect"], rects)}
    if recorded is not None:
        row.update({key: recorded.get(key) for key in ("refusal", "waiting_for", "placed", "returns", "last_return",
                                                       "checkout", "ended", "outcome")})
        row["version"] = recorded.get("version", 1)
    return row


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("command", choices=("run", "status", "place"))
    parser.add_argument("--state", type=Path, default=None, help=argparse.SUPPRESS)
    parser.add_argument("--checkout", default="", help=argparse.SUPPRESS)
    for name in ("--display", "--x", "--y"):
        parser.add_argument(name, type=int, default=None, help=argparse.SUPPRESS)
    args = parser.parse_args(argv)
    state = args.state or state_directory()
    if args.command == "run":
        return run(state, args.checkout)
    if args.command == "place":
        print(place_once(state, args.display, (args.x, args.y)), flush=True)
        return 0
    print(json.dumps(report(state), indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
