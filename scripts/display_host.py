"""The display host: the one process per user that owns the shared virtual display.

A lease (``scripts/background_launch.py``) starts a host when it finds none, then asks it for a
run area over a per-user local connection. The open connection is the hold, so the kernel ends
it when its holder dies. The host is held by a kernel lock for its life, so of several started
together one runs and the others exit. It creates the display through its own ``virtual-display
display`` child, which inherits that lock, so no second display can be created until the first
is gone.

The host keeps the display until the user logs out, the Mac restarts, the host is killed or the
stop command ends it: every creation leaves WindowServer polling ColorSync for the rest of the
boot, so a boot creates the display as few times as possible. Before each creation the host
counts it in a per-user record keyed by the kernel's boot session UUID, refuses once the boot's budget
is spent, and refuses when the ColorSync daemons are already as busy as a spent budget would
make them. A refusal is answered to the waiting leases and the host exits; nothing retries.

Any failure of a host after it starts is such a refusal: it names the failure, the host's error output
goes to its log, and the boot's record keeps it so a lease whose host has gone reports it. A refusal
that will come again for the rest of the boot (a display identity other than the recorded one, or the
display child's own deferral) is held in the record and returned to every later lease of the boot
without a creation. A lease states its own checkout's budget and threshold, and the host applies the
lower of each from then on; nothing a lease states raises either.

The host belongs to no run. It needs nothing from the checkout that started it once running:
this module imports only the standard library, and it runs from a private copy of the helper.
Nothing here needs root, holds a sleep assertion, or deletes or edits macOS's display records.

Commands: ``status`` reports the running host and the boot's creation record; ``stop`` ends the
host when no lease is held; ``audit [PATH ...]`` names every checkout whose code can create a
virtual display other than through a display host speaking this protocol.
"""

import argparse
import ctypes
import datetime
import fcntl
import json
import os
from pathlib import Path
import platform
import re
import selectors
import shutil
import signal
import socket
import subprocess
import sys
import time

# The protocol between leases and the host. 2: the kept display, the creation budget and the stop
# command. A host never replaces another automatically, so this changes only when a lease and a host
# could no longer understand each other.
PROTOCOL = 2
# The shared display's one mode is 3456x2234 points: a two-by-two grid of run areas of
# 1728x1117 points, the size a lease's own display had. Rectangles are x, y, width and height
# in points from the display's top-left corner.
DISPLAY_POINTS = (3456, 2234)
AREA_POINTS = (1728, 1117)
GRID = (2, 2)
AREAS = [(column * AREA_POINTS[0], row * AREA_POINTS[1], *AREA_POINTS)
         for row in range(GRID[1]) for column in range(GRID[0])]
SHARED_NAME = "Thrum Shared Display"
QUERY_TIMEOUT = 10.0
DISPLAY_READY_TIMEOUT = 30.0
VISIBLE_WAIT = 8.0
STOP_TERM = 0.5
REMEDY_UUID = ("macOS gave the shared display a different UUID than the one recorded for it. Update "
               "scripts/virtual_display.m for this macOS so the one identity keeps its UUID; the record "
               "is left unchanged and no new display identity is allowed.")
REMEDY_UNHEALTHY = ("Display services are not answering. The host created nothing. Do not retry in a loop; "
                    "report the Mac as unhealthy.")

# The creation budget: displays the host may create in one boot of the Mac. A constant: no argument,
# environment variable or file raises it. Each creation leaves WindowServer asking ColorSync display
# services for profiles about twice every 5.05 s until WindowServer restarts.
CREATION_BUDGET = 5
REMEDY_RESTART = ("Restart the Mac (or log out and in), which restarts WindowServer and clears the load every "
                  "display creation leaves. Do not retry: the tools refuse until then.")
# The load gate: the rate at which colorsync.displayservices logs display-profile requests from
# WindowServer, read from the unified log without root over four of its 5.05 s periods. The
# threshold is the reading a spent budget would give: the reading before any creation plus the budget
# times the rise one creation caused, from the readings tracked in
# tests/fixtures/platform-runtime-mac/colorsync-readings.json.
READING_UNIT = "display-profile requests per second"
READING_WINDOW = 4 * 5.05
READING_TIMEOUT = 60.0
READING_THRESHOLD = 1.39
READING_PREDICATE = ('process == "colorsync.displayservices" AND '
                     'eventMessage CONTAINS "received XPC_DISPLAY_INFO_REQUEST"')
REMEDY_HELD = ("This refusal will come again for the rest of the boot, so it is held: every lease of this boot "
               "returns it without creating a display. A restart of the Mac clears it.")
# A display that did not appear in time is not held: the Mac's load decides it, and a later creation may succeed.
TIMED_OPERATIONS = ("wait for the display to start", "wait for extended CoreGraphics display",
                    "wait for NSScreen ID and localized name")
# A host that finds another holding the lock exits with this status: it lost the start race, which is not a
# failed start. The holder writes its process ID into the lock file, so a lease can wait for it.
LOST_RACE_EXIT = 3
STOP_COMMAND = "python3 scripts/display_host.py stop"
AUDIT_COMMAND = "python3 scripts/display_host.py audit"


def state_directory():
    """Per user and outside any checkout, so every checkout shares one host and one record."""
    return Path.home() / "Library/Application Support/Thrum/virtual-display"


def paths(state):
    """The host's files. ``host.lock`` and ``host.sock`` are the names a WP10 host and lease use:
    ``host.lock`` is kept a directory, which a WP10 host cannot open, and ``host.sock`` points at
    the running host, which answers a WP10 lease with a protocol mismatch, or is a plain file that
    a WP10 lease cannot connect to. The UUID record is shared with WP10."""
    return {"lock": state / "display.lock", "socket": state / "display.sock", "uuid": state / "display-uuid",
            "log": state / "host.log", "record": state / "creations.json",
            "child_errors": state / "display-child.err",
            "legacy_lock": state / "host.lock", "legacy_socket": state / "host.sock"}


def gate_values():
    """The creation budget and the load gate's threshold of this checkout, which a lease states to the host."""
    return {"budget": CREATION_BUDGET, "threshold": READING_THRESHOLD}


def _gate_number(value, integer):
    """A stated gate value, or None when it is not a finite number of the right kind."""
    if isinstance(value, bool) or not isinstance(value, int if integer else (int, float)):
        return None
    return value if value >= 0 and value == value and value != float("inf") else None


def recorded_gate(record):
    gate = record.get("gate")
    return gate if isinstance(gate, dict) else {}


def recorded_limit(gate, key):
    stated = gate.get(key)
    return _gate_number(stated.get("value"), key == "budget") if isinstance(stated, dict) else None


def gate_in_force(record, checkout=""):
    """The budget and threshold a creation is checked against: this code's constants, lowered by any
    lease of this boot that stated lower ones. Each comes with where it came from."""
    held = recorded_gate(record)
    own = {"source": "the host's code", "checkout": checkout} if checkout else {"source": "this checkout's code"}
    result = {}
    for key, value in gate_values().items():
        number = recorded_limit(held, key)
        if number is not None and number < value:
            result[key], result[key + "_from"] = number, {k: v for k, v in held[key].items() if k != "value"}
        else:
            result[key], result[key + "_from"] = value, own
    return result


def log(state, **row):
    path = paths(state)["log"]
    try:
        if path.exists() and path.stat().st_size > 1 << 20:
            path.replace(path.with_suffix(".log.1"))
        with path.open("a") as stream:
            stream.write(json.dumps({"time": round(time.time(), 3), "host_pid": os.getpid(), **row}) + "\n")
    except OSError:
        pass


class _Timeval(ctypes.Structure):
    _fields_ = [("sec", ctypes.c_long), ("usec", ctypes.c_int32)]


def boot_time():
    """The kernel's boot time in seconds. macOS moves it by fractions of a second when it corrects the
    clock, so it dates a boot but does not name one."""
    libc = ctypes.CDLL(None, use_errno=True)
    value = _Timeval()
    size = ctypes.c_size_t(ctypes.sizeof(value))
    if libc.sysctlbyname(b"kern.boottime", ctypes.byref(value), ctypes.byref(size), None, ctypes.c_size_t(0)):
        raise OSError(ctypes.get_errno(), "sysctl kern.boottime failed")
    return value.sec + value.usec / 1e6


def boot_id():
    """The kernel's boot session UUID, which names this boot of the Mac and stays fixed for all of it."""
    libc = ctypes.CDLL(None, use_errno=True)
    value = ctypes.create_string_buffer(64)
    size = ctypes.c_size_t(len(value))
    if libc.sysctlbyname(b"kern.bootsessionuuid", value, ctypes.byref(size), None, ctypes.c_size_t(0)):
        raise OSError(ctypes.get_errno(), "sysctl kern.bootsessionuuid failed")
    return value.value.decode()


# Records written before the boot was named by its session UUID were keyed by the boot time, which
# drifts by fractions of a second within a boot; such a record is this boot's when its time is this close.
LEGACY_BOOT = re.compile(r"\d+\.\d{6}")
LEGACY_BOOT_TOLERANCE = 60


def _same_legacy_boot(recorded):
    return bool(LEGACY_BOOT.fullmatch(recorded)) and abs(float(recorded) - boot_time()) < LEGACY_BOOT_TOLERANCE


class ReadingUnavailable(Exception):
    pass


def _log_time(stamp):
    return datetime.datetime.strptime(stamp, "%Y-%m-%d %H:%M:%S.%f").timestamp()


def colorsync_reading(window=None):
    """How busy the ColorSync display services are: display-profile requests a second over the last
    ``window`` seconds, counted in the unified log. Needs no root and changes nothing."""
    window = READING_WINDOW if window is None else window
    end = time.time()
    command = ["/usr/bin/log", "show", "--last", f"{int(window) + 2}s", "--info", "--style", "compact",
               "--predicate", READING_PREDICATE]
    started = time.monotonic()
    try:
        result = subprocess.run(command, capture_output=True, encoding="utf-8", errors="replace",
                                timeout=READING_TIMEOUT, stdin=subprocess.DEVNULL)
    except subprocess.TimeoutExpired:
        raise ReadingUnavailable(f"the unified log did not answer within {READING_TIMEOUT:g} s") from None
    except OSError as failure:
        raise ReadingUnavailable(f"the unified log could not be read: {failure}") from None
    if result.returncode != 0:
        raise ReadingUnavailable(f"log show exited {result.returncode}: {result.stderr.strip()[:200]}")
    stamps = []
    for line in result.stdout.splitlines():
        match = re.match(r"(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\.\d+)", line)
        if match and "XPC_DISPLAY_INFO_REQUEST" in line:
            stamps.append(_log_time(match.group(1)))
    requests = sum(1 for stamp in stamps if end - window <= stamp <= end)
    return {"value": round(requests / window, 3), "unit": READING_UNIT, "requests": requests,
            "window_s": window, "time": round(end, 3), "read_s": round(time.monotonic() - started, 3),
            "method": "log show: " + READING_PREDICATE}


# The per-boot creation record --------------------------------------------------------------------
def _write_json(path, value):
    partial = path.with_name(path.name + ".partial")
    with partial.open("w") as stream:
        stream.write(json.dumps(value, indent=1) + "\n")
        stream.flush()
        os.fsync(stream.fileno())
    partial.replace(path)


def read_record(state, boot):
    """The creation record for this boot, or raises Refused when it cannot be read. A record from an
    earlier boot counts nothing."""
    path = paths(state)["record"]
    if not path.exists() and not path.is_symlink():
        return {"boot": boot, "creations": []}
    try:
        record = json.loads(path.read_text())
        if not isinstance(record, dict) or not isinstance(record.get("boot"), str) or \
                not isinstance(record.get("creations"), list):
            raise ValueError("not a creation record")
    except (OSError, ValueError) as failure:
        raise Refused({"result": "deferred", "operation": "read the display creation record",
                       "reason": "creation record unreadable", "file": str(path), "error": str(failure),
                       "budget": CREATION_BUDGET,
                       "remedy": (f"The record {path} could not be read, so the boot's creation budget counts as "
                                  "spent. " + REMEDY_RESTART + " After the restart, move the unreadable file "
                                  "aside so a new record starts.")}) from None
    if record["boot"] != boot:
        if _same_legacy_boot(record["boot"]):
            return {**record, "boot": boot}
        return {"boot": boot, "creations": [], "last_reading": record.get("last_reading")}
    return record


def record_status(state, boot=None, checkout=""):
    """The boot's creation count, the budget and threshold in force with where each came from, the last
    reading and any refusal, read without changing anything."""
    boot = boot_id() if boot is None else boot
    try:
        record = read_record(state, boot)
    except Refused as refused:
        return {"boot": boot, "creations": None, "budget": CREATION_BUDGET, "record_error": refused.row}
    return {"boot": boot, "creations": len(record["creations"]), **gate_in_force(record, checkout),
            "last_reading": record.get("last_reading"), "last_refusal": record.get("last_refusal"),
            "held_refusal": record.get("held_refusal")}


def screens_command(binary):
    return [str(binary), "screens"]


def display_command(binary, lock_fd):
    return [str(binary), "display", str(lock_fd)]


def query_displays(binary, timeout=None):
    """One timed display-list query: (seconds, screens), or (seconds, None) with no answer in time."""
    timeout = QUERY_TIMEOUT if timeout is None else timeout
    started = time.monotonic()
    try:
        result = subprocess.run(screens_command(binary), capture_output=True, text=True, timeout=timeout,
                                stdin=subprocess.DEVNULL)
    except subprocess.TimeoutExpired:
        return time.monotonic() - started, None
    failure = {"result": "deferred", "operation": "display-list query", "exit": result.returncode,
               "stderr": result.stderr.strip()[-2000:], "macOS": platform.mac_ver()[0],
               "remedy": ("The display helper's `screens` command failed; its error output is in the host log. "
                          "Do not retry in a loop; report what it says.")}
    if result.returncode != 0:
        raise Refused({**failure, "reason": f"the screens helper exited {result.returncode}"})
    try:
        screens = json.loads(result.stdout).get("screens")
        if not isinstance(screens, list):
            raise ValueError("no list of screens")
    except (ValueError, AttributeError) as unparsed:
        raise Refused({**failure, "reason": "the screens helper's output did not parse", "error": str(unparsed),
                       "output": result.stdout.strip()[:500]}) from None
    return time.monotonic() - started, screens


def _readline(stream, seconds):
    end = time.monotonic() + seconds
    with selectors.DefaultSelector() as selector:
        selector.register(stream, selectors.EVENT_READ)
        while time.monotonic() < end:
            if selector.select(max(0, end - time.monotonic())):
                return stream.readline()
    return None


REMEDY_HELPER = "Rerun on a macOS build supporting CGVirtualDisplay or update the repository helper."
READY_KEYS = ("display_id", "uuid", "name")


def child_errors(state):
    """The display child's error output so far, for the host log."""
    try:
        return paths(state)["child_errors"].read_text(errors="replace").strip()[-4000:]
    except OSError:
        return ""


def create_display(binary, lock_fd, state):
    """Start the display child. Returns (child, ready row) or raises Refused. The child's error output
    goes to a file beside the host log and is copied into the log when the child fails."""
    with paths(state)["child_errors"].open("w") as errors:
        child = subprocess.Popen(display_command(binary, lock_fd), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                 stderr=errors, text=True, pass_fds=(lock_fd,), start_new_session=True)
    line = _readline(child.stdout, DISPLAY_READY_TIMEOUT)
    base = {"result": "deferred", "macOS": platform.mac_ver()[0]}
    if line is None:
        row = {**base, "operation": "wait for the display to start", "reason": "the display did not appear in time",
               "seconds": DISPLAY_READY_TIMEOUT}
    elif not line.strip():
        remove_display(child, timeout=5)
        row = {**base, "operation": "wait for the display to start",
               "reason": f"the display child exited without a result ({child.returncode})"}
    else:
        try:
            row = json.loads(line)
            if not isinstance(row, dict):
                raise ValueError("not an object")
        except ValueError as unparsed:
            row = {**base, "operation": "read the display child's result",
                   "reason": "the display child's output did not parse", "error": str(unparsed),
                   "output": line.strip()[:500]}
        else:
            if row.get("result") == "ready" and not all(key in row for key in READY_KEYS):
                row = {**base, "operation": "read the display child's result",
                       "reason": "the display child's ready lacks " +
                                 ", ".join(key for key in READY_KEYS if key not in row), "output": line.strip()[:500]}
            elif row.get("result") not in ("ready", "deferred"):
                row = {**base, "operation": "read the display child's result",
                       "reason": "the display child's output is not a result", "output": line.strip()[:500]}
            elif row.get("result") == "deferred":
                # The child's own deferral comes again for the rest of the boot, unless it only waited too long.
                row = {**row, "reason": row.get("reason") or f"the display child deferred: {row.get('operation')}",
                       "held": row.get("operation") not in TIMED_OPERATIONS}
    if row.get("result") != "ready":
        remove_display(child)
        stderr = child_errors(state)
        raise Refused({**row, "result": "deferred", "remedy": row.get("remedy") or REMEDY_HELPER,
                       **({"stderr": stderr} if stderr else {})})
    return child, row


def remove_display(child, timeout=30):
    if child is None:
        return
    try:
        child.stdin.close()
    except OSError:
        pass
    try:
        child.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        child.kill()
        child.wait(timeout=5)


_REAL_DISPLAY_COMMAND = display_command


class Refused(Exception):
    def __init__(self, row):
        super().__init__(row.get("operation", "display host refused"))
        self.row = row


# struct kinfo_proc from <sys/sysctl.h>, as scripts/background_launch.py reads it.
_KINFO_SIZE, _STAT, _PID = 648, 36, 40
_ZOMBIE = 5


def group_members(pgid):
    """Live processes of a process group, without zombies."""
    import ctypes
    libc = ctypes.CDLL(None, use_errno=True)
    mib = (ctypes.c_int * 4)(1, 14, 2, pgid)  # CTL_KERN, KERN_PROC, KERN_PROC_PGRP
    for _ in range(4):
        size = ctypes.c_size_t(0)
        if libc.sysctl(mib, 4, None, ctypes.byref(size), None, ctypes.c_size_t(0)):
            return []
        size.value += 32 * _KINFO_SIZE
        buffer = ctypes.create_string_buffer(size.value)
        if libc.sysctl(mib, 4, buffer, ctypes.byref(size), None, ctypes.c_size_t(0)):
            if ctypes.get_errno() == 12:  # ENOMEM: the group grew
                continue
            return []
        raw = buffer.raw[:size.value]
        return [int.from_bytes(raw[offset + _PID:offset + _PID + 4], "little", signed=True)
                for offset in range(0, len(raw) - _KINFO_SIZE + 1, _KINFO_SIZE)
                if raw[offset + _STAT] != _ZOMBIE]
    return []


def process_live(pid):
    """Whether a process exists and is not a zombie."""
    import ctypes
    if not pid or pid <= 1:
        return False
    libc = ctypes.CDLL(None, use_errno=True)
    mib = (ctypes.c_int * 4)(1, 14, 1, pid)  # CTL_KERN, KERN_PROC, KERN_PROC_PID
    buffer = ctypes.create_string_buffer(_KINFO_SIZE)
    size = ctypes.c_size_t(_KINFO_SIZE)
    if libc.sysctl(mib, 4, buffer, ctypes.byref(size), None, ctypes.c_size_t(0)) or size.value != _KINFO_SIZE:
        return False
    return buffer.raw[_STAT] != _ZOMBIE


class Client:
    def __init__(self, conn):
        self.conn = conn
        self.buffer = b""
        self.hello = None
        self.area = None
        self.released = False

    def send(self, row):
        try:
            self.conn.sendall((json.dumps(row) + "\n").encode())
            return True
        except OSError:
            return False


class Stopping:
    """An area that is freed only once its run's processes are gone."""

    def __init__(self, area, pgid, keep, helper):
        self.area, self.pgid, self.keep, self.helper = area, pgid, keep, helper
        self.started = time.monotonic()

    def live(self):
        return [pid for pid in group_members(self.pgid) if pid != self.keep]

    def step(self):
        live = self.live()
        if not live:
            # The lease's helper drains the run and then exits; the area is free once it has.
            return not process_live(self.helper)
        hard = time.monotonic() - self.started >= STOP_TERM
        for pid in live:
            try:
                os.kill(pid, signal.SIGKILL if hard else signal.SIGTERM)
            except OSError:
                pass
        return False


class Host:
    def __init__(self, state, binary, checkout, commit=""):
        self.state, self.binary, self.checkout, self.commit = state, binary, checkout, commit
        self.selector = selectors.DefaultSelector()
        self.clients = {}
        self.areas = [None] * len(AREAS)
        self.stopping = {}
        self.waiting = []
        self.display = None
        self.ready = None
        self.failure = None
        self.stop_requested = False
        self.queries = []
        self.boot = None

    # The display ---------------------------------------------------------------------------
    def query(self):
        seconds, screens = query_displays(self.binary)
        self.queries.append(round(seconds, 3))
        log(self.state, event="display_query", seconds=round(seconds, 3), answered=screens is not None)
        if screens is None:
            raise Refused({"result": "deferred", "operation": "display-list query",
                           "reason": "display services are not answering", "seconds": round(seconds, 3),
                           "macOS": platform.mac_ver()[0], "remedy": REMEDY_UNHEALTHY})
        return screens

    def admit_creation(self):
        """The budget and the load gate, then the creation counted. Every creation passes here first:
        the record is read and the reading taken before anything is created, and the creation is
        written to the record, flushed to disk, before the display child starts."""
        self.boot = boot_id()
        record = read_record(self.state, self.boot)
        count = len(record["creations"])
        held = record.get("held_refusal")
        if isinstance(held, dict):
            raise Refused({**held, "result": "deferred", "held": True, "creations": count,
                           "held_since": held.get("time"), "held_by_host": held.get("host_pid")})
        gate = gate_in_force(record, self.checkout)
        budget, threshold = gate["budget"], gate["threshold"]
        if count >= budget:
            raise Refused({"result": "deferred", "operation": "create the shared display",
                           "reason": "display creation budget spent", "budget": budget,
                           "budget_from": gate["budget_from"],
                           "creations": count, "boot": self.boot, "file": str(paths(self.state)["record"]),
                           "remedy": REMEDY_RESTART})
        try:
            reading = colorsync_reading()
        except ReadingUnavailable as unavailable:
            record["last_reading"] = {"value": None, "unit": READING_UNIT, "time": round(time.time(), 3),
                                      "unavailable": str(unavailable)}
            _write_json(paths(self.state)["record"], record)
            raise Refused({"result": "deferred", "operation": "read the ColorSync load",
                           "reason": "ColorSync reading unavailable", "why": str(unavailable),
                           "threshold": threshold, "unit": READING_UNIT,
                           "remedy": ("The host creates nothing when it cannot tell how busy the ColorSync "
                                      "daemons are. Check that `log show` works for this user; if the Mac is "
                                      "slow to answer, " + REMEDY_RESTART)}) from None
        record["last_reading"] = {**reading, "threshold": threshold}
        log(self.state, event="reading", **record["last_reading"])
        if reading["value"] >= threshold:
            _write_json(paths(self.state)["record"], record)
            raise Refused({"result": "deferred", "operation": "create the shared display",
                           "reason": "ColorSync daemons overloaded", "reading": reading["value"],
                           "threshold": threshold, "threshold_from": gate["threshold_from"], "unit": READING_UNIT,
                           "creations": count, "budget": budget, "remedy": REMEDY_RESTART})
        self.query()
        record["creations"].append({"time": round(time.time(), 3), "host_pid": os.getpid(),
                                    "checkout": self.checkout, "commit": self.commit,
                                    "reading": reading["value"]})
        _write_json(paths(self.state)["record"], record)
        log(self.state, event="creation_counted", creations=len(record["creations"]), budget=budget,
            threshold=threshold)

    def start_display(self, lock_fd):
        if display_command is _REAL_DISPLAY_COMMAND and self.state != state_directory():
            # Only the per-user host creates a real display; another state directory is for tests.
            raise Refused({"result": "deferred", "operation": "create the shared display",
                           "reason": "not the per-user display host", "remedy": "Lease through the per-user host."})
        self.admit_creation()
        self.display, ready = create_display(self.binary, lock_fd, self.state)
        log(self.state, event="display_created", **ready)
        record = paths(self.state)["uuid"]
        known = record.read_text().strip() if record.exists() else ""
        if known and ready.get("uuid") != known:
            remove_display(self.display)
            self.display = None
            raise Refused({"result": "deferred", "operation": "check the shared display's UUID",
                           "reason": "unexpected display UUID", "recorded": known, "reported": ready.get("uuid"),
                           "macOS": platform.mac_ver()[0], "remedy": REMEDY_UUID, "held": True})
        if not known:
            partial = record.with_suffix(".partial")
            partial.write_text(ready["uuid"] + "\n")
            partial.replace(record)
        # A fresh AppKit client, like the next game, must see the display by ID and name.
        end = time.monotonic() + VISIBLE_WAIT
        while True:
            screens = self.query()
            if any(row.get("id") == ready["display_id"] and row.get("name") == ready["name"] for row in screens):
                break
            if time.monotonic() >= end:
                remove_display(self.display)
                self.display = None
                raise Refused({"result": "deferred", "operation": "wait for NSScreen ID and localized name",
                               "reason": "the display did not appear in time",
                               "display_id": ready["display_id"], "macOS": platform.mac_ver()[0],
                               "remedy": "Rerun on a macOS build supporting CGVirtualDisplay or update "
                                         "the repository helper."})
            time.sleep(.1)
        self.ready = ready
        self.selector.register(self.display.stdout, selectors.EVENT_READ, "display")

    # Clients -------------------------------------------------------------------------------
    def accept(self, listener):
        try:
            conn, _ = listener.accept()
        except OSError:
            return
        conn.setblocking(False)
        client = Client(conn)
        self.clients[conn.fileno()] = client
        self.selector.register(conn, selectors.EVENT_READ, "client")

    def drop(self, client, clean=False):
        try:
            self.selector.unregister(client.conn)
        except (KeyError, ValueError):
            pass
        self.clients.pop(client.conn.fileno(), None)
        if client in self.waiting:
            self.waiting.remove(client)
        if client.area is not None and self.areas[client.area] is client:
            pgid = client.hello["pgid"]
            if client.released:
                # An orderly release: the launcher is still reporting, so only its run's other processes stop.
                keep = pgid
            else:
                # The connection closed without a release: stop the whole run, launcher included.
                keep = None
                log(self.state, event="hold_lost", area=client.area + 1, pgid=pgid)
            self.stopping[client.area] = Stopping(client.area, pgid, keep=keep, helper=client.hello.get("helper"))
            self.areas[client.area] = "stopping"
        try:
            client.conn.close()
        except OSError:
            pass

    def read(self, client):
        try:
            data = client.conn.recv(65536)
        except BlockingIOError:
            return
        except OSError:
            data = b""
        if not data:
            self.drop(client)
            return
        client.buffer += data
        while b"\n" in client.buffer:
            line, client.buffer = client.buffer.split(b"\n", 1)
            try:
                message = json.loads(line)
            except ValueError:
                continue
            self.handle(client, message)

    def handle(self, client, message):
        op = message.get("op")
        if op == "status":
            client.send(self.status())
            return
        if op == "stop":
            held = [index + 1 for index, holder in enumerate(self.areas) if holder is not None]
            if held or self.waiting:
                client.send({"result": "refused", "operation": "stop the display host",
                             "reason": "a lease is held", "held_areas": held, "waiting": len(self.waiting),
                             "remedy": "Stop the host only when no lease is held or waiting."})
                return
            report = record_status(self.state, self.boot, self.checkout)
            count, budget = report.get("creations"), report.get("budget")
            client.send({"result": "stopping", "host_pid": os.getpid(), "display_id": (self.ready or {}).get("display_id"),
                         "creations": count, "budget": budget,
                         "note": (f"The display is removed. The next lease starts a new host, which spends one "
                                  f"creation of this boot's budget ({count} of {budget} spent).")})
            log(self.state, event="stop_requested")
            self.stop_requested = True
            return
        if op == "hello":
            if message.get("version") != PROTOCOL:
                client.send({"result": "deferred", "operation": "protocol version",
                             "reason": "protocol mismatch", "host_version": PROTOCOL,
                             "lease_version": message.get("version"), "host_checkout": self.checkout,
                             "host_commit": self.commit, "lease_checkout": message.get("checkout"),
                             "stop_command": STOP_COMMAND,
                             "remedy": (f"The running display host ({self.checkout} at {self.commit or 'unknown'}) "
                                        f"speaks protocol {PROTOCOL}; this lease ({message.get('checkout')}) speaks "
                                        f"{message.get('version')}. Bring the older checkout up to main. Nothing "
                                        "replaces a running host automatically: to replace it, run "
                                        f"`{STOP_COMMAND}` from the newer checkout when no lease is held; the next "
                                        "lease then spends one creation of the boot's budget.")})
                self.drop(client)
                return
            if self.failure is not None:
                client.send(self.failure)
                self.drop(client)
                return
            try:
                self.tighten(message)
            except Refused as refused:
                row = {**refused.row, "host_log": str(paths(self.state)["log"]), "host_pid": os.getpid()}
                log(self.state, event="tighten_failed", **row)
                client.send(row)
                self.drop(client)
                return
            client.hello = message
            self.waiting.append(client)
            self.grant()
            if client in self.waiting:
                client.send({"result": "queued", "position": self.waiting.index(client) + 1,
                             "areas": len(AREAS)})
            return
        if op == "release" and client.area is not None:
            client.released = True
            log(self.state, event="release", area=client.area + 1, pgid=client.hello["pgid"],
                drained=message.get("drained"))

    def tighten(self, message):
        """Save the stricter limits before granting, so a successor uses them for the rest of the boot."""
        stated = {key: _gate_number(message.get(key), key == "budget") for key in gate_values()}
        if all(value is None for value in stated.values()):
            return
        path = paths(self.state)["record"]
        try:
            record = read_record(self.state, self.boot or boot_id())
            held = recorded_gate(record)
            updates = {}
            for key, own in gate_values().items():
                value = stated[key]
                if value is None:
                    continue
                saved = recorded_limit(held, key)
                limit = min(value, own)
                if saved is not None and saved <= limit:
                    continue
                source = ({"source": "a lease", "checkout": message.get("checkout"), "pgid": message.get("pgid")}
                          if value <= own else {"source": "the host's code", "checkout": self.checkout})
                updates[key] = {"value": limit, **source, "time": round(time.time(), 3)}
            if not updates:
                return
            record["gate"] = {**held, **updates}
            _write_json(path, record)
        except OSError as failure:
            raise Refused({"result": "deferred", "operation": "save the display creation gate",
                           "reason": "creation gate could not be saved", "file": str(path),
                           "error": str(failure),
                           "remedy": "Report the failed creation record write with the host log."}) from failure
        log(self.state, event="gate_saved", gate=updates)

    def grant(self):
        for index, holder in enumerate(self.areas):
            if holder is not None or not self.waiting:
                continue
            client = self.waiting.pop(0)
            self.areas[index] = client
            client.area = index
            row = {"result": "granted", "area": index + 1, "area_rect": list(AREAS[index]),
                   "areas": len(AREAS), "display_id": self.ready["display_id"], "uuid": self.ready["uuid"],
                   "name": self.ready["name"], "display_points": list(DISPLAY_POINTS), "host_pid": os.getpid(),
                   "host_checkout": self.checkout, "host_commit": self.commit,
                   **{key: value for key, value in record_status(self.state, self.boot, self.checkout).items()
                      if key in ("boot", "creations", "budget", "threshold", "last_reading")}}
            log(self.state, event="granted", area=index + 1, pgid=client.hello["pgid"])
            if not client.send(row):
                self.drop(client)

    def advance(self):
        for area, stop in list(self.stopping.items()):
            if stop.step():
                del self.stopping[area]
                self.areas[area] = None
                log(self.state, event="freed", area=area + 1, pgid=stop.pgid)
        self.grant()

    def status(self):
        return {"result": "status", "host_pid": os.getpid(), "protocol": PROTOCOL, "checkout": self.checkout,
                "commit": self.commit, "display_id": (self.ready or {}).get("display_id"),
                "uuid": (self.ready or {}).get("uuid"),
                "areas": [{"area": index + 1, "rect": list(AREAS[index]),
                           "state": ("free" if holder is None else "stopping" if holder == "stopping" else "held"),
                           "pgid": holder.hello["pgid"] if isinstance(holder, Client) else
                           (self.stopping[index].pgid if index in self.stopping else None)}
                          for index, holder in enumerate(self.areas)],
                "waiting": len(self.waiting), "queries": self.queries,
                **{key: value for key, value in record_status(self.state, self.boot, self.checkout).items()}}

    # The loop ------------------------------------------------------------------------------
    def serve(self, listener):
        """Serve leases until the display goes or the stop command is accepted. With no lease held
        the host keeps the display and blocks: no idle exit, no periodic work."""
        self.selector.register(listener, selectors.EVENT_READ, "listener")
        while not self.stop_requested:
            for key, _ in self.selector.select(0.05 if self.stopping else None):
                if key.data == "listener":
                    self.accept(listener)
                elif key.data == "display":
                    if not self.display.stdout.readline():
                        log(self.state, event="display_gone")
                        return "display_gone"
                else:
                    client = self.clients.get(key.fileobj.fileno())
                    if client is not None:
                        self.read(client)
            self.advance()
        return "stopped"

    def refuse_all(self, listener, row, linger=1.0):
        """Answer every lease that asks within a short linger, then let the host exit."""
        self.failure = row
        self.selector.register(listener, selectors.EVENT_READ, "listener")
        end = time.monotonic() + linger
        while time.monotonic() < end or self.clients:
            if time.monotonic() > end + 5:
                break
            for key, _ in self.selector.select(0.05):
                if key.data == "listener":
                    self.accept(listener)
                else:
                    client = self.clients.get(key.fileobj.fileno())
                    if client is not None:
                        self.read(client)


RETIRED_TEXT = ("This display host protocol is retired. The Thrum checkout that tried to use it predates the kept "
                "shared display (PLATFORM-RUNTIME-MAC WP11) and must be brought up to main before it opens a "
                "window. Run `python3 scripts/display_host.py audit` from a current checkout.\n")


def retire_legacy(state):
    """Leave the per-user state in a form a WP10 host cannot start from and a WP10 lease cannot use.

    Returns None, or a refusal row when a WP10 host is running now (it holds ``host.lock``)."""
    where = paths(state)
    lock = where["legacy_lock"]
    if lock.is_symlink():
        lock.unlink()
    elif lock.exists() and not lock.is_dir():
        fd = os.open(lock, os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0))
        try:
            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                return {"result": "deferred", "operation": "start the display host",
                        "reason": "an older display host is running",
                        "remedy": ("A display host from a checkout before WP11 holds the shared display and removes "
                                   "it a minute after its last lease. Bring every checkout up to main (see "
                                   f"`{AUDIT_COMMAND}`) and lease again once that host has exited.")}
            lock.unlink()
        finally:
            os.close(fd)
    try:
        lock.mkdir(mode=0o700)
    except FileExistsError:
        if not lock.is_dir() or lock.is_symlink():
            return {"result": "deferred", "operation": "start the display host",
                    "reason": "an older display host is starting", "remedy": f"Run `{AUDIT_COMMAND}`."}
    return None


def point_legacy_socket(state, live):
    """``host.sock`` points at this host's socket while it runs, and is a plain file otherwise."""
    where = paths(state)
    partial = where["legacy_socket"].with_name("host.sock.partial")
    try:
        partial.unlink()
    except FileNotFoundError:
        pass
    if live:
        partial.symlink_to(where["socket"].name)
    else:
        partial.write_text(RETIRED_TEXT)
    partial.replace(where["legacy_socket"])


def _commit_of(checkout):
    try:
        return subprocess.run(["git", "-C", checkout, "rev-parse", "HEAD"], capture_output=True, text=True,
                              timeout=10, stdin=subprocess.DEVNULL).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return ""


class _LogStream:
    """The host's error output, as rows of its log: it has no terminal, and a line here is all a lease
    or a person can read after it has gone."""

    def __init__(self, state):
        self.state, self.pending = state, ""

    def write(self, text):
        self.pending += text
        while "\n" in self.pending:
            line, self.pending = self.pending.split("\n", 1)
            log(self.state, event="stderr", source="host", text=line)
        return len(text)

    def flush(self):
        if self.pending:
            log(self.state, event="stderr", source="host", text=self.pending)
            self.pending = ""


def failed_row(failure, state):
    """A refusal for a failure the host did not foresee, with its traceback in the host's log."""
    import traceback
    trace = "".join(traceback.format_exception(type(failure), failure, failure.__traceback__))
    sys.stderr.write(trace)
    sys.stderr.flush()
    errors = child_errors(state)
    return {"result": "deferred", "operation": "run the display host",
            "reason": f"the display host failed: {type(failure).__name__}: {failure}"[:500],
            "macOS": platform.mac_ver()[0], **({"stderr": errors} if errors else {}),
            "remedy": ("The display host failed; its log holds the error. Do not retry in a loop; report the "
                       "failure with the log.")}


def log_refusal(state, row):
    """Log the refusal and return the row a lease can report."""
    row = {**row, "result": "deferred", "host_log": str(paths(state)["log"]), "host_pid": os.getpid()}
    if row.get("held") is True and REMEDY_HELD not in row.get("remedy", ""):
        row["remedy"] = f"{row.get('remedy', '')} {REMEDY_HELD}".strip()
    if row.get("stderr"):
        log(state, event="stderr", source=row.get("operation"), text=row["stderr"])
    log(state, event="refused", **row)
    return row


def record_failure(state, row, boot=None):
    """Also save the refusal in the boot's record, holding it for the boot when it will recur."""
    row = log_refusal(state, row)
    try:
        boot = boot or boot_id()
        record = read_record(state, boot)
        stamped = {**row, "time": round(time.time(), 3)}
        record["last_refusal"] = stamped
        if row.get("held") is True and not isinstance(record.get("held_refusal"), dict):
            record["held_refusal"] = stamped
            log(state, event="refusal_held", reason=row.get("reason"), operation=row.get("operation"))
        _write_json(paths(state)["record"], record)
    except (Refused, OSError):
        pass
    return row


def logged_refusal(state, waited, asked):
    """Recover a refusal written by a host this lease waited on when its boot record could not be saved."""
    if waited:
        path = paths(state)["log"]
        for log_path in (path, path.with_suffix(".log.1")):
            try:
                lines = log_path.read_text(errors="replace").splitlines()
            except OSError:
                continue
            for line in reversed(lines):
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                if (isinstance(row, dict) and row.get("event") == "refused" and row.get("host_pid") in waited
                        and row.get("time", 0) >= asked - .001):
                    return {key: value for key, value in row.items() if key != "event"}
    return None


def lock_owner(state):
    """Report whether the lock is held and, if its host is live, the PID the host published."""
    try:
        with paths(state)["lock"].open("rb") as stream:
            try:
                fcntl.flock(stream.fileno(), fcntl.LOCK_SH | fcntl.LOCK_NB)
            except BlockingIOError:
                text = stream.read(32).strip()
                pid = int(text) if text.isdigit() and len(text) <= 10 else 0
                return True, pid if process_live(pid) else None
    except OSError:
        pass
    return False, None


def serve_host(args):
    state = args.state or state_directory()
    sys.stderr = _LogStream(state)
    where = paths(state)
    lock_fd = None
    try:
        try:
            state.mkdir(parents=True, exist_ok=True, mode=0o700)
            lock_fd = os.open(where["lock"], os.O_CREAT | os.O_RDWR | getattr(os, "O_NOFOLLOW", 0), 0o600)
            fcntl.flock(lock_fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            # Another host holds the lock, or the last one's display is still being removed.
            return LOST_RACE_EXIT
        except OSError as failure:
            # Without the lock we can report the failure but must leave the boot record alone.
            log_refusal(state, failed_row(failure, state))
            return 0
        return serve_locked(args, state, where, lock_fd)
    finally:
        if lock_fd is not None:
            os.close(lock_fd)


def serve_locked(args, state, where, lock_fd):
    private = state / f"bin-{os.getpid()}"
    listener = host = None
    bound = legacy_retired = serving = False
    outcome = "failed"
    try:
        os.ftruncate(lock_fd, 0)
        os.pwrite(lock_fd, f"{os.getpid()}\n".encode(), 0)
        os.set_inheritable(lock_fd, False)
        signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
        signal.signal(signal.SIGHUP, signal.SIG_IGN)
        commit = args.commit if args.commit is not None else (_commit_of(args.checkout) if args.checkout else "")
        log(state, event="started", checkout=args.checkout, commit=commit, protocol=PROTOCOL)
        legacy = retire_legacy(state)
        legacy_retired = legacy is None
        # Run from a private copy, so the checkout that started this host may go.
        private.mkdir(exist_ok=True)
        binary = private / "virtual-display"
        shutil.copy2(args.binary, binary)
        for stale in state.glob("bin-*"):
            if stale != private:
                shutil.rmtree(stale, ignore_errors=True)
        # A socket file left by a host that died is not a host; only the held lock is.
        where["socket"].unlink(missing_ok=True)
        listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        listener.bind(str(where["socket"]))
        bound = True
        os.chmod(where["socket"], 0o600)
        listener.listen(64)
        listener.setblocking(False)
        if legacy_retired:
            point_legacy_socket(state, live=True)
        host = Host(state, binary, args.checkout, commit)
        if legacy is not None:
            raise Refused(legacy)
        host.start_display(lock_fd)
        serving = True
        outcome = host.serve(listener)
        if outcome == "display_gone":
            errors = child_errors(state)
            if errors:
                log(state, event="stderr", source="display child", text=errors)
    except Exception as failure:
        row = failure.row if isinstance(failure, Refused) else failed_row(failure, state)
        row = record_failure(state, row, host.boot if host is not None else None)
        if not serving:
            outcome = "refused"
            if host is not None:
                host.refuse_all(listener, row)
    finally:
        # Close the door before removing the display. The lock is held through cleanup.
        if host is not None:
            host.selector.close()
        if listener is not None:
            listener.close()
        if bound:
            where["socket"].unlink(missing_ok=True)
        if legacy_retired:
            try:
                point_legacy_socket(state, live=False)
            except OSError:
                pass
        if host is not None:
            for client in list(host.clients.values()):
                client.conn.close()
            remove_display(host.display)
        log(state, event="exit", outcome=outcome)
        shutil.rmtree(private, ignore_errors=True)
    return 0

def _ask(state, op, timeout=10):
    """One request to the running host: its answer, or None when no host is running."""
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as conn:
            conn.settimeout(timeout)
            conn.connect(str(paths(state)["socket"]))
            conn.sendall((json.dumps({"op": op}) + "\n").encode())
            data = b""
            while not data.endswith(b"\n"):
                chunk = conn.recv(65536)
                if not chunk:
                    return None
                data += chunk
            return json.loads(data)
    except (FileNotFoundError, ConnectionRefusedError, ConnectionResetError, socket.timeout):
        return None


def status_command(state):
    """The running host's report, or the boot's record when no host is running, with the pointer guard's."""
    report = _ask(state, "status")
    if report is None:
        report = {"result": "status", "host_pid": None, **record_status(state)}
    report["pointer_guard"] = _pointer_guard(state)
    report["display_sleeper"] = _display_sleeper(state)
    print(json.dumps(report, indent=1))
    return 0


def _pointer_guard(state):
    """Start the pointer guard (scripts/pointer_guard.py) if the display is online and none runs, and report it.
    The guard is a process of its own; the host never starts, reaches or waits on it."""
    import importlib.util
    try:
        spec = importlib.util.spec_from_file_location("pointer_guard", Path(__file__).with_name("pointer_guard.py"))
        guard = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(guard)
        where = state / "pointer-guard"
        return guard.report(where, started=guard.ensure(where))
    except Exception as failure:  # noqa: BLE001 - the guard never fails the status command
        return {"running": None, "error": f"{type(failure).__name__}: {failure}"}


def _display_sleeper(state):
    """Start the display sleeper (scripts/display_sleeper.py) if none runs, and report it: whether it runs, the sleep
    margin and owner-away time in force, and its last sleep or refusal. The host never starts, reaches or waits on it."""
    import importlib.util
    try:
        spec = importlib.util.spec_from_file_location("display_sleeper",
                                                      Path(__file__).with_name("display_sleeper.py"))
        sleeper = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(sleeper)
        where = state / "display-sleeper"
        return sleeper.report(where, started=sleeper.ensure(where))
    except Exception as failure:  # noqa: BLE001 - the sleeper never fails the status command
        return {"running": None, "error": f"{type(failure).__name__}: {failure}"}


def stop_command(state):
    """End the running host on request. Refused while a lease is held."""
    answer = _ask(state, "stop")
    if answer is None:
        print(json.dumps({"result": "no host", "note": "No display host is running; nothing was stopped."}))
        return 0
    print(json.dumps(answer, indent=1))
    return 0 if answer.get("result") == "stopping" else 1


def main(argv=None):
    argv = sys.argv[1:] if argv is None else list(argv)
    if argv[:1] == ["audit"]:
        import importlib.util
        spec = importlib.util.spec_from_file_location("display_audit", Path(__file__).with_name("display_audit.py"))
        audit = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(audit)
        return audit.main(argv[1:])
    if argv[:1] in (["status"], ["stop"]):
        parser = argparse.ArgumentParser(prog=f"display_host.py {argv[0]}")
        parser.add_argument("--state", type=Path, default=None, help=argparse.SUPPRESS)
        args = parser.parse_args(argv[1:])
        state = args.state or state_directory()
        return status_command(state) if argv[0] == "status" else stop_command(state)
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--binary", type=Path, required=True, help="the compiled scripts/virtual_display.m")
    parser.add_argument("--checkout", default="", help="the checkout that started this host, for reports")
    parser.add_argument("--commit", default=None, help="the commit that checkout was at, for reports")
    parser.add_argument("--state", type=Path, default=None, help=argparse.SUPPRESS)
    return serve_host(parser.parse_args(argv))


if __name__ == "__main__":
    sys.exit(main())
