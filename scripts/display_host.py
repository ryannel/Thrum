"""The display host: the one process per user that owns the shared virtual display.

A lease (``scripts/background_launch.py``) starts a host when it finds none, then asks it for a
run area over a per-user local connection. The open connection is the hold, so the kernel ends
it when its holder dies. The host is held by a kernel lock for its life, so of several started
together one runs and the others exit. It creates the display through its own ``virtual-display
display`` child, which inherits that lock, so no second display can be created until the first
is gone. When no connection has existed for the idle minute it removes the display and exits.

The host belongs to no run. It needs nothing from the checkout that started it once running:
this module imports only the standard library, and it runs from a private copy of the helper.
Nothing here needs root, holds a sleep assertion, or deletes or edits macOS's display records.
"""

import argparse
import fcntl
import json
import os
from pathlib import Path
import platform
import selectors
import shutil
import signal
import socket
import subprocess
import sys
import time

PROTOCOL = 1
# The shared display's one mode is 3456x2234 points: a two-by-two grid of run areas of
# 1728x1117 points, the size a lease's own display had. Rectangles are x, y, width and height
# in points from the display's top-left corner.
DISPLAY_POINTS = (3456, 2234)
AREA_POINTS = (1728, 1117)
GRID = (2, 2)
AREAS = [(column * AREA_POINTS[0], row * AREA_POINTS[1], *AREA_POINTS)
         for row in range(GRID[1]) for column in range(GRID[0])]
SHARED_NAME = "Thrum Shared Display"
IDLE = 60.0
QUERY_TIMEOUT = 10.0
DISPLAY_READY_TIMEOUT = 30.0
VISIBLE_WAIT = 8.0
STOP_TERM = 0.5
REMEDY_UUID = ("macOS gave the shared display a different UUID than the one recorded for it. Update "
               "scripts/virtual_display.m for this macOS so the one identity keeps its UUID; the record "
               "is left unchanged and no new display identity is allowed.")
REMEDY_UNHEALTHY = ("Display services are not answering. The host created nothing. Do not retry in a loop; "
                    "report the Mac as unhealthy.")


def state_directory():
    """Per user and outside any checkout, so every checkout shares one host and one record."""
    return Path.home() / "Library/Application Support/Thrum/virtual-display"


def paths(state):
    return {"lock": state / "host.lock", "socket": state / "host.sock", "uuid": state / "display-uuid",
            "log": state / "host.log"}


def log(state, **row):
    path = paths(state)["log"]
    try:
        if path.exists() and path.stat().st_size > 1 << 20:
            path.replace(path.with_suffix(".log.1"))
        with path.open("a") as stream:
            stream.write(json.dumps({"time": round(time.time(), 3), "host_pid": os.getpid(), **row}) + "\n")
    except OSError:
        pass


def screens_command(binary):
    return [str(binary), "screens"]


def display_command(binary, lock_fd):
    return [str(binary), "display", str(lock_fd)]


def query_displays(binary, timeout=None):
    """One timed display-list query: (seconds, screens), or (seconds, None) with no answer in time."""
    timeout = QUERY_TIMEOUT if timeout is None else timeout
    started = time.monotonic()
    try:
        output = subprocess.run(screens_command(binary), capture_output=True, text=True, timeout=timeout,
                                stdin=subprocess.DEVNULL, check=True).stdout
    except subprocess.TimeoutExpired:
        return time.monotonic() - started, None
    return time.monotonic() - started, json.loads(output).get("screens", [])


def _readline(stream, seconds):
    end = time.monotonic() + seconds
    with selectors.DefaultSelector() as selector:
        selector.register(stream, selectors.EVENT_READ)
        while time.monotonic() < end:
            if selector.select(max(0, end - time.monotonic())):
                return stream.readline()
    return None


def create_display(binary, lock_fd, state):
    """Start the display child. Returns (child, ready row) or raises Refused."""
    child = subprocess.Popen(display_command(binary, lock_fd), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                             stderr=subprocess.DEVNULL, text=True, pass_fds=(lock_fd,), start_new_session=True)
    line = _readline(child.stdout, DISPLAY_READY_TIMEOUT)
    row = json.loads(line) if line else {"result": "deferred", "operation": "wait for the display to start",
                                         "macOS": platform.mac_ver()[0]}
    if row.get("result") != "ready":
        remove_display(child)
        raise Refused({**row, "result": "deferred", "remedy": row.get("remedy") or
                       "Rerun on a macOS build supporting CGVirtualDisplay or update the repository helper."})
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
    def __init__(self, state, binary, checkout):
        self.state, self.binary, self.checkout = state, binary, checkout
        self.selector = selectors.DefaultSelector()
        self.clients = {}
        self.areas = [None] * len(AREAS)
        self.stopping = {}
        self.waiting = []
        self.display = None
        self.ready = None
        self.failure = None
        self.idle_since = time.monotonic()
        self.queries = []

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

    def start_display(self, lock_fd):
        if display_command is _REAL_DISPLAY_COMMAND and self.state != state_directory():
            # Only the per-user host creates a real display; another state directory is for tests.
            raise Refused({"result": "deferred", "operation": "create the shared display",
                           "reason": "not the per-user display host", "remedy": "Lease through the per-user host."})
        self.query()
        self.display, ready = create_display(self.binary, lock_fd, self.state)
        log(self.state, event="display_created", **ready)
        record = paths(self.state)["uuid"]
        known = record.read_text().strip() if record.exists() else ""
        if known and ready.get("uuid") != known:
            remove_display(self.display)
            self.display = None
            raise Refused({"result": "deferred", "operation": "check the shared display's UUID",
                           "reason": "unexpected display UUID", "recorded": known, "reported": ready.get("uuid"),
                           "macOS": platform.mac_ver()[0], "remedy": REMEDY_UUID})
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
        if op == "hello":
            if message.get("version") != PROTOCOL:
                client.send({"result": "deferred", "operation": "protocol version",
                             "reason": "protocol mismatch", "host_version": PROTOCOL,
                             "lease_version": message.get("version"), "host_checkout": self.checkout,
                             "lease_checkout": message.get("checkout"),
                             "remedy": (f"Update the older of {self.checkout} and {message.get('checkout')} to "
                                        "the current main. A running host exits a minute after its last lease.")})
                self.drop(client)
                return
            if self.failure is not None:
                client.send(self.failure)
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

    def grant(self):
        for index, holder in enumerate(self.areas):
            if holder is not None or not self.waiting:
                continue
            client = self.waiting.pop(0)
            self.areas[index] = client
            client.area = index
            row = {"result": "granted", "area": index + 1, "area_rect": list(AREAS[index]),
                   "areas": len(AREAS), "display_id": self.ready["display_id"], "uuid": self.ready["uuid"],
                   "name": self.ready["name"], "display_points": list(DISPLAY_POINTS), "host_pid": os.getpid()}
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
                "display_id": (self.ready or {}).get("display_id"), "uuid": (self.ready or {}).get("uuid"),
                "areas": [{"area": index + 1, "rect": list(AREAS[index]),
                           "state": ("free" if holder is None else "stopping" if holder == "stopping" else "held"),
                           "pgid": holder.hello["pgid"] if isinstance(holder, Client) else
                           (self.stopping[index].pgid if index in self.stopping else None)}
                          for index, holder in enumerate(self.areas)],
                "waiting": len(self.waiting), "queries": self.queries}

    # The loop ------------------------------------------------------------------------------
    def serve(self, listener):
        self.selector.register(listener, selectors.EVENT_READ, "listener")
        while True:
            busy = self.clients or self.stopping
            if busy:
                self.idle_since = time.monotonic()
            elif time.monotonic() - self.idle_since >= IDLE:
                log(self.state, event="idle_exit")
                return "idle"
            timeout = 0.05 if self.stopping else max(0.05, IDLE - (time.monotonic() - self.idle_since))
            for key, _ in self.selector.select(min(timeout, 1.0)):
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

    def refuse_all(self, listener, row, linger=1.0):
        """Answer every lease that asks within a short linger, then let the host exit."""
        self.failure = row
        log(self.state, event="refused", **row)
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


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--binary", type=Path, required=True, help="the compiled scripts/virtual_display.m")
    parser.add_argument("--checkout", default="", help="the checkout that started this host, for reports")
    parser.add_argument("--state", type=Path, default=None, help=argparse.SUPPRESS)
    args = parser.parse_args(argv)
    state = args.state or state_directory()
    state.mkdir(parents=True, exist_ok=True, mode=0o700)
    where = paths(state)
    lock_fd = os.open(where["lock"], os.O_CREAT | os.O_RDWR | getattr(os, "O_NOFOLLOW", 0), 0o600)
    try:
        fcntl.flock(lock_fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        # Another host holds the lock, or the last one's display is still being removed.
        os.close(lock_fd)
        return 0
    os.set_inheritable(lock_fd, False)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    signal.signal(signal.SIGHUP, signal.SIG_IGN)
    # Run from a private copy, so the checkout that started this host may go.
    private = state / f"bin-{os.getpid()}"
    private.mkdir(exist_ok=True)
    binary = private / "virtual-display"
    shutil.copy2(args.binary, binary)
    for stale in state.glob("bin-*"):
        if stale != private:
            shutil.rmtree(stale, ignore_errors=True)
    # A socket file left by a host that died is not a host; only the held lock is.
    try:
        where["socket"].unlink()
    except FileNotFoundError:
        pass
    listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    listener.bind(str(where["socket"]))
    os.chmod(where["socket"], 0o600)
    listener.listen(64)
    listener.setblocking(False)
    log(state, event="started", checkout=args.checkout, protocol=PROTOCOL)
    host = Host(state, binary, args.checkout)
    outcome = "failed"
    try:
        try:
            host.start_display(lock_fd)
        except Refused as refused:
            host.refuse_all(listener, refused.row)
            return 0
        outcome = host.serve(listener)
    finally:
        # Close the door first: a lease that arrives now starts a new host, which can take the lock
        # only once this host and its display are gone.
        try:
            host.selector.close()
        except Exception:
            pass
        listener.close()
        try:
            where["socket"].unlink()
        except FileNotFoundError:
            pass
        for client in list(host.clients.values()):
            client.conn.close()
        remove_display(host.display)
        log(state, event="exit", outcome=outcome)
        shutil.rmtree(private, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
