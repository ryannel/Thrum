"""Per-child unattended defaults. Interactive commands never call these helpers."""

import argparse
import ctypes
from contextlib import contextmanager
import json
import os
from pathlib import Path
import select
import signal
import socket
import subprocess
import sys
import threading
import time
import tempfile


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
        name, area = parse_selector(child["THRUM_DISPLAY"])
        return {"display_id": int(child[VIRTUAL_ID]), "display_name": name,
                **({"run_area": area["area"], "area_rect": area["rect"]} if area else {}),
                "refresh_timing": "simulated"}
    return {}


DEADLINE = "THRUM_LEASE_DEADLINE"
DEFAULT_LIMIT = 30 * 60
# A lease may name up to two hours only while the helper holds no display-sleep
# assertion, because with the assertion every lease is a display hold. The
# measurement in tests/fixtures/platform-runtime-mac/lease-sleep-measurement.json
# keeps the assertion: a leased window presents nothing once the panel sleeps.
SLEEP_ASSERTION = True
MAX_LIMIT = DEFAULT_LIMIT if SLEEP_ASSERTION else 2 * 60 * 60
FORCED_ENDS = ("limit", "run_gone", "display_gone")
LEASE_ENDED_EXIT = 124


class LeaseEnded(BaseException):
    """The lease ended before its command did: limit, run gone, helper gone or a signal.

    A BaseException, so a caller's broad ``except Exception`` cannot keep a run going
    after its display has been taken away.
    """

    def __init__(self, reason):
        super().__init__(reason)
        self.reason = reason


def lease_limit(limit=None):
    """Seconds a new lease may last. Refuse an unbounded or over-long request."""
    if limit is None:
        return DEFAULT_LIMIT
    if isinstance(limit, bool) or not isinstance(limit, (int, float)) or not limit > 0 or limit > MAX_LIMIT:
        raise ValueError(f"A virtual-display lease limit must be more than 0 and at most {MAX_LIMIT} "
                         f"seconds; got {limit!r}")
    return limit


# struct kinfo_proc from <sys/sysctl.h>: a stable public ABI that, unlike proc_pidinfo,
# also describes other users' processes such as a Terminal's root-owned login.
_KINFO_SIZE, _START, _STAT, _PPID = 648, 0, 36, 560
_ZOMBIE = 5


def _process_info(pid):
    """(parent ID, start seconds, start microseconds) of a live process, or None."""
    libc = ctypes.CDLL(None, use_errno=True)
    mib = (ctypes.c_int * 4)(1, 14, 1, pid)  # CTL_KERN, KERN_PROC, KERN_PROC_PID
    buffer = ctypes.create_string_buffer(_KINFO_SIZE)
    size = ctypes.c_size_t(_KINFO_SIZE)
    if libc.sysctl(mib, 4, buffer, ctypes.byref(size), None, ctypes.c_size_t(0)) or size.value != _KINFO_SIZE:
        return None
    raw = buffer.raw
    sec, usec = int.from_bytes(raw[_START:_START + 8], "little"), int.from_bytes(raw[_START + 8:_START + 12], "little")
    if raw[_STAT] == _ZOMBIE:
        return None
    return int.from_bytes(raw[_PPID:_PPID + 4], "little", signed=True), sec, usec


def launch_ancestors(pid=None):
    """The launching run: each ancestor up to, not including, launchd, with its start time."""
    chain = []
    pid = os.getppid() if pid is None else pid
    while pid > 1:
        info = _process_info(pid)
        if info is None:
            break
        parent, sec, usec = info
        chain.append((pid, sec, usec))
        pid = parent
    return chain


class _HelperWatch:
    """Read the helper's receipts after ready; notice an end the helper chose or its death."""

    def __init__(self, helper, signal_owner):
        self.helper = helper
        self.rows = []
        self.ending = None
        self.helper_gone = False
        self.closing = False
        self._signal_owner = signal_owner
        self._thread = threading.Thread(target=self._read, name="virtual-display-watch", daemon=True)
        self._thread.start()

    def _read(self):
        for line in iter(self.helper.stdout.readline, ""):
            if not line.strip():
                continue
            try:
                row = json.loads(line)
            except ValueError:
                continue
            self.rows.append(row)
            if row.get("result") == "ending":
                self.ending = row.get("reason")
                self._interrupt()
        if not self.closing:
            self.helper_gone = True
            self._interrupt()

    def _interrupt(self):
        if self._signal_owner:
            os.kill(os.getpid(), signal.SIGTERM)

    def join(self, timeout):
        self._thread.join(timeout)


@contextmanager
def _ending_on_signal(enabled):
    """SIGTERM ends the lease once: stop the command, report, then exit nonzero."""
    if not enabled:
        yield
        return
    fired = []

    def handler(signum, _frame):
        if not fired:
            fired.append(signum)
            raise LeaseEnded("signal")

    previous = signal.signal(signal.SIGTERM, handler)
    try:
        yield
    finally:
        signal.signal(signal.SIGTERM, previous)


SCREEN_SHARING_DISPLAY_NAME = "Screen Sharing Virtual Display"
HOST_SCRIPT = Path(__file__).with_name("display_host.py")
CHECKOUT = Path(__file__).resolve().parent.parent
# A lease waits this long for a run area, or for a host to answer, before it is deferred.
AREA_WAIT = 5 * 60
HELPER_WAIT = 20
LOST_RACE_PAUSE = 0.5


def _host_module():
    """The display host's constants, loaded from this checkout whatever ``sys.path`` holds."""
    import importlib.util
    module = sys.modules.get("display_host")
    if module is not None and Path(getattr(module, "__file__", "")).resolve() == HOST_SCRIPT.resolve():
        return module
    spec = importlib.util.spec_from_file_location("display_host", HOST_SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def state_directory():
    return _host_module().state_directory()


GUARD_SCRIPT = Path(__file__).with_name("pointer_guard.py")


def _guard_module():
    """The pointer guard, loaded from this checkout whatever ``sys.path`` holds."""
    import importlib.util
    spec = importlib.util.spec_from_file_location("pointer_guard", GUARD_SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def guard_state():
    """The pointer guard's folder: inside the display host's state folder, sharing no file or lock with it."""
    return state_directory() / "pointer-guard"


def start_pointer_guard():
    """Start the pointer guard when none runs. A lease never waits on it or fails because of it: a guard that
    cannot start is reported on stderr and the lease goes on."""
    try:
        row = _guard_module().ensure(guard_state())
    except Exception as failure:  # noqa: BLE001 - nothing about the guard may end a lease
        row = {"pointer_guard": "failed", "reason": f"{type(failure).__name__}: {failure}"}
    if row.get("pointer_guard") == "failed":
        print(json.dumps({"result": "pointer_guard_failed", **row,
                          "note": "The lease goes on without a pointer guard."}), file=sys.stderr, flush=True)
    return row


SLEEPER_SCRIPT = Path(__file__).with_name("display_sleeper.py")


def _sleeper_module():
    """The display sleeper, loaded from this checkout whatever ``sys.path`` holds."""
    import importlib.util
    spec = importlib.util.spec_from_file_location("display_sleeper", SLEEPER_SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def sleeper_state():
    """The display sleeper's folder, holding the wake gate: inside the display host's state folder, sharing no
    file or lock with the host."""
    return state_directory() / "display-sleeper"


def start_display_sleeper():
    """Start the display sleeper when none runs. A lease never waits on it or fails because of it: a sleeper that
    cannot start is reported on stderr and the lease goes on."""
    try:
        row = _sleeper_module().ensure(sleeper_state())
    except Exception as failure:  # noqa: BLE001 - nothing about the sleeper may end a lease
        row = {"display_sleeper": "failed", "reason": f"{type(failure).__name__}: {failure}"}
    if row.get("display_sleeper") == "failed":
        print(json.dumps({"result": "display_sleeper_failed", **row,
                          "note": "The lease goes on without a display sleeper; macOS's own timer sleeps the display."}),
              file=sys.stderr, flush=True)
    return row


# The lease's clock for gathering: wall time, so leases in different processes agree on when a gather ends.
_gather_now = time.time
_gather_sleep = time.sleep


def _run_alive(chain):
    """Whether every process of the launching run is the same live process it was when the lease began."""
    # Ask once for each: a process can end between two questions.
    infos = ((_process_info(pid), sec, usec) for pid, sec, usec in chain)
    return all(info is not None and info[1:] == (sec, usec) for info, sec, usec in infos)


WAKE_NAME = "Thrum lease wake"


class LiveWake:
    """The lease's own wake of the real built-in panel: the sleeper's readings, and a user-activity declaration under
    Thrum's name, as ``caffeinate -u`` makes under its own, which the lease releases once its helper's assertion is
    active. The cycle is docs/CAPTURE.md's: ``pmset displaysleepnow``, then a pause and a second wake."""

    def __init__(self, live):
        self.live = live
        iokit, self.cf = live.iokit, live.cf
        self.declare = iokit.IOPMAssertionDeclareUserActivity
        self.declare.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.POINTER(ctypes.c_uint32)]
        self.declare.restype = ctypes.c_int32
        self.unhold = iokit.IOPMAssertionRelease
        self.unhold.argtypes = [ctypes.c_uint32]
        self.unhold.restype = ctypes.c_int32

    def panel(self):
        return self.live.panel()

    def screen_sharing(self):
        return self.live.screen_sharing()

    def wake(self):
        name = self.cf.CFStringCreateWithCString(None, WAKE_NAME.encode(), 0x08000100)
        assertion = ctypes.c_uint32()
        try:
            error = self.declare(name, 0, ctypes.byref(assertion))  # kIOPMUserActiveLocal
        finally:
            self.cf.CFRelease(name)
        if error:
            raise RuntimeError(f"IOPMAssertionDeclareUserActivity returned {error}")
        return assertion.value

    def release(self, assertion):
        self.unhold(assertion)

    def cycle(self):
        return self.live.sleep()


def panel_for_start(chain):
    """Inside the wake gate, before the lease asks for its area: wake a sleeping built-in panel, gathering with the
    other leases that find it asleep. Returns (row for the ready receipt, the wake's assertion to release, the system
    that made it). A state folder with neither the real panel nor a faked one, or a sleeper that cannot be loaded,
    wakes nothing and waits for nothing, as before WP21."""
    try:
        sleeper = _sleeper_module()
        state = sleeper_state()
        system = sleeper.system_for(state)
        if isinstance(system, sleeper.Live):
            system = LiveWake(system)
    except Exception as failure:  # noqa: BLE001 - nothing about the sleeper's module may end a lease
        return {"panel": "unreadable", "error": f"{type(failure).__name__}: {failure}"}, None, None
    if system is None:
        return {"panel": "not read", "reason": "a private state folder with no faked panel"}, None, None
    try:
        row, assertion = sleeper.await_panel(state, system, areas=len(_host_module().AREAS), now=_gather_now,
                                             sleep=_gather_sleep, alive=lambda: _run_alive(chain))
    except sleeper.PanelDark as dark:
        raise _deferred(dark.row) from None
    except sleeper.LeftGather as left:
        raise LeaseEnded(left.reason) from None
    return row, assertion, system


@contextmanager
def wake_gate():
    """Hold the wake gate, shared with other leases, so the display sleeper makes no sleep call until this lease's
    helper holds its assertion. A gate that cannot be taken never stops the lease: it goes on and says so."""
    try:
        gate = _sleeper_module().wake_gate(sleeper_state())
        held = gate.__enter__()
    except Exception as failure:  # noqa: BLE001 - nothing about the gate may end a lease
        gate, held = None, False
        reason = f"{type(failure).__name__}: {failure}"
    else:
        reason = "the gate stayed held by the display sleeper"
    if not held:
        print(json.dumps({"result": "wake_gate_not_held", "reason": reason,
                          "note": "The lease goes on without the wake gate."}), file=sys.stderr, flush=True)
    try:
        yield held
    finally:
        if gate is not None:
            gate.__exit__(None, None, None)


AREA_MARK = "#area="


def selector(name, area, rect):
    """The ``THRUM_DISPLAY`` value for a run area: the display's name, the area's number and its
    rectangle in points from the display's top-left corner. Every script that passes
    ``THRUM_DISPLAY`` on passes the area with it."""
    return f"{name}{AREA_MARK}{area}:{','.join(str(int(value)) for value in rect)}"


def parse_selector(value):
    """(display name, {"area": n, "rect": [x, y, w, h]} or None) from a ``THRUM_DISPLAY`` value."""
    if value is None or AREA_MARK not in value:
        return value, None
    name, _, area = value.rpartition(AREA_MARK)
    number, _, rect = area.partition(":")
    return name, {"area": int(number), "rect": [int(part) for part in rect.split(",")]}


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


def _compile_helper(directory):
    source = Path(__file__).with_name("virtual_display.m")
    binary = Path(directory) / "virtual-display"
    subprocess.run(["/usr/bin/clang", "-fobjc-arc", "-O2", "-Wall", "-Wextra", "-Werror",
                    "-framework", "AppKit", "-framework", "CoreGraphics", "-framework", "IOKit",
                    "-framework", "ColorSync", source, "-o", binary], check=True)
    return binary


def _query_screens(binary, timeout=20):
    output = subprocess.check_output([binary, "screens"], text=True, timeout=timeout)
    return json.loads(output).get("screens", [])


def _host_command(binary):
    return [sys.executable, "-I", str(HOST_SCRIPT), "--binary", str(binary), "--checkout", str(CHECKOUT)]


def _start_host(binary):
    """Start a display host in its own session, tied to no run and no caller's output."""
    return subprocess.Popen(_host_command(binary), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                            stderr=subprocess.DEVNULL, start_new_session=True, close_fds=True)


def _socket_path():
    host = _host_module()
    return host.paths(state_directory())["socket"]


def host_status(timeout=5):
    """The running host's report of its display and areas, or None when no host is running."""
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as conn:
            conn.settimeout(timeout)
            conn.connect(str(_socket_path()))
            conn.sendall(b'{"op": "status"}\n')
            data = b""
            while not data.endswith(b"\n"):
                chunk = conn.recv(65536)
                if not chunk:
                    return None
                data += chunk
            return json.loads(data)
    except (FileNotFoundError, ConnectionRefusedError, ConnectionResetError, socket.timeout):
        return None


def _freed(area, owner, timeout=10):
    """Whether the host reports this lease's area no longer held by its run."""
    end = time.monotonic() + timeout
    while True:
        status = host_status()
        if status is None:
            return True  # No host holds anything.
        row = status["areas"][area - 1]
        if row["state"] == "free" or row["pgid"] != owner:
            return True
        if time.monotonic() >= end:
            return False
        time.sleep(.025)


def _deferred(row):
    text = json.dumps(row)
    print(text, file=sys.stderr, flush=True)
    return DisplayDeferred(text)


def _counted_since(record, asked, waited):
    """Creations counted by a host this lease waited on, or since it began to ask."""
    return [row for row in record.get("creations", []) if isinstance(row, dict) and
            (row.get("host_pid") in waited or row.get("time", 0) >= asked)]


def _acquire(binary, owner, helper):
    """Ask the display host for a run area, starting a host when none answers.

    Returns (grant, connection). The connection is the hold. Raises DisplayDeferred when the
    host refuses or fails, when a host this lease waited on ended after counting a creation, or
    when no area is granted within the wait. A lease never starts a second host after a counted
    creation: a later lease does, and that creation is counted and gated like any other.
    """
    host = _host_module()
    state = state_directory()
    where = host.paths(state)
    path = where["socket"]
    started = time.monotonic()
    asked = time.time()
    deadline = started + AREA_WAIT
    spawned = None
    observed_host = False
    waited = set()
    queued = None
    hello = {"op": "hello", "version": host.PROTOCOL, "pgid": owner, "helper": helper.pid,
             "checkout": str(CHECKOUT), **host.gate_values()}

    def ended(row):
        return {**row, "host_log": str(where["log"]), "waited_on": sorted(waited)}

    while True:
        if time.monotonic() >= deadline:
            raise _deferred(ended({"result": "deferred", "operation": "wait for a run area",
                                   "reason": "display_full" if queued else "display host did not answer",
                                   "display": host.SHARED_NAME, "areas": len(host.AREAS),
                                   "waited_s": round(time.monotonic() - started, 1),
                                   "remedy": ("Every run area of the shared display stayed held. Retry once a run "
                                              "ends." if queued else "Run `python3 scripts/display_host.py status` "
                                              "and read the host log.")}))
        if helper.poll() is not None:
            raise RuntimeError(f"Virtual display helper exited while waiting for an area ({helper.returncode})")
        locked, holder = host.lock_owner(state)
        if holder:
            waited.add(holder)
            observed_host = True
        conn = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        try:
            conn.connect(str(path))
        except (FileNotFoundError, ConnectionRefusedError):
            conn.close()
            if locked or (spawned is not None and spawned.poll() is None):
                # A host is starting, or its display is being removed: wait for it, start nothing.
                time.sleep(.1)
                continue
            status = host.record_status(state)
            refusal = status.get("last_refusal")
            if not (isinstance(refusal, dict) and (refusal.get("time", 0) >= asked or
                                                   refusal.get("host_pid") in waited)):
                refusal = host.logged_refusal(state, waited, asked)
            if refusal is not None:
                # The boot record or log can hold a refusal even if the host could not open its socket.
                raise _deferred({key: value for key, value in refusal.items() if key != "time"})
            if status.get("creations") is None:
                raise _deferred(ended(status["record_error"]))
            try:
                counted = _counted_since(host.read_record(state, status["boot"]), asked, waited)
            except host.Refused as unreadable:
                raise _deferred(unreadable.row) from None
            if counted:
                raise _deferred(ended({
                    "result": "deferred", "operation": "wait for the display host",
                    "reason": "the display host ended after counting a creation and recorded no reason",
                    "creations": status["creations"], "budget": status["budget"],
                    "counted_by": [row.get("host_pid") for row in counted],
                    "remedy": ("The host was killed or crashed after it counted a creation. This lease starts no "
                               "further host, so it spends nothing more; read the host log. A later lease starts a "
                               "new host, which spends one more creation of the boot's budget.")}))
            if observed_host or (spawned is not None and spawned.returncode != host.LOST_RACE_EXIT):
                raise _deferred(ended({"result": "deferred", "operation": "wait for the display host",
                                       "reason": "the display host ended without answering",
                                       "host_exit": spawned.returncode if spawned is not None else None,
                                       "remedy": "Read the host log and report the failure."}))
            if spawned is not None:
                # A contender lost the lock race and no host it waited on failed or counted a creation.
                spawned = None
                time.sleep(LOST_RACE_PAUSE)
                continue
            try:
                spawned = _start_host(binary)
            except OSError as failure:
                raise _deferred(ended({"result": "deferred", "operation": "start the display host",
                                       "reason": f"could not start the display host: {failure}",
                                       "remedy": "Report the failure with the host log."})) from failure
            waited.add(spawned.pid)
            time.sleep(.1)
            continue
        try:
            conn.sendall((json.dumps(hello) + "\n").encode())
            buffer = b""
            while time.monotonic() < deadline:
                if helper.poll() is not None:
                    raise RuntimeError(f"Virtual display helper exited while waiting ({helper.returncode})")
                if not select.select([conn], [], [], 1)[0]:
                    _, holder = host.lock_owner(state)
                    if holder:
                        waited.add(holder)
                        observed_host = True
                    continue
                chunk = conn.recv(65536)
                if not chunk:
                    break  # The host closed before a grant, as when it is exiting or was killed. Look again.
                buffer += chunk
                while b"\n" in buffer:
                    line, buffer = buffer.split(b"\n", 1)
                    row = json.loads(line)
                    if row.get("result") == "granted":
                        result, conn = (row, conn), None
                        return result
                    if row.get("result") == "queued":
                        if queued is None:
                            print(json.dumps({**row, "result": "waiting"}), file=sys.stderr, flush=True)
                        queued = row
                    elif row.get("result") == "deferred":
                        raise _deferred(row)
        except (ConnectionResetError, BrokenPipeError):
            pass
        finally:
            if conn is not None:
                conn.close()
        time.sleep(.1)


def _transfer_grant(ours, grant, conn, helper):
    # Keep a live reference until the helper acknowledges receipt. Closing the
    # only local descriptor while it is still in flight can lose the host
    # connection on macOS, especially when several leases transfer at once.
    try:
        socket.send_fds(ours, [json.dumps(grant).encode()], [conn.fileno()])
        if not select.select([helper.stdout], [], [], HELPER_WAIT)[0]:
            raise RuntimeError("Timed out waiting for the virtual display helper's ready")
        line = helper.stdout.readline()
        if not line or json.loads(line).get("result") != "ready":
            raise RuntimeError(f"Virtual display helper failed after the grant: {line!r}")
    finally:
        conn.close()
    return json.loads(line)


@contextmanager
def virtual_display(base=None, *, existing=False, limit=None):
    """Hold one run area of the shared display until this outermost native command ends.

    Only the launcher holds the helper's socket. Its private process group gives the helper
    authority to reap inherited native children on launcher death. The helper, not the
    launcher, holds the connection to the display host, so a killed launcher's area stays held
    until its run is drained. The helper also ends the lease when ``limit`` seconds pass
    (30 minutes by default), when a process of the launching run exits, or when the display
    goes. A nested call reuses its outer lease, its area and its deadline.
    """
    limit = lease_limit(limit)
    child = environment(base)
    if sys.platform != "darwin" or not requested(child) or existing or display_metadata(child):
        yield child, display_metadata(child)
        return
    owner = os.getpid()
    if os.getpgrp() != owner:
        os.setpgid(0, 0)
    scratch = CHECKOUT / "tmp" / "virtual-display"
    scratch.mkdir(parents=True, exist_ok=True)
    directory = tempfile.TemporaryDirectory(dir=scratch)
    helper = None
    ours = None
    watch = None
    ready = {}
    main_thread = threading.current_thread() is threading.main_thread()
    signals = _ending_on_signal(main_thread)
    signals.__enter__()
    try:
        binary = _compile_helper(directory.name)
        ours, theirs = socket.socketpair()
        chain = launch_ancestors()
        ancestors = ",".join(f"{pid}:{sec}:{usec}" for pid, sec, usec in chain)
        try:
            helper = subprocess.Popen([binary, "lease", str(owner), child.get("THRUM_VIRTUAL_DISPLAY_FAULT", ""),
                                       f"{limit:g}", ancestors], stdin=theirs, stdout=subprocess.PIPE, text=True,
                                      start_new_session=True)
        finally:
            theirs.close()
        if not select.select([helper.stdout], [], [], HELPER_WAIT)[0]:
            raise RuntimeError("Timed out waiting for the virtual display helper")
        line = helper.stdout.readline()
        if not line:
            raise RuntimeError(f"Virtual display helper exited before its lease ({helper.wait(timeout=2)})")
        first = json.loads(line)
        if first["result"] != "waiting":
            # A simulated fault is answered by the helper before the host is asked.
            print(line.rstrip(), file=sys.stderr, flush=True)
            raise DisplayDeferred(line.rstrip())
        # The wake gate is held from before the lease reads the panel's state until the helper's assertion is
        # active. A lease that finds the panel asleep wakes it, after gathering, before it asks for its area, so its
        # limit counts from its start.
        woken = None
        with wake_gate():
            try:
                panel, assertion, woken = panel_for_start(chain)
                grant, conn = _acquire(binary, owner, helper)
                receipt = _transfer_grant(ours, grant, conn, helper)
            finally:
                if woken is not None and assertion is not None:
                    woken.release(assertion)
        lease_deadline = time.time() + limit
        ready = {**{key: value for key, value in grant.items() if key != "result"}, **receipt,
                 "lease_deadline": round(lease_deadline, 3), "waited_s": panel.get("waited_s", 0.0), "panel": panel}
        ready["selector"] = selector(grant["name"], grant["area"], grant["area_rect"])
        child.update(THRUM_DISPLAY=ready["selector"], THRUM_BACKGROUND="1",
                     **{VIRTUAL_ID: str(ready["display_id"]), DEADLINE: f"{lease_deadline:.3f}"})
        print(json.dumps(ready), file=sys.stderr, flush=True)
        start_pointer_guard()
        start_display_sleeper()
        if hasattr(helper.stdout, "fileno"):
            watch = _HelperWatch(helper, main_thread)
        yield child, ready
    finally:
        try:
            if ours is not None:
                if watch is not None:
                    watch.closing = True
                ours.close()
            if helper is not None:
                try:
                    # A forced end drains for up to 8 s, waits up to 15 s for the host and 10 s for this socket.
                    rc = helper.wait(timeout=40)
                    if watch is not None:
                        watch.join(5)
                        rows = [row for row in watch.rows if row.get("result") != "ending"]
                        result = json.dumps(rows[-1]) if rows else ""
                    else:
                        result = helper.stdout.read().strip().splitlines()
                        result = result[-1] if result else ""
                finally:
                    helper.stdout.close()
                if watch is not None and watch.helper_gone:
                    print(json.dumps({"result": "helper_gone", "display_id": ready.get("display_id"),
                                      "area": ready.get("area"), "helper_exit": rc, "reason": "helper_gone"}),
                          file=sys.stderr, flush=True)
                    raise LeaseEnded("helper_gone")
                if ready:
                    record = json.loads(result) if result else {}
                    release = {**record, "result": "released", "display_id": ready["display_id"],
                               "uuid": ready.get("uuid"), "area": ready["area"],
                               "freed": record.get("reason") != "display_gone" and _freed(ready["area"], owner)}
                    print(json.dumps(release), file=sys.stderr, flush=True)
                    if rc != 0 or record.get("drained") is not True:
                        raise RuntimeError(f"Virtual display helper failed to drain its run (exit {rc}, {record})")
                    if record.get("reason") in FORCED_ENDS:
                        raise LeaseEnded(record["reason"])
                    if release["freed"] is not True:
                        raise RuntimeError(f"The display host did not report area {ready['area']} free: {release}")
                elif rc not in (0, 75):
                    raise RuntimeError(f"Virtual display helper failed (exit {rc})")
        finally:
            directory.cleanup()
            signals.__exit__(None, None, None)


class DisplayDeferred(Exception):
    """The check cannot open native windows on this version of macOS."""


LEASE_KEYS = ("THRUM_BACKGROUND", "THRUM_DISPLAY", VIRTUAL_ID, DEADLINE)


def with_lease(env):
    """An environment prepared before ``native_entry``, with the current lease's display keys."""
    return {**env, **{key: os.environ[key] for key in LEASE_KEYS if key in os.environ}}


@contextmanager
def native_entry(*, existing=False, force_background=False, limit=None):
    """Scope an outer CLI; imported tooling can instead pass the child environment."""
    base = environment()
    if force_background:
        base["THRUM_BACKGROUND"] = "1"
    if not requested(base) or sys.platform != "darwin" or existing:
        yield
        return
    try:
        with virtual_display(base, limit=limit) as (child, _):
            keys = LEASE_KEYS
            previous = {key: os.environ.get(key) for key in keys}
            os.environ.update({key: child[key] for key in keys if key in child})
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
    except LeaseEnded as ended:
        print(f"virtual-display lease ended: {ended.reason}", file=sys.stderr, flush=True)
        raise SystemExit(LEASE_ENDED_EXIT) from ended


def main():
    parser = argparse.ArgumentParser(description="Run an unattended native window command in a run area of the shared virtual display.")
    parser.add_argument("--existing", action="store_true", help="use THRUM_DISPLAY or the primary screen without allocating")
    parser.add_argument("--record", type=Path, help="write the allocated display receipt here")
    parser.add_argument("--limit", type=float, metavar="SECONDS",
                        help=f"end the lease after this long (default {DEFAULT_LIMIT}, at most {MAX_LIMIT})")
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command:
        parser.error("supply a command after --")
    try:
        lease_limit(args.limit)
    except ValueError as refused:
        parser.error(str(refused))
    try:
        with virtual_display(existing=args.existing, limit=args.limit) as (child, receipt):
            if args.record:
                partial = args.record.with_suffix(".partial")
                partial.write_text(json.dumps(receipt) + "\n")
                partial.replace(args.record)
            # On LeaseEnded, subprocess.call kills and reaps the command before re-raising.
            rc = subprocess.call(command, env=child)
            return 128 - rc if rc < 0 else rc
    except DisplayDeferred:
        return 75
    except LeaseEnded as ended:
        print(f"virtual-display lease ended: {ended.reason}", file=sys.stderr, flush=True)
        return LEASE_ENDED_EXIT


if __name__ == "__main__":
    sys.exit(main())
