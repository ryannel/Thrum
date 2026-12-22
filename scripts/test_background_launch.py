#!/usr/bin/env python3
"""CPU tests for the shared virtual display: scripts/background_launch.py leases, scripts/display_host.py
and the helper in scripts/virtual_display.m. No test creates a display: the host's display child, its
display-list query, the boot time and the ColorSync reading are replaced by fakes, each test has a state
folder of its own, and the real helper creates none."""

import atexit
from contextlib import ExitStack, redirect_stderr
import datetime
import fcntl
import io
import json
import os
from pathlib import Path
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import background_launch  # noqa: E402
import covered_window  # noqa: E402
import display_host  # noqa: E402
import pointer_guard  # noqa: E402
import display_sleeper  # noqa: E402
import night_report  # noqa: E402

FAKE_ID = 4242
KNOWN_UUID = "C3BD1722-E9CE-4CD4-9ACC-4115902043E2"
# A boot session UUID no Mac has had, so no test counts against the real boot's record.
FAKE_BOOT = "00000000-0000-4000-8000-000000000001"

# The host's display child, faked: it checks it holds the host's lock as the real one does,
# records what it was asked, and holds its "display" until the host closes its input. TEST_DISPLAY_FAIL
# makes it fail as macOS might ("refuse"), or kill the host before it is ready ("kill-host", once).
FAKE_DISPLAY = """
import fcntl, json, os, signal, sys, time
def log(event, **extra):
    with open(os.environ['TEST_EVENTS'], 'a') as f:
        f.write(json.dumps({'event': event, 'pid': os.getpid(), 'ppid': os.getppid(), 't': time.time(), **extra}) + '\\n')
fcntl.flock(int(sys.argv[2]), fcntl.LOCK_EX | fcntl.LOCK_NB)
log('create', argv=sys.argv[1:], display_id=%d)
fail = os.environ.get('TEST_DISPLAY_FAIL', '')
if fail == 'garbage':
    sys.stderr.write('fake display child: something went wrong\\n')
    sys.stderr.flush()
    print('this is not a result', flush=True)
    sys.stdin.read()
    sys.exit(1)
if fail == 'slow':
    sys.stdin.read()
    sys.exit(1)
if fail == 'refuse':
    print(json.dumps({'result': 'deferred', 'operation': 'applySettings', 'macOS': 'faked'}), flush=True)
    sys.exit(75)
marker = os.path.join(os.path.dirname(os.environ['TEST_EVENTS']), 'killed-host')
if fail == 'kill-host' and not os.path.exists(marker):
    open(marker, 'w').close()
    log('kill_host', host=os.getppid())
    os.kill(os.getppid(), signal.SIGKILL)
    sys.exit(1)
print(json.dumps({'result': 'ready', 'display_id': %d, 'uuid': os.environ.get('TEST_UUID', '%s'),
                  'name': 'Thrum Shared Display', 'display_pid': os.getpid()}), flush=True)
sys.stdin.read()
time.sleep(float(os.environ.get('TEST_REMOVE_DELAY', '0')))
log('remove', display_id=%d)
""" % (FAKE_ID, FAKE_ID, KNOWN_UUID, FAKE_ID)

# The host's display-list query, faked: it answers, or hangs like a wedged Mac.
FAKE_SCREENS = """
import json, os, sys, time
with open(os.environ['TEST_EVENTS'], 'a') as f:
    f.write(json.dumps({'event': 'query', 'pid': os.getpid(), 't': time.time()}) + '\\n')
time.sleep(float(os.environ.get('TEST_QUERY_SLEEP', '0')))
# TEST_SCREENS_FAIL fails the helper from its TEST_SCREENS_FAIL_FROM-th call on: 'nonzero' or 'garbage'.
fail = os.environ.get('TEST_SCREENS_FAIL', '')
if fail:
    counter = os.path.join(os.path.dirname(os.environ['TEST_EVENTS']), 'screens-calls')
    with open(counter, 'a') as f:
        f.write('.')
    if os.path.getsize(counter) >= int(os.environ.get('TEST_SCREENS_FAIL_FROM', '1')):
        if fail == 'nonzero':
            sys.stderr.write('fake screens helper: CGGetOnlineDisplayList failed\\n')
            sys.exit(3)
        print('{"screens": [unparseable')
        sys.exit(0)
print(json.dumps({'screens': [{'id': 1, 'name': 'Built-in Retina Display'},
                              {'id': %d, 'name': 'Thrum Shared Display'}]}))
""" % FAKE_ID

# The boot time and the ColorSync reading, faked in every process that reads them. The reading is
# taken from TEST_READING_FILE on each call when set, so a test can change it under a running host.
FAKES = """
import json, os, sys, time
import display_host
def _event(event, **extra):
    with open(os.environ['TEST_EVENTS'], 'a') as f:
        f.write(json.dumps({'event': event, 'pid': os.getpid(), 't': time.time(), **extra}) + '\\n')
display_host.boot_id = lambda: os.environ['TEST_BOOT']
def _reading(window=None):
    path = os.environ.get('TEST_READING_FILE')
    value = open(path).read().strip() if path else os.environ['TEST_READING']
    _event('reading', value=value)
    if value == 'unavailable':
        raise display_host.ReadingUnavailable('log show is not available (faked)')
    return {'value': float(value), 'unit': display_host.READING_UNIT, 'requests': 0, 'window_s': 20.2,
            'time': round(time.time(), 3), 'read_s': 0.0, 'method': 'faked'}
display_host.colorsync_reading = _reading
"""

HOST_DRIVER = """
import os, sys
sys.path.insert(0, %r)
here = os.path.dirname(os.path.abspath(__file__))
exec(open(os.path.join(here, 'fakes.py')).read())
_event('host_process')
if 'TEST_HOST_SETUP_FAIL' in os.environ:
    def fail_setup(*args, **kwargs):
        case = os.environ['TEST_HOST_SETUP_FAIL']
        if case == 'silent':
            os._exit(42)
        raise OSError('injected host setup failure: ' + case)
    if os.environ['TEST_HOST_SETUP_FAIL'] == 'legacy lock':
        display_host.retire_legacy = fail_setup
    else:
        display_host.shutil.copy2 = fail_setup
display_host.display_command = lambda binary, fd: [sys.executable, os.path.join(here, 'fake_display.py'), 'display', str(fd)]
display_host.screens_command = lambda binary: [sys.executable, os.path.join(here, 'fake_screens.py')]
for name in ('QUERY_TIMEOUT', 'PROTOCOL', 'DISPLAY_READY_TIMEOUT', 'CREATION_BUDGET', 'READING_THRESHOLD'):
    if 'TEST_HOST_' + name in os.environ:
        setattr(display_host, name, type(getattr(display_host, name))(float(os.environ['TEST_HOST_' + name])))
if 'TEST_CLOCK_SCALE' in os.environ:
    # Once it serves, the host's clock runs this many times faster than real time.
    import types
    serve, scale = display_host.Host.serve, float(os.environ['TEST_CLOCK_SCALE'])
    def scaled(self, listener):
        real = time.monotonic
        base = real()
        display_host.time = types.SimpleNamespace(**{n: getattr(time, n) for n in dir(time) if not n.startswith('__')})
        display_host.time.monotonic = lambda: base + (real() - base) * scale
        return serve(self, listener)
    display_host.Host.serve = scaled
sys.exit(display_host.main(sys.argv[1:]))
""" % str(SCRIPTS_DIR)

LAUNCHER_DRIVER = """
import os, sys
from pathlib import Path
sys.path.insert(0, %r)
here = os.path.dirname(os.path.abspath(__file__))
exec(open(os.path.join(here, 'fakes.py')).read())
import background_launch
state = Path(os.environ['TEST_STATE'])
background_launch.state_directory = lambda: state
background_launch._compile_helper = lambda directory: Path(os.environ['TEST_HELPER'])
background_launch._host_command = lambda binary: [sys.executable, os.path.join(here, 'host_driver.py'),
    '--binary', str(binary), '--state', str(state), '--checkout', 'test-host-checkout']
if 'TEST_AREA_WAIT' in os.environ:
    background_launch.AREA_WAIT = float(os.environ['TEST_AREA_WAIT'])
if 'TEST_GUARD_FAIL' in os.environ:
    def _no_guard():
        raise OSError('injected pointer guard failure')
    background_launch._guard_module = _no_guard
if 'TEST_SLEEPER_FAIL' in os.environ:
    def _no_sleeper():
        raise OSError('injected display sleeper failure')
    background_launch._sleeper_module = _no_sleeper
if 'TEST_GATE_PAUSE' in os.environ:
    # Pause inside the lease's wake gate: once before it asks for its area, once before the grant reaches the helper.
    import time as _time
    def _pausing(name, call):
        def paused(*args, **kwargs):
            Path(os.environ['TEST_GATE_PAUSE'] + '.' + name).touch()
            _time.sleep(float(os.environ.get('TEST_GATE_PAUSE_S', '1.5')))
            return call(*args, **kwargs)
        return paused
    background_launch._acquire = _pausing('acquire', background_launch._acquire)
    background_launch._transfer_grant = _pausing('transfer', background_launch._transfer_grant)
if 'TEST_GATHER_CLOCK' in os.environ:
    # The lease's gathering clock runs this many times faster than real time, from a base every lease shares.
    import time as _gtime
    _base, _scale = (float(part) for part in os.environ['TEST_GATHER_CLOCK'].split(':'))
    background_launch._gather_now = lambda: _base + (_gtime.time() - _base) * _scale
    background_launch._gather_sleep = lambda seconds: _gtime.sleep(seconds / _scale)
# The budget and threshold this lease's checkout states to the host.
if 'TEST_LEASE_BUDGET' in os.environ:
    display_host.gate_values = lambda: {'budget': int(os.environ['TEST_LEASE_BUDGET']),
                                        'threshold': float(os.environ.get('TEST_LEASE_THRESHOLD', '1.39'))}
elif 'TEST_LEASE_THRESHOLD' in os.environ:
    display_host.gate_values = lambda: {'budget': 5, 'threshold': float(os.environ['TEST_LEASE_THRESHOLD'])}
# A rig's leases belong to the test: their launching run is the chain up to the test process, so an
# exit above it (the shell or tool that started the test) does not end a test's lease as run_gone.
_ancestors = background_launch.launch_ancestors
def _within_test(pid=None):
    chain = _ancestors(pid)
    root = int(os.environ['TEST_ANCESTOR_ROOT'])
    ids = [entry[0] for entry in chain]
    return chain[:ids.index(root) + 1] if root in ids else chain
background_launch.launch_ancestors = _within_test
sys.argv = ['background_launch.py', *sys.argv[1:]]
sys.exit(background_launch.main())
""" % str(SCRIPTS_DIR)

# A leased command: it records its lease variables, then holds until released.
HOLD = """
import json, os, signal, subprocess, sys, time
from pathlib import Path
name, rig, *flags = sys.argv[1:]
rig = Path(rig)
if 'ignore-term' in flags:
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
grandchild = None
if 'grandchild' in flags:
    grandchild = subprocess.Popen([sys.executable, '-c',
        'import signal, time; signal.signal(signal.SIGTERM, signal.SIG_IGN); time.sleep(600)']).pid
keys = ('THRUM_BACKGROUND', 'THRUM_DISPLAY', 'THRUM_VIRTUAL_DISPLAY_ID', 'THRUM_LEASE_DEADLINE')
record = {'pid': os.getpid(), 'pgid': os.getpgrp(), 'grandchild': grandchild, 't': time.time(),
          'env': {key: os.environ.get(key) for key in keys}}
(rig / (name + '.partial')).write_text(json.dumps(record))
(rig / (name + '.partial')).replace(rig / (name + '.json'))
while not (rig / (name + '.release')).exists():
    time.sleep(.02)
sys.exit(int(os.environ.get('TEST_EXIT', '0')))
"""

_HELPER = {}


def helper_binary():
    """The real helper, compiled once. It creates no display."""
    if "binary" not in _HELPER:
        directory = tempfile.mkdtemp(prefix="wp10-helper-")
        atexit.register(shutil.rmtree, directory, True)
        _HELPER["binary"] = background_launch._compile_helper(directory)
    return _HELPER["binary"]


def alive(pid):
    if not pid:
        return False
    state = subprocess.run(["/bin/ps", "-o", "stat=", "-p", str(pid)], capture_output=True, encoding="utf-8",
                           errors="replace").stdout.strip()
    return bool(state) and not state.startswith("Z")


def until(test, label, seconds=20, step=.02):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        result = test()
        if result:
            return result
        time.sleep(step)
    raise AssertionError(f"timed out waiting for {label}")


class Run:
    def __init__(self, rig, name, proc, log):
        self.rig, self.name, self.proc, self.log = rig, name, proc, log

    def rows(self):
        text = self.log.read_text() if self.log.exists() else ""
        return [json.loads(line) for line in text.splitlines() if line.startswith("{")]

    def row(self, result):
        return next((row for row in self.rows() if row.get("result") == result), None)

    def ready(self, seconds=20):
        return until(lambda: self.row("ready") or (self.proc.poll() is not None and self._failed()),
                     f"{self.name} lease ready", seconds)

    def _failed(self):
        raise AssertionError(f"{self.name} exited {self.proc.returncode} before ready: {self.log.read_text()}")

    def held(self, seconds=20):
        return until(lambda: self.rig.record(self.name), f"{self.name} command started", seconds)

    def release(self):
        (self.rig.dir / f"{self.name}.release").touch()

    def wait(self, seconds=30):
        return self.proc.wait(timeout=seconds)

    def text(self):
        return self.log.read_text()


class Rig:
    """A private state directory, a faked display and the real helper, for real processes."""

    def __init__(self, test, **env):
        # A short path: a local socket's path is limited to 104 bytes.
        self.dir = Path(tempfile.mkdtemp(prefix="wp10-", dir="/tmp"))
        self.runs = []
        self.hosts = []
        test.addCleanup(self.close)
        self.state = self.dir / "state"
        self.events_path = self.dir / "events.jsonl"
        for name, text in (("fake_display.py", FAKE_DISPLAY), ("fake_screens.py", FAKE_SCREENS),
                           ("fakes.py", FAKES), ("host_driver.py", HOST_DRIVER),
                           ("launcher_driver.py", LAUNCHER_DRIVER), ("hold.py", HOLD)):
            (self.dir / name).write_text(text)
        self.env = {key: value for key, value in os.environ.items()
                    if not key.startswith(("THRUM_", "TEST_")) and key != "ORCHESTRATE_ROLE"}
        self.env.update(THRUM_BACKGROUND="1", TEST_STATE=str(self.state), TEST_EVENTS=str(self.events_path),
                        TEST_HELPER=str(helper_binary()))
        self.env.update({"TEST_BOOT": FAKE_BOOT, "TEST_READING": "0.4", "TEST_ANCESTOR_ROOT": str(os.getpid()),
                         **env})

    def launch(self, name, *command, env=None, args=(), hold_flags=()):
        command = command or (sys.executable, str(self.dir / "hold.py"), name, str(self.dir), *hold_flags)
        log = self.dir / f"{name}.log"
        with log.open("w") as stream:
            proc = subprocess.Popen([sys.executable, str(self.dir / "launcher_driver.py"), *args, "--", *command],
                                    env={**self.env, **(env or {})}, stdout=subprocess.DEVNULL,
                                    stderr=stream, start_new_session=True)
        run = Run(self, name, proc, log)
        self.runs.append(run)
        return run

    def host(self, *args, env=None):
        proc = subprocess.Popen([sys.executable, str(self.dir / "host_driver.py"), "--binary", str(helper_binary()),
                                 "--state", str(self.state), "--checkout", "test-host-checkout", *args],
                                env={**self.env, **(env or {})}, stdin=subprocess.DEVNULL,
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        self.hosts.append(proc)
        return proc

    def record(self, name):
        path = self.dir / f"{name}.json"
        return json.loads(path.read_text()) if path.exists() else None

    def events(self, kind=None):
        if not self.events_path.exists():
            return []
        rows = [json.loads(line) for line in self.events_path.read_text().splitlines() if line.strip()]
        return [row for row in rows if kind is None or row["event"] == kind]

    def host_log(self, event=None):
        path = display_host.paths(self.state)["log"]
        if not path.exists():
            return []
        rows = [json.loads(line) for line in path.read_text().splitlines() if line.strip()]
        return [row for row in rows if event is None or row["event"] == event]

    def status(self):
        with mock.patch.object(background_launch, "state_directory", return_value=self.state):
            return background_launch.host_status()

    def command(self, *args, env=None):
        """``display_host.py status|stop`` against this rig's state, as a person would run it."""
        return subprocess.run([sys.executable, str(SCRIPTS_DIR / "display_host.py"), *args, "--state", str(self.state)],
                              env={**self.env, **(env or {})}, capture_output=True, text=True, timeout=30)

    def stop(self):
        return self.command("stop")

    def report(self):
        return json.loads(self.command("status").stdout)

    def creations(self):
        path = display_host.paths(self.state)["record"]
        return json.loads(path.read_text()) if path.exists() else None

    def write_creations(self, count, boot=FAKE_BOOT, **extra):
        self.state.mkdir(parents=True, exist_ok=True)
        rows = [{"time": 1.0 + index, "host_pid": 1, "checkout": "earlier", "commit": ""} for index in range(count)]
        display_host.paths(self.state)["record"].write_text(json.dumps({"boot": boot, "creations": rows, **extra}))

    def host_pids(self):
        return {row["host_pid"] for row in self.host_log("started")}

    def close(self):
        for run in self.runs:
            if run.proc.stdout is not None:
                run.proc.stdout.close()
            if run.proc.poll() is None:
                try:
                    os.killpg(run.proc.pid, signal.SIGKILL)
                except OSError:
                    pass
                run.proc.wait(timeout=5)
        pids = self.host_pids() | {row["pid"] for row in self.events("create")}
        for name in self.dir.glob("*.json"):
            try:
                record = json.loads(name.read_text())
                pids |= {record.get("pid"), record.get("grandchild")}
            except (ValueError, AttributeError):
                pass
        _, guard = pointer_guard.lock_owner(self.state / "pointer-guard")
        pids.add(guard)
        _, sleeper = display_sleeper.lock_owner(self.state / "display-sleeper")
        pids.add(sleeper)
        for pid in filter(None, pids):
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
        for proc in self.hosts:
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                pass
        shutil.rmtree(self.dir, ignore_errors=True)


class SharedDisplayTests(unittest.TestCase):
    """WP10.1: one shared display, created only by the display host, with run areas and kernel-held holds."""

    def test_01_the_display_has_one_constant_identity_that_no_input_reaches(self):
        binary = helper_binary()
        expected = {"name": "Thrum Shared Display", "vendor": 505, "product": 1, "serial": 0x54480001,
                    "max_pixels": [6912, 4468], "mode": [3456, 2234, 60], "hidpi": 1}
        clean = {key: value for key, value in os.environ.items() if not key.startswith("THRUM_")}
        for label, extra in (("clean", {}), ("api fault", {"THRUM_VIRTUAL_DISPLAY_FAULT": "api"}),
                             ("mode fault", {"THRUM_VIRTUAL_DISPLAY_FAULT": "mode"}),
                             ("selector", {"THRUM_DISPLAY": "T-0123456789", "THRUM_VIRTUAL_DISPLAY_ID": "9"})):
            with self.subTest(env=label):
                described = json.loads(subprocess.check_output([binary, "describe"], env={**clean, **extra},
                                                               text=True))
                self.assertEqual(described, expected)
        # The describe mode takes no argument, and the display mode none but the host's lock.
        self.assertNotEqual(subprocess.run([binary, "describe", "2"], capture_output=True).returncode, 0)
        self.assertEqual(display_host.display_command(binary, 7), [str(binary), "display", "7"])
        # In the source, the descriptor and the mode are set from constants alone.
        source = (SCRIPTS_DIR / "virtual_display.m").read_text()
        self.assertIn("static const unsigned int kVendor = 505, kProduct = 1, kSerial = 0x54480001;", source)
        self.assertIn('static NSString *const kName = @"Thrum Shared Display";', source)
        body = source[source.index("static void configure_descriptor"):source.index("static NSArray<NSNumber *> *members")]
        for line in re.findall(r"descriptor\.\w+ = ([^;]+);", body):
            self.assertRegex(line, r"^(k\w+( \* 2)?|CGSizeMake\([\d., ]+\)|CGPointMake\([\d., ]+\))$")
        for forbidden in ("getpid", "argv", "getenv", "random", "time("):
            self.assertNotIn(forbidden, body)
        # The display mode refuses anyone who does not hold the host's lock.
        with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
            lock = Path(tmp) / "host.lock"
            held = os.open(lock, os.O_CREAT | os.O_RDWR, 0o600)
            fcntl.flock(held, fcntl.LOCK_EX)
            other = os.open(lock, os.O_RDWR)
            try:
                result = subprocess.run([binary, "display", str(other)], capture_output=True, text=True,
                                        stdin=subprocess.DEVNULL, pass_fds=(other,), timeout=10)
            finally:
                os.close(other)
                os.close(held)
            self.assertEqual(result.returncode, 64, result)
            self.assertIn("only the display host", result.stderr)
            self.assertEqual(result.stdout, "")
        # A real display is created only by the host using the per-user state directory.
        with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
            host = display_host.Host(Path(tmp), binary, "test")
            with self.assertRaises(display_host.Refused) as refused:
                host.start_display(3)
            self.assertEqual(refused.exception.row["reason"], "not the per-user display host")

    def test_02_of_two_hosts_started_together_one_creates_the_display(self):
        rig = Rig(self)
        hosts = [rig.host(), rig.host()]
        until(lambda: any(proc.poll() is not None for proc in hosts), "one host to give way")
        lost = next(proc for proc in hosts if proc.poll() is not None)
        kept = next(proc for proc in hosts if proc is not lost)
        self.assertEqual(lost.returncode, display_host.LOST_RACE_EXIT)
        until(lambda: rig.events("create"), "the display")
        time.sleep(.3)
        self.assertIsNone(kept.poll())
        self.assertEqual(len(rig.events("create")), 1)
        self.assertEqual(rig.host_pids(), {kept.pid})
        kept.terminate()
        self.assertEqual(kept.wait(timeout=10), 0)
        self.assertEqual(len(rig.events("remove")), 1)

    def test_03_leases_started_together_start_one_host_and_hold_different_areas(self):
        rig = Rig(self)
        runs = [rig.launch(f"lease{index}") for index in range(4)]
        records = [run.held() for run in runs]
        ready = [run.ready() for run in runs]
        self.assertEqual(len(rig.events("create")), 1)
        self.assertEqual(len(rig.host_pids()), 1)
        self.assertEqual(sorted(row["area"] for row in ready), [1, 2, 3, 4])
        self.assertEqual({row["display_id"] for row in ready}, {FAKE_ID})
        self.assertEqual(len({record["env"]["THRUM_DISPLAY"] for record in records}), 4)
        for run in runs:
            run.release()
        for run in runs:
            self.assertEqual(run.wait(), 0, run.text())
            self.assertTrue(run.row("released")["freed"], run.text())

    def test_04_a_lease_waits_for_the_next_freed_area_then_defers_after_the_wait(self):
        self.assertEqual(background_launch.AREA_WAIT, 5 * 60)
        rig = Rig(self)
        holders = [rig.launch(f"hold{index}") for index in range(4)]
        areas = {run.name: run.ready()["area"] for run in holders}
        waiter = rig.launch("waiter")
        until(lambda: waiter.row("waiting"), "the fifth lease to wait")
        time.sleep(.5)
        self.assertIsNone(waiter.row("ready"))
        self.assertIsNone(rig.record("waiter"))
        holders[2].release()
        self.assertEqual(holders[2].wait(), 0)
        self.assertEqual(waiter.ready()["area"], areas["hold2"])
        # Every area is held again. One that waits past the wait is deferred, naming the full display.
        late = rig.launch("late", env={"TEST_AREA_WAIT": "1.5"})
        self.assertEqual(late.wait(), 75, late.text())
        deferred = late.row("deferred")
        self.assertEqual((deferred["reason"], deferred["display"], deferred["areas"]),
                         ("display_full", "Thrum Shared Display", 4), deferred)
        self.assertIsNone(rig.record("late"))
        for run in (*holders, waiter):
            run.release()

    def test_05_a_killed_launchers_area_stays_held_until_its_helper_has_drained_and_exited(self):
        rig = Rig(self)
        run = rig.launch("killed", hold_flags=("ignore-term",))
        ready = run.ready()
        record = run.held()
        os.kill(run.proc.pid, signal.SIGKILL)
        run.proc.wait(timeout=5)
        samples = []
        while alive(ready["helper_pid"]):
            status = rig.status()
            samples.append((alive(ready["helper_pid"]), status["areas"][ready["area"] - 1]["state"]))
            time.sleep(.01)
        self.assertTrue(samples)
        self.assertFalse([sample for sample in samples if sample[0] and sample[1] == "free"], samples)
        self.assertFalse(alive(record["pid"]))
        until(lambda: rig.status()["areas"][ready["area"] - 1]["state"] == "free", "the area freed")

    def test_06_a_killed_helpers_run_is_stopped_before_its_area_is_granted_again(self):
        rig = Rig(self)
        others = [rig.launch(f"other{index}") for index in range(3)]
        for other in others:
            other.ready()
        victim = rig.launch("victim", hold_flags=("grandchild",))
        ready = victim.ready()
        record = victim.held()
        self.assertTrue(alive(record["grandchild"]))
        waiter = rig.launch("waiter")
        until(lambda: waiter.row("waiting"), "a lease waiting for the area")
        os.kill(ready["helper_pid"], signal.SIGKILL)
        granted = waiter.ready()
        self.assertEqual(granted["area"], ready["area"])
        self.assertFalse(alive(record["grandchild"]), "the host granted the area while the run lived")
        lost = [row for row in rig.host_log("hold_lost") if row["area"] == ready["area"]]
        freed = [row for row in rig.host_log("freed") if row["area"] == ready["area"]]
        grants = [row for row in rig.host_log("granted") if row["area"] == ready["area"]]
        self.assertTrue(lost and freed)
        self.assertLessEqual(lost[0]["time"], freed[0]["time"])
        self.assertLessEqual(freed[0]["time"], grants[-1]["time"])
        self.assertNotEqual(victim.wait(), 0)
        for run in (*others, waiter):
            run.release()

    def test_07_when_the_host_dies_each_lease_ends_display_gone_and_the_next_starts_a_new_host(self):
        rig = Rig(self)
        runs = [rig.launch(f"lease{index}") for index in range(2)]
        ready = [run.ready() for run in runs]
        records = [run.held() for run in runs]
        host_pid = ready[0]["host_pid"]
        os.kill(host_pid, signal.SIGKILL)
        for run, record in zip(runs, records):
            self.assertEqual(run.wait(), background_launch.LEASE_ENDED_EXIT, run.text())
            self.assertIn("lease ended: display_gone", run.text())
            self.assertEqual(run.rows()[-1]["reason"], "display_gone")
            self.assertFalse(run.rows()[-1]["freed"])
            until(lambda: not alive(record["pid"]), "the command stopped")
        until(lambda: rig.events("remove"), "the old display removed")
        after = rig.launch("after", sys.executable, "-c", "pass")
        self.assertEqual(after.wait(), 0, after.text())
        self.assertNotEqual(after.row("ready")["host_pid"], host_pid)
        self.assertEqual(len(rig.events("create")), 2)

    def test_09_files_left_by_a_restart_are_not_a_host(self):
        rig = Rig(self)
        rig.state.mkdir(parents=True)
        where = display_host.paths(rig.state)
        where["lock"].write_text("")
        stale = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        stale.bind(str(where["socket"]))
        stale.close()
        where["uuid"].write_text(KNOWN_UUID + "\n")
        self.assertTrue(where["socket"].exists())
        run = rig.launch("after-restart", sys.executable, "-c", "pass")
        self.assertEqual(run.wait(), 0, run.text())

    def test_10_the_first_uuid_is_recorded_and_a_different_one_is_refused(self):
        rig = Rig(self)
        record = display_host.paths(rig.state)["uuid"]
        for attempt in range(2):
            run = rig.launch(f"same{attempt}", sys.executable, "-c", "pass")
            self.assertEqual(run.wait(), 0, run.text())
            self.assertEqual(record.read_text().strip(), KNOWN_UUID)
            # The host keeps its display; the stop command ends it so the next lease creates it again.
            self.assertEqual(rig.stop().returncode, 0)
            until(lambda: not alive(run.row("ready")["host_pid"]), "the host's exit")
        other = rig.launch("other", sys.executable, "-c", "pass",
                           env={"TEST_UUID": "AD884E06-38F2-4575-8815-C3F634AAF75A"})
        self.assertEqual(other.wait(), 75, other.text())
        deferred = other.row("deferred")
        self.assertEqual(deferred["reason"], "unexpected display UUID")
        self.assertEqual((deferred["recorded"], deferred["reported"]),
                         (KNOWN_UUID, "AD884E06-38F2-4575-8815-C3F634AAF75A"))
        self.assertIn("Update scripts/virtual_display.m", deferred["remedy"])
        self.assertIsNone(other.row("ready"))
        self.assertEqual(record.read_text().strip(), KNOWN_UUID)
        until(lambda: len(rig.events("remove")) == 3, "the refused display removed")

    def test_11_an_unanswered_display_query_creates_nothing(self):
        self.assertEqual(display_host.QUERY_TIMEOUT, 10)
        rig = Rig(self, TEST_HOST_QUERY_TIMEOUT="0.5", TEST_QUERY_SLEEP="5")
        run = rig.launch("wedged", sys.executable, "-c", "pass")
        self.assertEqual(run.wait(), 75, run.text())
        deferred = run.row("deferred")
        self.assertEqual(deferred["reason"], "display services are not answering")
        self.assertGreaterEqual(deferred["seconds"], 0.5)
        self.assertEqual(rig.events("create"), [])

    def test_12_a_simulated_fault_is_deferred_without_contacting_the_host(self):
        rig = Rig(self)
        for fault, operation in (("api", "resolve CGVirtualDisplay API"), ("mode", "applySettings")):
            with self.subTest(fault=fault):
                run = rig.launch(f"fault-{fault}", sys.executable, "-c", "pass",
                                 env={"THRUM_VIRTUAL_DISPLAY_FAULT": fault})
                self.assertEqual(run.wait(), 75, run.text())
                self.assertEqual(run.rows()[0]["operation"], operation)
                self.assertIsNone(run.row("ready"))
        self.assertFalse(rig.state.exists(), "a faulted lease reached the host")
        self.assertEqual(rig.events(), [])

    def test_13_a_protocol_mismatch_names_the_checkout_to_update(self):
        rig = Rig(self, TEST_HOST_PROTOCOL="99")
        run = rig.launch("mismatch", sys.executable, "-c", "pass")
        self.assertEqual(run.wait(), 75, run.text())
        deferred = run.row("deferred")
        self.assertEqual(deferred["reason"], "protocol mismatch")
        self.assertEqual((deferred["host_version"], deferred["lease_version"]), (99, display_host.PROTOCOL))
        self.assertEqual(deferred["host_checkout"], "test-host-checkout")
        self.assertIn("test-host-checkout", deferred["remedy"])
        self.assertIn(str(background_launch.CHECKOUT), deferred["remedy"])

    def test_14_the_area_rides_in_thrum_display_and_every_forwarder_passes_it_unchanged(self):
        rig = Rig(self)
        outer = rig.launch("outer")
        ready = outer.ready()
        record = outer.held()
        value = record["env"]["THRUM_DISPLAY"]
        self.assertEqual(value, f"Thrum Shared Display#area={ready['area']}:" +
                         ",".join(map(str, ready["area_rect"])))
        self.assertEqual(background_launch.parse_selector(value),
                         ("Thrum Shared Display", {"area": ready["area"], "rect": ready["area_rect"]}))
        # The lease sets no other variable for the area.
        self.assertEqual(set(background_launch.LEASE_KEYS),
                         {"THRUM_BACKGROUND", "THRUM_DISPLAY", background_launch.VIRTUAL_ID, background_launch.DEADLINE})
        # A child given only the three forwarded variables reuses the lease without asking the host.
        only = {"THRUM_BACKGROUND": "1", "THRUM_DISPLAY": value, background_launch.VIRTUAL_ID: str(FAKE_ID)}
        connections = len(rig.host_log("granted"))
        nested = rig.launch("nested", env=only)
        nested_record = nested.held()
        self.assertEqual(nested_record["env"]["THRUM_DISPLAY"], value)
        self.assertEqual(nested_record["env"][background_launch.VIRTUAL_ID], str(FAKE_ID))
        nested.release()
        self.assertEqual(nested.wait(), 0, nested.text())
        self.assertIsNone(nested.row("ready"))
        self.assertEqual(len(rig.host_log("granted")), connections)
        metadata = background_launch.display_metadata(only)
        self.assertEqual((metadata["display_name"], metadata["run_area"], metadata["area_rect"]),
                         ("Thrum Shared Display", ready["area"], ready["area_rect"]))
        with mock.patch.dict(os.environ, only, clear=False):
            self.assertEqual(background_launch.with_lease({})["THRUM_DISPLAY"], value)
            command = background_launch.open_background("Game.app", "--x")
        self.assertIn(f"THRUM_DISPLAY={value}", command)
        node = shutil.which("node")
        self.assertIsNotNone(node, "node runs scripts/background_launch.mjs")
        script = ("import {openBackground} from " + json.dumps((SCRIPTS_DIR / "background_launch.mjs").as_uri()) +
                  "; console.log(JSON.stringify(openBackground('Game.app')))")
        forwarded = json.loads(subprocess.check_output([node, "--input-type=module", "-e", script],
                                                       env={**rig.env, **only}, text=True))
        self.assertIn(f"THRUM_DISPLAY={value}", forwarded)
        self.assertIn(f"{background_launch.VIRTUAL_ID}={FAKE_ID}", forwarded)
        outer.release()
        self.assertEqual(outer.wait(), 0, outer.text())

    def test_17_the_games_repository_creates_no_display_and_leases_through_this_checkout(self):
        sys.path.insert(0, str(SCRIPTS_DIR))
        import game_gate
        repository = game_gate.games_repository(SCRIPTS_DIR.parent)
        self.assertTrue((repository / ".git").exists(), f"missing games repository: {repository}")
        revision = game_gate.git(repository, "rev-parse", "HEAD")
        named = subprocess.run(["git", "-C", str(repository), "grep", "-l", "CGVirtualDisplay", revision],
                               capture_output=True, text=True)
        self.assertEqual(named.returncode, 1, named.stdout)
        tracked = game_gate.git(repository, "ls-tree", "-r", "--name-only", revision).splitlines()
        for gone in ("v1-game/scripts/virtual_display.m", "v1-game/scripts/background_launch.py"):
            self.assertNotIn(gone, tracked)
        # Stage the checked-out revision as game_gate.py does: the game beside a `thrum` link to this checkout.
        with tempfile.TemporaryDirectory(prefix="wp10-games-") as directory:
            stage = Path(directory)
            (stage / "thrum").symlink_to(SCRIPTS_DIR.parent, target_is_directory=True)
            detached = stage / "thrum-games"
            detached.mkdir()
            archive = subprocess.run(["git", "-C", str(repository), "archive", revision, "v1-game/scripts"],
                                     capture_output=True, check=True).stdout
            subprocess.run(["tar", "-x", "-C", str(detached)], input=archive, check=True)
            probe = ("import sys; sys.path.insert(0, sys.argv[1]); import game, showcase_frames, inspect; "
                     "src = inspect.getsource(showcase_frames.mac_window); "
                     "assert 'engine_launcher()' in src and 'background_launch.virtual_display' in src, src; "
                     "print(game.background_launch.__file__)")
            loaded = subprocess.run([sys.executable, "-c", probe, str(detached / "v1-game/scripts")],
                                    capture_output=True, text=True, env={**os.environ, "PYTHONDONTWRITEBYTECODE": "1"})
        self.assertEqual(loaded.returncode, 0, loaded.stderr)
        self.assertEqual(Path(loaded.stdout.strip()).resolve(), (SCRIPTS_DIR / "background_launch.py").resolve())


WP10_REVISION = "602f571f3"
# The display scripts at each revision from the first that created a display (WP6) to WP10.
DISPLAY_REVISIONS = ("d0650f6bc", "3a384a543", "77ecf8e88", "28bf3c4fd", "6bb1aa28b", "f8f41aedf", "5efd058a2",
                     "dfd136367", "602f571f3")
GAMES_HELPER_REVISION = "59c1727"
READINGS = SCRIPTS_DIR.parent / "tests/fixtures/platform-runtime-mac/colorsync-readings.json"


def git_show(repository, revision, path):
    return subprocess.run(["git", "-C", str(repository), "show", f"{revision}:{path}"], capture_output=True,
                          check=True).stdout


def assertions_owned_by(pids):
    """Lines of ``pmset -g assertions`` that name one of these processes."""
    text = subprocess.run(["/usr/bin/pmset", "-g", "assertions"], capture_output=True, encoding="utf-8",
                          errors="replace", timeout=30).stdout
    return [line for line in text.splitlines() if any(re.search(rf"\bpid {pid}\b", line) for pid in pids)]


class DisplayBudgetTests(unittest.TestCase):
    """WP11.1: the display is kept for the boot, creations are counted and budgeted, and a busy ColorSync
    refuses a creation. Allocation, the boot time and the reading are faked, in each test's own state."""

    def test_01_with_no_lease_held_the_host_keeps_its_display_well_past_the_old_idle_minute(self):
        self.assertFalse(hasattr(display_host, "IDLE"), "the host still has an idle time")
        import inspect
        serve = inspect.getsource(display_host.Host.serve)
        self.assertIn("select(0.05 if self.stopping else None)", serve)
        # The host's clock runs 100 times faster: 2.5 s here is over four minutes for the host.
        rig = Rig(self, TEST_CLOCK_SCALE="100")
        first = rig.launch("first", sys.executable, "-c", "pass")
        self.assertEqual(first.wait(), 0, first.text())
        host_pid = first.row("ready")["host_pid"]
        display_pid = rig.events("create")[0]["pid"]
        time.sleep(2.5)
        self.assertTrue(alive(host_pid), "the host exited with no lease held")
        self.assertTrue(alive(display_pid), "the display was removed with no lease held")
        self.assertEqual(rig.events("remove"), [])
        self.assertEqual([row for row in rig.host_log() if row["event"] in ("idle_exit", "exit")], [])
        self.assertEqual(assertions_owned_by([host_pid, display_pid]), [])
        status = rig.report()
        self.assertEqual((status["host_pid"], status["display_id"]), (host_pid, FAKE_ID))

    def test_02_leases_apart_and_together_are_granted_by_one_host_with_one_creation(self):
        rig = Rig(self, TEST_CLOCK_SCALE="100")
        hosts = set()
        for index in range(3):
            run = rig.launch(f"apart{index}", sys.executable, "-c", "pass")
            self.assertEqual(run.wait(), 0, run.text())
            hosts.add(run.row("ready")["host_pid"])
            time.sleep(1.0)  # 100 s of the host's clock, more than WP10's idle minute
        together = [rig.launch(f"together{index}") for index in range(4)]
        for run in together:
            hosts.add(run.ready()["host_pid"])
        for run in together:
            run.release()
        for run in together:
            self.assertEqual(run.wait(), 0, run.text())
        self.assertEqual(len(hosts), 1, hosts)
        self.assertEqual(len(rig.events("create")), 1)
        self.assertEqual(len(rig.creations()["creations"]), 1)
        self.assertEqual(rig.creations()["boot"], FAKE_BOOT)

    def test_03_a_creation_is_counted_before_it_starts_even_when_it_fails_or_kills_the_host(self):
        rig = Rig(self, TEST_DISPLAY_FAIL="refuse")
        run = rig.launch("refused", sys.executable, "-c", "pass")
        self.assertEqual(run.wait(), 75, run.text())
        self.assertEqual(run.row("deferred")["operation"], "applySettings")
        record = rig.creations()
        self.assertEqual(len(record["creations"]), 1)
        self.assertLess(record["creations"][0]["time"], rig.events("create")[0]["t"])
        # A creation that kills its host is counted too. Since WP12 the lease that waited starts no further
        # host (test_host_failure_05); a later lease's host creates the display and counts again.
        rig = Rig(self, TEST_DISPLAY_FAIL="kill-host")
        run = rig.launch("killer", sys.executable, "-c", "pass")
        self.assertEqual(run.wait(), 75, run.text())
        later = rig.launch("later", sys.executable, "-c", "pass")
        self.assertEqual(later.wait(), 0, later.text())
        killed = rig.events("kill_host")[0]["host"]
        record = rig.creations()["creations"]
        self.assertEqual([row["host_pid"] for row in record], [killed, later.row("ready")["host_pid"]])
        self.assertEqual(len(rig.events("create")), 2)

    def test_04_with_the_budget_spent_a_new_host_creates_nothing_and_names_the_remedy(self):
        self.assertEqual(display_host.CREATION_BUDGET, 5)
        rig = Rig(self)
        rig.write_creations(5)
        runs = [rig.launch(f"lease{index}") for index in range(2)]
        for run in runs:
            self.assertEqual(run.wait(), 75, run.text())
            deferred = run.row("deferred")
            self.assertEqual((deferred["reason"], deferred["budget"], deferred["creations"]),
                             ("display creation budget spent", 5, 5), deferred)
            self.assertIn("Restart the Mac", deferred["remedy"])
            self.assertIsNone(rig.record(run.name), "the command started")
        self.assertEqual(rig.events("create"), [])
        self.assertEqual(rig.events("reading"), [], "a spent budget needs no reading")
        self.assertEqual(len(rig.creations()["creations"]), 5)

    def test_05_creations_recorded_under_an_earlier_boot_are_not_counted(self):
        rig = Rig(self)
        rig.write_creations(5, boot="999999999.000001")
        run = rig.launch("new-boot", sys.executable, "-c", "pass")
        self.assertEqual(run.wait(), 0, run.text())
        record = rig.creations()
        self.assertEqual((record["boot"], len(record["creations"])), (FAKE_BOOT, 1))

    def test_06_a_record_that_cannot_be_read_is_a_spent_budget_naming_the_file(self):
        for label, write in (("garbled", lambda path: path.write_text("{not json")),
                             ("wrong shape", lambda path: path.write_text('{"boot": 1}')),
                             ("unreadable", lambda path: (path.write_text("{}"), path.chmod(0)))):
            with self.subTest(record=label):
                rig = Rig(self)
                rig.state.mkdir(parents=True)
                path = display_host.paths(rig.state)["record"]
                write(path)
                before = path.stat()
                run = rig.launch("lease", sys.executable, "-c", "pass")
                self.assertEqual(run.wait(), 75, run.text())
                deferred = run.row("deferred")
                self.assertEqual(deferred["reason"], "creation record unreadable")
                self.assertEqual(deferred["file"], str(path))
                self.assertIn(str(path), deferred["remedy"])
                self.assertEqual(rig.events("create"), [])
                after = path.stat()
                self.assertEqual((before.st_size, before.st_mtime_ns), (after.st_size, after.st_mtime_ns))
                path.chmod(0o600)

    def test_07_no_argument_environment_variable_or_file_raises_the_budget_or_skips_the_record(self):
        source = (SCRIPTS_DIR / "display_host.py").read_text()
        self.assertEqual(re.findall(r"^CREATION_BUDGET\s*=.*$", source, re.MULTILINE), ["CREATION_BUDGET = 5"])
        self.assertEqual(len(re.findall(r"\bCREATION_BUDGET\s*=", source)), 1)
        for forbidden in ("os.environ", "getenv"):
            self.assertNotIn(forbidden, source)
        launcher = (SCRIPTS_DIR / "background_launch.py").read_text()
        self.assertNotIn("CREATION_BUDGET", launcher)
        rig = Rig(self)
        rig.write_creations(5, budget=99, skip_record=True)
        help_text = subprocess.run([sys.executable, str(SCRIPTS_DIR / "display_host.py"), "--help"],
                                   capture_output=True, text=True).stdout
        self.assertNotRegex(help_text, r"budget|skip|record|force")
        unknown = rig.host("--budget", "99")
        self.assertNotEqual(unknown.wait(timeout=10), 0)
        tries = {"THRUM_DISPLAY_BUDGET": "99", "THRUM_CREATION_BUDGET": "99", "CREATION_BUDGET": "99",
                 "THRUM_SKIP_DISPLAY_BUDGET": "1", "THRUM_DISPLAY_FORCE": "1"}
        run = rig.launch("forced", sys.executable, "-c", "pass", env=tries)
        self.assertEqual(run.wait(), 75, run.text())
        self.assertEqual(run.row("deferred")["reason"], "display creation budget spent")
        self.assertEqual(rig.events("create"), [])
        # The helper's display mode refuses any creation the host's record does not count, whatever starts it.
        source = (SCRIPTS_DIR / "virtual_display.m").read_text()
        self.assertIn("static const NSUInteger kCreationBudget = 5;", source)
        # The check is the display mode's own, run through the `counted` mode, which creates nothing.
        binary = helper_binary()
        boot = display_host.boot_id()
        mine = {"host_pid": os.getpid()}
        with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
            state = Path(tmp)
            for label, lock_name, record, why in (
                    ("counted", "display.lock", {"boot": boot, "creations": [mine] * 5}, None),
                    ("over budget", "display.lock", {"boot": boot, "creations": [mine] * 6}, "budget is spent"),
                    ("earlier boot", "display.lock", {"boot": "1.000001", "creations": [mine]}, "another boot"),
                    ("another host", "display.lock", {"boot": boot, "creations": [{"host_pid": 1}]}, "not counted by"),
                    ("no creation", "display.lock", {"boot": boot, "creations": []}, "counts no creation"),
                    ("garbled", "display.lock", "{", "cannot be read"),
                    ("no record", "display.lock", None, "no record"),
                    ("WP10's lock", "host.lock", {"boot": boot, "creations": [mine]}, "not the display host's lock")):
                with self.subTest(helper=label):
                    path = state / "creations.json"
                    if record is None:
                        path.unlink(missing_ok=True)
                    else:
                        path.write_text(record if isinstance(record, str) else json.dumps(record))
                    lock = os.open(state / lock_name, os.O_CREAT | os.O_RDWR, 0o600)
                    try:
                        result = subprocess.run([binary, "counted", str(lock)], capture_output=True, text=True,
                                                stdin=subprocess.DEVNULL, pass_fds=(lock,), timeout=10)
                    finally:
                        os.close(lock)
                    answer = json.loads(result.stdout)
                    if why is None:
                        self.assertEqual((result.returncode, answer), (0, {"counted": True}))
                    else:
                        self.assertEqual((result.returncode, answer["counted"]), (1, False), answer)
                        self.assertIn(why, answer["why"])
            # The display mode itself refuses before it creates; this record fails two checks at once.
            (state / "creations.json").write_text(json.dumps({"boot": "1.000001", "creations": [{"host_pid": 1}]}))
            lock = os.open(state / "display.lock", os.O_CREAT | os.O_RDWR, 0o600)
            try:
                fcntl.flock(lock, fcntl.LOCK_EX)
                result = subprocess.run([binary, "display", str(lock)], capture_output=True, text=True,
                                        stdin=subprocess.DEVNULL, pass_fds=(lock,), timeout=10)
            finally:
                os.close(lock)
            self.assertEqual((result.returncode, result.stdout), (64, ""), result)
            self.assertIn("does not count this creation", result.stderr)
        display = source[source.index("static int display(int argc"):source.index("static int describe(void)")]
        self.assertLess(display.index("counted_creation(lock)"), display.index("NSClassFromString"))

    def test_08_a_busy_or_unknown_colorsync_reading_creates_nothing(self):
        threshold = display_host.READING_THRESHOLD
        for value in (f"{threshold}", f"{threshold * 3}"):
            with self.subTest(reading=value):
                rig = Rig(self, TEST_READING=value)
                runs = [rig.launch(f"lease{index}") for index in range(2)]
                for run in runs:
                    self.assertEqual(run.wait(), 75, run.text())
                    deferred = run.row("deferred")
                    self.assertEqual((deferred["reason"], deferred["reading"], deferred["threshold"]),
                                     ("ColorSync daemons overloaded", float(value), threshold), deferred)
                    self.assertIn("Restart the Mac", deferred["remedy"])
                    self.assertIsNone(rig.record(run.name))
                self.assertEqual(rig.events("create"), [])
                record = rig.creations()
                self.assertEqual(record["creations"], [])
                self.assertEqual(record["last_reading"]["value"], float(value))
        rig = Rig(self, TEST_READING="unavailable")
        run = rig.launch("unknown", sys.executable, "-c", "pass")
        self.assertEqual(run.wait(), 75, run.text())
        deferred = run.row("deferred")
        self.assertEqual(deferred["reason"], "ColorSync reading unavailable")
        self.assertIn("faked", deferred["why"])
        self.assertEqual(rig.events("create"), [])

    def test_09_a_lease_to_a_host_with_the_display_is_granted_whatever_the_count_and_reading(self):
        rig = Rig(self)
        reading = rig.dir / "reading"
        reading.write_text("0.4")
        rig.env["TEST_READING_FILE"] = str(reading)
        first = rig.launch("first", sys.executable, "-c", "pass")
        self.assertEqual(first.wait(), 0, first.text())
        reading.write_text("50")
        record = rig.creations()
        record["creations"] = record["creations"] * 5
        display_host.paths(rig.state)["record"].write_text(json.dumps(record))
        second = rig.launch("second", sys.executable, "-c", "pass")
        self.assertEqual(second.wait(), 0, second.text())
        self.assertEqual(second.row("ready")["host_pid"], first.row("ready")["host_pid"])
        self.assertEqual(second.row("ready")["creations"], 5)
        self.assertEqual(len(rig.events("create")), 1)
        self.assertEqual(len(rig.events("reading")), 1)

    def test_10_a_refusing_host_answers_the_waiting_leases_exits_and_nothing_starts_another(self):
        rig = Rig(self)
        rig.write_creations(5)
        runs = [rig.launch(f"lease{index}") for index in range(3)]
        for run in runs:
            self.assertEqual(run.wait(), 75, run.text())
            self.assertEqual(run.row("deferred")["reason"], "display creation budget spent")
        started = rig.host_pids()
        self.assertLessEqual(len(started), len(runs))
        until(lambda: not any(alive(pid) for pid in started), "the refusing hosts' exit", seconds=10)
        time.sleep(2)
        self.assertEqual(rig.host_pids(), started, "a host started with no lease asking")
        self.assertTrue(rig.host_log("refused"))
        # A new lease asks again, and is refused again.
        again = rig.launch("again", sys.executable, "-c", "pass")
        self.assertEqual(again.wait(), 75, again.text())
        self.assertGreater(len(rig.host_pids()), len(started))
        self.assertEqual(rig.events("create"), [])

    def test_11_a_lease_of_another_protocol_is_refused_naming_the_stop_command_and_the_host_is_untouched(self):
        rig = Rig(self, TEST_HOST_PROTOCOL="99")
        host = rig.host()
        until(lambda: rig.events("create") and rig.status(), "the other protocol's host and display")
        run = rig.launch("mismatch", sys.executable, "-c", "pass")
        self.assertEqual(run.wait(), 75, run.text())
        deferred = run.row("deferred")
        self.assertEqual((deferred["reason"], deferred["host_version"], deferred["lease_version"]),
                         ("protocol mismatch", 99, display_host.PROTOCOL))
        self.assertEqual(deferred["stop_command"], display_host.STOP_COMMAND)
        self.assertIn(display_host.STOP_COMMAND, deferred["remedy"])
        self.assertIsNone(rig.record("mismatch"))
        time.sleep(.5)
        self.assertIsNone(host.poll())
        self.assertEqual(rig.status()["host_pid"], host.pid)
        self.assertEqual((len(rig.events("create")), rig.events("remove")), (1, []))

    def test_12_the_stop_command_is_refused_while_a_lease_is_held_and_otherwise_ends_the_host(self):
        rig = Rig(self)
        held = rig.launch("held")
        host_pid = held.ready()["host_pid"]
        refused = rig.stop()
        self.assertEqual(refused.returncode, 1, refused)
        answer = json.loads(refused.stdout)
        self.assertEqual((answer["result"], answer["reason"]), ("refused", "a lease is held"))
        self.assertTrue(alive(host_pid))
        self.assertEqual(rig.events("remove"), [])
        held.release()
        self.assertEqual(held.wait(), 0, held.text())
        stopped = rig.stop()
        self.assertEqual(stopped.returncode, 0, stopped)
        answer = json.loads(stopped.stdout)
        self.assertEqual(answer["result"], "stopping")
        self.assertIn("spends one creation", answer["note"])
        until(lambda: not alive(host_pid), "the stopped host's exit")
        self.assertEqual(len(rig.events("remove")), 1)
        after = rig.launch("after", sys.executable, "-c", "pass")
        self.assertEqual(after.wait(), 0, after.text())
        self.assertNotEqual(after.row("ready")["host_pid"], host_pid)
        self.assertEqual(len(rig.creations()["creations"]), 2)
        self.assertEqual(json.loads(rig.stop().stdout)["result"], "stopping")

    def test_13_the_status_report_gives_the_count_budget_reading_and_the_hosts_checkout_and_commit(self):
        rig = Rig(self)
        idle = rig.report()
        self.assertEqual((idle["host_pid"], idle["creations"], idle["budget"]), (None, 0, 5))
        checkout = str(SCRIPTS_DIR.parent)
        host = rig.host("--checkout", checkout)
        until(lambda: rig.status(), "the host")
        report = rig.report()
        commit = subprocess.check_output(["git", "-C", checkout, "rev-parse", "HEAD"], text=True).strip()
        self.assertEqual((report["host_pid"], report["checkout"], report["commit"]), (host.pid, checkout, commit))
        self.assertEqual((report["creations"], report["budget"], report["boot"]), (1, 5, FAKE_BOOT))
        self.assertEqual(report["last_reading"]["value"], 0.4)
        self.assertEqual(report["last_reading"]["threshold"], display_host.READING_THRESHOLD)
        run = rig.launch("lease", sys.executable, "-c", "pass")
        self.assertEqual(run.wait(), 0, run.text())
        ready = run.row("ready")
        self.assertEqual((ready["creations"], ready["budget"], ready["host_commit"]), (1, 5, commit))

    def _wp10(self, rig):
        """WP10's display scripts from git, driven with its allocation faked, against the rig's state."""
        old = rig.dir / "wp10"
        (old / "scripts").mkdir(parents=True)
        for name in ("display_host.py", "background_launch.py", "virtual_display.m"):
            (old / "scripts" / name).write_bytes(git_show(SCRIPTS_DIR.parent, WP10_REVISION, f"scripts/{name}"))
        binary = old / "virtual-display"
        subprocess.run(["/usr/bin/clang", "-fobjc-arc", "-O2", "-framework", "AppKit", "-framework", "CoreGraphics",
                        "-framework", "IOKit", "-framework", "ColorSync", str(old / "scripts/virtual_display.m"),
                        "-o", str(binary)], check=True, capture_output=True)
        here = str(rig.dir)
        (old / "host_driver.py").write_text(f"""
import os, sys
sys.path.insert(0, {str(old / 'scripts')!r})
import display_host
display_host.display_command = lambda binary, fd: [sys.executable, {here!r} + '/fake_display.py', 'display', str(fd)]
display_host.screens_command = lambda binary: [sys.executable, {here!r} + '/fake_screens.py']
sys.exit(display_host.main(sys.argv[1:]))
""")
        (old / "launcher_driver.py").write_text(f"""
import os, sys
from pathlib import Path
sys.path.insert(0, {str(old / 'scripts')!r})
import background_launch
state = Path(os.environ['TEST_STATE'])
background_launch.state_directory = lambda: state
background_launch._compile_helper = lambda directory: Path({str(binary)!r})
background_launch._host_command = lambda binary: [sys.executable, {str(old / 'host_driver.py')!r},
    '--binary', str(binary), '--state', str(state), '--checkout', 'wp10-checkout']
background_launch.AREA_WAIT = 20
sys.argv = ['background_launch.py', *sys.argv[1:]]
sys.exit(background_launch.main())
""")
        return old, binary

    def _wp10_lease_and_host(self, rig, old, binary, label):
        creates = len(rig.events("create"))
        host = subprocess.run([sys.executable, str(old / "host_driver.py"), "--binary", str(binary), "--state",
                               str(rig.state), "--checkout", "wp10-checkout"], env=rig.env, capture_output=True,
                              text=True, timeout=30, stdin=subprocess.DEVNULL)
        started = time.monotonic()
        lease = subprocess.run([sys.executable, str(old / "launcher_driver.py"), "--", sys.executable,
                                str(rig.dir / "hold.py"), f"wp10-{label}", str(rig.dir)], env=rig.env,
                               capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)
        self.assertEqual(len(rig.events("create")), creates, f"WP10 created a display ({label})")
        self.assertNotEqual(lease.returncode, 0, lease.stderr)
        self.assertIsNone(rig.record(f"wp10-{label}"), "the WP10 lease's command started")
        return host, lease, time.monotonic() - started

    def test_14_a_wp10_host_creates_no_display_and_a_wp10_lease_ends_before_its_command(self):
        rig = Rig(self)
        # The per-user state as WP10 left it: its lock file, a stale socket and the UUID record.
        rig.state.mkdir(parents=True)
        where = display_host.paths(rig.state)
        where["legacy_lock"].write_text("")
        where["uuid"].write_text(KNOWN_UUID + "\n")
        old, binary = self._wp10(rig)
        run = rig.launch("current")
        current_host = run.ready()["host_pid"]
        self.assertTrue(where["legacy_lock"].is_dir())
        host, lease, _ = self._wp10_lease_and_host(rig, old, binary, "while-running")
        self.assertNotEqual(host.returncode, 0, host.stderr)
        self.assertIn("IsADirectoryError", host.stderr)
        deferred = [json.loads(line) for line in lease.stderr.splitlines() if line.startswith('{"result": "deferred"')]
        self.assertEqual(deferred[-1]["reason"], "protocol mismatch", lease.stderr)
        self.assertEqual(lease.returncode, 75)
        self.assertTrue(alive(current_host))
        self.assertEqual(rig.status()["host_pid"], current_host)
        run.release()
        self.assertEqual(run.wait(), 0, run.text())
        # With no current host running.
        self.assertEqual(rig.stop().returncode, 0)
        until(lambda: not alive(current_host), "the current host's exit")
        self.assertTrue(where["legacy_socket"].is_file() and not where["legacy_socket"].is_symlink())
        host, lease, seconds = self._wp10_lease_and_host(rig, old, binary, "none-running")
        self.assertNotEqual(host.returncode, 0, host.stderr)
        self.assertIn("Socket operation on non-socket", lease.stderr)
        self.assertLess(seconds, 15)
        self.assertEqual(where["uuid"].read_text().strip(), KNOWN_UUID)
        self.assertEqual(len(rig.events("create")), 1)

    def test_15_the_checkout_audit_names_every_checkout_that_can_create_a_display_and_changes_nothing(self):
        root = SCRIPTS_DIR.parent
        import game_gate
        games = game_gate.games_repository(root)
        with tempfile.TemporaryDirectory(prefix="wp11-audit-") as directory:
            base = Path(directory)
            checkouts = []
            for revision in DISPLAY_REVISIONS:
                checkout = base / f"thrum-{revision}"
                checkout.mkdir()
                archive = subprocess.run(["git", "-C", str(root), "archive", revision, "scripts"],
                                         capture_output=True, check=True).stdout
                subprocess.run(["tar", "-x", "-C", str(checkout)], input=archive, check=True)
                checkouts.append(checkout)
            copy = base / "thrum-games-copy" / "v1-game" / "scripts"
            copy.mkdir(parents=True)
            (copy / "virtual_display.m").write_bytes(
                git_show(games, GAMES_HELPER_REVISION, "v1-game/scripts/virtual_display.m"))
            checkouts.append(base / "thrum-games-copy")
            current = base / "thrum-current"
            shutil.copytree(SCRIPTS_DIR, current / "scripts", ignore=shutil.ignore_patterns("__pycache__"))
            checkouts.append(current)

            def snapshot():
                return {str(path): (path.stat().st_mtime_ns, path.stat().st_size, path.read_bytes())
                        for path in base.rglob("*") if path.is_file()}

            before = snapshot()
            result = subprocess.run([sys.executable, str(SCRIPTS_DIR / "display_host.py"), "audit", "--only", "--json",
                                     *map(str, checkouts)], capture_output=True, text=True, timeout=120)
            self.assertEqual(snapshot(), before, "the audit changed a file")
        self.assertEqual(result.returncode, 1, result.stderr)
        rows = {row["path"]: row for row in map(json.loads, result.stdout.splitlines())}
        for checkout in checkouts[:-1]:
            row = rows[str(checkout)]
            self.assertEqual(row["verdict"], "named", row)
            self.assertTrue(row["findings"], row)
        self.assertEqual(rows[str(current)]["verdict"], "pass", rows[str(current)])
        self.assertEqual(rows[str(current)]["creators"], ["scripts/virtual_display.m"])

    def test_16_the_threshold_is_the_reading_a_spent_budget_would_give(self):
        readings = json.loads(READINGS.read_text())
        rows = {row["reading"]: row for row in readings["readings"]}
        before, one, overloaded = (rows[name]["value"] for name in ("healthy, no creation", "healthy, one creation",
                                                                    "overloaded"))
        self.assertTrue(None not in (before, one, overloaded), f"a tracked reading is not measured yet: {READINGS}")
        self.assertEqual(readings["unit"], display_host.READING_UNIT)
        expected = before + display_host.CREATION_BUDGET * (one - before)
        self.assertAlmostEqual(display_host.READING_THRESHOLD, round(expected, 2), places=2)
        self.assertLess(display_host.READING_THRESHOLD, overloaded)
        self.assertGreaterEqual(display_host.CREATION_BUDGET, 3)

    def test_17_the_boot_is_named_by_its_session_uuid_and_a_drifted_boot_time_record_still_counts(self):
        # macOS moves kern.boottime by fractions of a second within a boot when it corrects the clock.
        boot = display_host.boot_id()
        self.assertRegex(boot, r"^[0-9A-F]{8}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{12}$")
        self.assertEqual(display_host.boot_id(), boot)
        now = display_host.boot_time()
        mine = {"host_pid": os.getpid()}
        with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
            state = Path(tmp)
            record = state / "creations.json"
            for label, recorded, counted in (("this boot", boot, 2), ("drifted boot time", f"{now - 0.076:.6f}", 2),
                                             ("an earlier boot's time", f"{now - 86400:.6f}", 0),
                                             ("another boot", "00000000-0000-4000-8000-000000000002", 0)):
                with self.subTest(record=label):
                    record.write_text(json.dumps({"boot": recorded, "creations": [mine, mine]}))
                    self.assertEqual(len(display_host.read_record(state, boot)["creations"]), counted)
                    self.assertEqual(display_host.record_status(state, boot)["creations"], counted)


class HostFailureTests(unittest.TestCase):
    """WP12: every way to spend a creation is counted and a failure is reported once. Allocation, the boot
    and the reading are faked, in each test's own state folder; no case creates a display."""

    def deferred_of(self, rig, run):
        self.assertEqual(run.wait(), 75, run.text())
        deferred = [row for row in run.rows() if row.get("result") == "deferred"]
        self.assertEqual(len(deferred), 1, run.text())
        self.assertEqual(deferred[0]["host_log"], str(display_host.paths(rig.state)["log"]))
        self.assertIsNone(rig.record(run.name), "the command started")
        return deferred[0]

    def count(self, rig):
        return len(rig.creations()["creations"])

    def test_host_failure_01_to_04_and_07_a_failed_host_is_a_recorded_refusal_and_is_not_started_again(self):
        cases = (
            ("screens exits nonzero", {"TEST_SCREENS_FAIL": "nonzero", "TEST_SCREENS_FAIL_FROM": "2"},
             "the screens helper exited 3", "CGGetOnlineDisplayList failed"),
            ("screens output does not parse", {"TEST_SCREENS_FAIL": "garbage", "TEST_SCREENS_FAIL_FROM": "2"},
             "the screens helper's output did not parse", None),
            ("display child output does not parse", {"TEST_DISPLAY_FAIL": "garbage"},
             "the display child's output did not parse", "fake display child: something went wrong"))
        for label, env, reason, error_output in cases:
            with self.subTest(case=label):
                rig = Rig(self, **env)
                run = rig.launch("lease", sys.executable, "-c", "pass")
                deferred = self.deferred_of(rig, run)
                self.assertEqual(deferred["reason"], reason, deferred)
                self.assertIn("remedy", deferred)
                # (4) The failure followed a counted creation: the count is one and no further host started.
                self.assertEqual(self.count(rig), 1)
                self.assertEqual(len(rig.events("host_process")), 1, rig.events("host_process"))
                self.assertEqual(len(rig.events("create")), 1)
                record = rig.creations()
                self.assertEqual(record["last_refusal"]["reason"], reason)
                self.assertNotIn("held_refusal", record, "a failure that may not recur is not held")
                refused = rig.host_log("refused")
                self.assertEqual([row["reason"] for row in refused], [reason])
                # (7) The host's error output is in its log.
                if error_output:
                    stderr = " ".join(row["text"] for row in rig.host_log("stderr"))
                    self.assertIn(error_output, stderr)
                exits = until(lambda: rig.host_log("exit"), "the refusing host's exit", seconds=10)
                self.assertEqual([row["outcome"] for row in exits], ["refused"])
        # Before the creation is counted the same failure is reported once, with nothing counted.
        rig = Rig(self, TEST_SCREENS_FAIL="nonzero")
        deferred = self.deferred_of(rig, rig.launch("early", sys.executable, "-c", "pass"))
        self.assertEqual(deferred["reason"], "the screens helper exited 3")
        self.assertEqual((self.count(rig), len(rig.events("host_process")), rig.events("create")), (0, 1, []))

    def test_host_failure_before_listening_is_recorded_and_never_retried(self):
        for case, blocked_write in (("legacy lock", False), ("helper copy", False), ("helper copy", True)):
            with self.subTest(case=case, blocked_write=blocked_write):
                rig = Rig(self, TEST_HOST_SETUP_FAIL=case)
                if blocked_write:
                    (rig.state / "creations.json.partial").mkdir(parents=True)
                row = self.deferred_of(rig, rig.launch("setup", sys.executable, "-c", "pass"))
                self.assertIn(f"injected host setup failure: {case}", row["reason"])
                self.assertEqual(len(rig.events("host_process")), 1)
                self.assertEqual(rig.events("create"), [])
                self.assertEqual([entry["reason"] for entry in rig.host_log("refused")], [row["reason"]])
                self.assertTrue(any("OSError: injected host setup failure" in entry["text"]
                                    for entry in rig.host_log("stderr")))
                self.assertEqual(self.count(rig) if rig.creations() is not None else 0, 0)
                if not blocked_write:
                    self.assertEqual(rig.creations()["last_refusal"]["reason"], row["reason"])

    def test_host_failure_opening_the_lock_reports_its_cause_in_the_log(self):
        rig = Rig(self)
        lock = display_host.paths(rig.state)["lock"]
        lock.mkdir(parents=True)
        row = self.deferred_of(rig, rig.launch("lock-error", sys.executable, "-c", "pass"))
        self.assertIn("IsADirectoryError", row["reason"])
        self.assertIn(str(lock), row["reason"])
        self.assertEqual(len(rig.events("host_process")), 1)
        self.assertEqual(rig.events("create"), [])
        self.assertIsNone(rig.creations())
        self.assertEqual([entry["reason"] for entry in rig.host_log("refused")], [row["reason"]])

    def test_host_failure_a_silent_exit_before_counting_is_never_retried(self):
        rig = Rig(self, TEST_HOST_SETUP_FAIL="silent")
        row = self.deferred_of(rig, rig.launch("silent", sys.executable, "-c", "pass"))
        self.assertEqual((row["reason"], row["host_exit"]), ("the display host ended without answering", 42))
        self.assertEqual(len(rig.events("host_process")), 1)
        self.assertIsNone(rig.creations())
        self.assertEqual(rig.events("create"), [])

    def test_host_failure_a_live_unrelated_pid_in_a_free_lock_does_not_prevent_startup(self):
        rig = Rig(self)
        rig.state.mkdir()
        display_host.paths(rig.state)["lock"].write_text(f"{os.getpid()}\n")
        run = rig.launch("stale", sys.executable, "-c", "pass")
        run.ready(seconds=8)
        self.assertEqual(run.wait(), 0, run.text())
        self.assertNotEqual(run.row("ready")["host_pid"], os.getpid())
        self.assertEqual((self.count(rig), len(rig.events("host_process")), len(rig.events("create"))), (1, 1, 1))

    def test_host_failure_05_a_killed_host_defers_the_waiting_lease_and_a_later_lease_starts_a_new_host(self):
        rig = Rig(self, TEST_DISPLAY_FAIL="kill-host")
        run = rig.launch("waiting", sys.executable, "-c", "pass")
        deferred = self.deferred_of(rig, run)
        killed = rig.events("kill_host")[0]["host"]
        self.assertEqual(deferred["reason"], "the display host ended after counting a creation and recorded no reason")
        self.assertEqual(deferred["counted_by"], [killed])
        self.assertEqual(self.count(rig), 1)
        self.assertEqual(len(rig.events("host_process")), 1)
        later = rig.launch("later", sys.executable, "-c", "pass")
        self.assertEqual(later.wait(), 0, later.text())
        self.assertNotEqual(later.row("ready")["host_pid"], killed)
        self.assertEqual(self.count(rig), 2)
        self.assertEqual(rig.creations()["creations"][-1]["host_pid"], later.row("ready")["host_pid"])

    def test_host_failure_06_leases_started_together_wait_for_the_one_host_that_wins_the_start_race(self):
        for attempt in range(3):
            with self.subTest(attempt=attempt):
                rig = Rig(self)
                runs = [rig.launch(f"together{index}") for index in range(3)]
                hosts = {run.ready()["host_pid"] for run in runs}
                for run in runs:
                    run.release()
                for run in runs:
                    self.assertEqual(run.wait(), 0, run.text())
                    self.assertNotIn("did not answer", run.text())
                self.assertEqual(len(hosts), 1, hosts)
                self.assertEqual(rig.host_pids(), hosts)
                self.assertEqual(self.count(rig), 1)
                self.assertEqual(len(rig.events("create")), 1)

    def test_held_refusal_a_refusal_that_will_recur_costs_one_creation_for_the_boot(self):
        other = "AD884E06-38F2-4575-8815-C3F634AAF75A"
        for label, env, reason, remedy in (
                ("another display identity", {"TEST_UUID": other}, "unexpected display UUID",
                 "Update scripts/virtual_display.m"),
                ("the display child's deferral", {"TEST_DISPLAY_FAIL": "refuse"},
                 "the display child deferred: applySettings", "CGVirtualDisplay")):
            with self.subTest(case=label):
                rig = Rig(self, **env)
                rig.state.mkdir(parents=True)
                display_host.paths(rig.state)["uuid"].write_text(KNOWN_UUID + "\n")
                first = self.deferred_of(rig, rig.launch("first", sys.executable, "-c", "pass"))
                self.assertEqual(first["reason"], reason)
                self.assertIn(display_host.REMEDY_HELD, first["remedy"])
                self.hosts_gone(rig)
                held = rig.creations()["held_refusal"]
                self.assertEqual(held["reason"], reason)
                for index in range(3):
                    deferred = self.deferred_of(rig, rig.launch(f"again{index}", sys.executable, "-c", "pass"))
                    self.assertEqual((deferred["reason"], deferred["held"]), (reason, True))
                    self.assertIn(remedy, deferred["remedy"])
                    self.assertIn(display_host.REMEDY_HELD, deferred["remedy"])
                    self.hosts_gone(rig)
                self.assertEqual(len(rig.events("create")), 1)
                self.assertEqual(self.count(rig), 1)
                self.assertEqual(rig.events("reading")[1:], [], "a held refusal needs no reading")
                self.assertEqual(display_host.paths(rig.state)["uuid"].read_text().strip(), KNOWN_UUID)
                # A new boot clears the held refusal.
                new_boot = "00000000-0000-4000-8000-000000000009"
                after = rig.launch("new-boot", sys.executable, "-c", "pass",
                                   env={"TEST_BOOT": new_boot, "TEST_UUID": KNOWN_UUID, "TEST_DISPLAY_FAIL": ""})
                self.assertEqual(after.wait(), 0, after.text())
                record = rig.creations()
                self.assertEqual((record["boot"], len(record["creations"])), (new_boot, 1))
                self.assertNotIn("held_refusal", record)

    def test_held_refusal_is_not_taken_for_a_display_that_did_not_appear_in_time(self):
        rig = Rig(self, TEST_DISPLAY_FAIL="slow", TEST_HOST_DISPLAY_READY_TIMEOUT="0.5")
        deferred = self.deferred_of(rig, rig.launch("slow", sys.executable, "-c", "pass"))
        self.assertEqual(deferred["reason"], "the display did not appear in time")
        self.assertNotIn("held_refusal", rig.creations())
        self.hosts_gone(rig)
        run = rig.launch("next", sys.executable, "-c", "pass", env={"TEST_DISPLAY_FAIL": ""})
        self.assertEqual(run.wait(), 0, run.text())
        self.assertEqual((self.count(rig), len(rig.events("create"))), (2, 2))

    def hosts_gone(self, rig):
        """A refusing host answers leases for a short linger; a later lease is one that comes after it."""
        until(lambda: not any(alive(pid) for pid in rig.host_pids()), "the refusing host's exit", seconds=10)

    def stop_host(self, rig, pid):
        self.assertEqual(rig.stop().returncode, 0)
        until(lambda: not alive(pid), "the host's exit")

    def test_gate_values_1_a_lease_lowers_a_running_hosts_threshold_for_the_next_creation(self):
        self.assertEqual(display_host.READING_THRESHOLD, 1.39)
        loose = {"TEST_HOST_READING_THRESHOLD": "2.37"}
        rig = Rig(self)
        host = rig.host(env=loose)
        until(lambda: rig.status(), "the 2.37 host")
        self.assertEqual(rig.report()["threshold"], 2.37)
        lease = rig.launch("tight", sys.executable, "-c", "pass")
        self.assertEqual(lease.wait(), 0, lease.text())
        report = rig.report()
        self.assertEqual(report["threshold"], 1.39)
        self.assertEqual(report["threshold_from"]["source"], "a lease")
        self.stop_host(rig, host.pid)
        # The next creation, by a host of the 2.37 checkout asked by a lease of that checkout, at a reading of 1.5.
        run = rig.launch("next", sys.executable, "-c", "pass",
                         env={**loose, "TEST_LEASE_THRESHOLD": "2.37", "TEST_READING": "1.5"})
        deferred = self.deferred_of(rig, run)
        self.assertEqual((deferred["reason"], deferred["reading"], deferred["threshold"]),
                         ("ColorSync daemons overloaded", 1.5, 1.39))
        self.assertEqual(deferred["threshold_from"]["source"], "a lease")
        self.assertEqual((self.count(rig), len(rig.events("create"))), (1, 1))

    def test_gate_values_2_a_lease_lowers_a_running_hosts_budget_and_the_fourth_creation_is_refused(self):
        rig = Rig(self)
        rig.write_creations(2)
        host = rig.host()
        until(lambda: rig.status(), "the budget-5 host")
        self.assertEqual((rig.report()["budget"], self.count(rig)), (5, 3))
        lease = rig.launch("tight", sys.executable, "-c", "pass", env={"TEST_LEASE_BUDGET": "3"})
        self.assertEqual(lease.wait(), 0, lease.text())
        self.assertEqual(rig.report()["budget"], 3)
        self.stop_host(rig, host.pid)
        deferred = self.deferred_of(rig, rig.launch("fourth", sys.executable, "-c", "pass"))
        self.assertEqual((deferred["reason"], deferred["budget"], deferred["creations"]),
                         ("display creation budget spent", 3, 3))
        self.assertEqual(deferred["budget_from"]["source"], "a lease")
        self.assertEqual((self.count(rig), len(rig.events("create"))), (3, 1))

    def test_gate_values_3_and_4_a_looser_statement_changes_nothing_and_the_status_names_each_source(self):
        rig = Rig(self)
        idle = rig.report()
        self.assertEqual((idle["budget"], idle["threshold"]), (5, 1.39))
        self.assertEqual(idle["budget_from"], {"source": "this checkout's code"})
        self.assertEqual(idle["threshold_from"], {"source": "this checkout's code"})
        first = rig.launch("first", sys.executable, "-c", "pass")
        self.assertEqual(first.wait(), 0, first.text())
        saved = rig.creations()["gate"]
        for label, env in (("larger budget", {"TEST_LEASE_BUDGET": "50"}),
                           ("higher threshold", {"TEST_LEASE_THRESHOLD": "9.5"}),
                           ("both", {"TEST_LEASE_BUDGET": "50", "TEST_LEASE_THRESHOLD": "9.5"})):
            with self.subTest(statement=label):
                run = rig.launch(label.replace(" ", "-"), sys.executable, "-c", "pass", env=env)
                self.assertEqual(run.wait(), 0, run.text())
                report = rig.report()
                self.assertEqual((report["budget"], report["threshold"]), (5, 1.39))
                self.assertEqual(report["budget_from"]["source"], "the host's code")
                self.assertEqual(report["threshold_from"]["source"], "the host's code")
                self.assertEqual(rig.creations()["gate"], saved)
        # Stated values that are not numbers of the right kind change nothing either.
        host = display_host.Host(rig.state, None, "test")
        with mock.patch.object(display_host, "boot_id", return_value=FAKE_BOOT):
            for bad in ({"budget": True, "threshold": "0.1"}, {"budget": 2.5, "threshold": None}, {"budget": -1},
                        {"threshold": float("nan")}, {"threshold": -0.5}):
                host.tighten(bad)
                self.assertEqual(rig.creations()["gate"], saved, bad)
        lowered = rig.launch("lowered", sys.executable, "-c", "pass",
                             env={"TEST_LEASE_BUDGET": "4", "TEST_LEASE_THRESHOLD": "1.2"})
        self.assertEqual(lowered.wait(), 0, lowered.text())
        report = rig.report()
        self.assertEqual((report["budget"], report["threshold"]), (4, 1.2))
        for key in ("budget_from", "threshold_from"):
            self.assertEqual(report[key]["source"], "a lease")
            self.assertEqual(report[key]["checkout"], str(SCRIPTS_DIR.parent))
        self.assertEqual(lowered.row("ready")["budget"], 4)
        self.assertEqual(lowered.row("ready")["threshold"], 1.2)
        self.stop_host(rig, first.row("ready")["host_pid"])
        # With no host running, the boot's record still holds the lowered values (the status command reads
        # the real boot, so the faked boot's record is read here directly).
        idle = display_host.record_status(rig.state, FAKE_BOOT)
        self.assertEqual((idle["budget"], idle["threshold"]), (4, 1.2))
        self.assertEqual(idle["budget_from"]["source"], "a lease")

    def test_gate_values_equal_lease_survives_host_replacement_for_both_limits(self):
        for label, count, reason in (("load", 0, "ColorSync daemons overloaded"),
                                     ("budget", 2, "display creation budget spent")):
            with self.subTest(gate=label):
                rig = Rig(self, TEST_HOST_CREATION_BUDGET="3")
                rig.write_creations(count)
                first = rig.launch("equal", sys.executable, "-c", "pass", env={"TEST_LEASE_BUDGET": "3"})
                self.assertEqual(first.wait(), 0, first.text())
                self.assertEqual((rig.report()["budget"], rig.report()["threshold"]), (3, 1.39))
                gate = rig.creations()["gate"]
                self.assertEqual((gate["budget"]["value"], gate["threshold"]["value"]), (3, 1.39))
                self.stop_host(rig, first.row("ready")["host_pid"])
                loose = {"TEST_HOST_CREATION_BUDGET": "5", "TEST_HOST_READING_THRESHOLD": "2.37",
                         "TEST_LEASE_BUDGET": "5", "TEST_LEASE_THRESHOLD": "2.37", "TEST_READING": "1.5"}
                row = self.deferred_of(rig, rig.launch("successor", sys.executable, "-c", "pass", env=loose))
                self.assertEqual((row["reason"], row["budget"]), (reason, 3))
                if label == "load":
                    self.assertEqual((row["threshold"], row["reading"]), (1.39, 1.5))
                    self.assertEqual(row["threshold_from"]["source"], "a lease")
                else:
                    self.assertEqual(row["budget_from"]["source"], "a lease")
                self.assertEqual((self.count(rig), len(rig.events("create"))), (count + 1, 1))
                self.assertEqual(rig.creations()["gate"], gate)
                self.hosts_gone(rig)
                next_boot = rig.launch("new-boot", sys.executable, "-c", "pass", env={
                    **loose, "TEST_BOOT": "00000000-0000-4000-8000-000000000009"})
                self.assertEqual(next_boot.wait(), 0, next_boot.text())
                ready = next_boot.row("ready")
                self.assertEqual((ready["budget"], ready["threshold"], ready["creations"]), (5, 2.37, 1))

    def test_gate_values_no_grant_until_requested_gate_can_be_saved(self):
        loose = {"TEST_HOST_READING_THRESHOLD": "2.37"}
        tight = {"TEST_LEASE_BUDGET": "3"}
        for case in ("unreadable record", "unwritable record"):
            with self.subTest(case=case):
                rig = Rig(self)
                host = rig.host(env=loose)
                until(lambda: rig.status(), "the 2.37 host")
                self.assertEqual((rig.report()["budget"], rig.report()["threshold"]), (5, 2.37))
                path = display_host.paths(rig.state)["record"]
                before = path.read_text()
                partial = path.with_suffix(".json.partial")
                if case == "unreadable record":
                    path.write_text("{unreadable")
                    reason = "creation record unreadable"
                else:
                    partial.mkdir()
                    reason = "creation gate could not be saved"
                row = self.deferred_of(rig, rig.launch("refused", env=tight))
                self.assertEqual((row["reason"], row["file"], row["host_pid"]), (reason, str(path), host.pid))
                self.assertIn("error", row)
                self.assertEqual(len(rig.host_log("tighten_failed")), 1)
                self.assertEqual(rig.host_log("granted"), [])
                if case == "unreadable record":
                    path.write_text(before)
                else:
                    self.assertEqual(path.read_text(), before)
                    partial.rmdir()
                after = rig.launch("after-repair", sys.executable, "-c", "pass", env=tight)
                self.assertEqual(after.wait(), 0, after.text())
                self.assertEqual(after.row("ready")["host_pid"], host.pid)
                self.assertEqual((rig.report()["budget"], rig.report()["threshold"]), (3, 1.39))
                self.stop_host(rig, host.pid)
                successor = rig.launch("successor", sys.executable, "-c", "pass",
                                       env={**loose, "TEST_LEASE_THRESHOLD": "2.37", "TEST_READING": "1.5"})
                row = self.deferred_of(rig, successor)
                self.assertEqual((row["reason"], row["budget"], row["threshold"]),
                                 ("ColorSync daemons overloaded", 3, 1.39))
                self.assertEqual((self.count(rig), len(rig.events("create"))), (1, 1))

    def test_gate_values_5_the_audit_names_a_looser_or_unreadable_budget_or_threshold(self):
        self.assertEqual((display_host.CREATION_BUDGET, display_host.READING_THRESHOLD), (5, 1.39))
        source = (SCRIPTS_DIR / "display_host.py").read_text()
        variants = {"budget-50": ("CREATION_BUDGET = 5\n", "CREATION_BUDGET = 50\n", "larger"),
                    "threshold-2.37": ("READING_THRESHOLD = 1.39\n", "READING_THRESHOLD = 2.37\n", "higher"),
                    "budget-computed": ("CREATION_BUDGET = 5\n", "CREATION_BUDGET = 2 + 3\n", "not a literal number"),
                    "equal": (None, None, None),
                    "tighter": ("CREATION_BUDGET = 5\n", "CREATION_BUDGET = 3\n", None)}
        with tempfile.TemporaryDirectory(prefix="wp12-audit-") as directory:
            paths = {}
            for name, (old, new, _) in variants.items():
                checkout = Path(directory) / name
                shutil.copytree(SCRIPTS_DIR, checkout / "scripts", ignore=shutil.ignore_patterns("__pycache__"))
                if old is not None:
                    self.assertEqual(source.count(old), 1)
                    (checkout / "scripts/display_host.py").write_text(source.replace(old, new))
                paths[name] = checkout
            result = subprocess.run([sys.executable, str(SCRIPTS_DIR / "display_host.py"), "audit", "--only", "--json",
                                     *map(str, paths.values())], capture_output=True, text=True, timeout=120)
        self.assertEqual(result.returncode, 1, result.stderr)
        rows = {Path(row["path"]).name: row for row in map(json.loads, result.stdout.splitlines())}
        for name, (_, _, finding) in variants.items():
            with self.subTest(checkout=name):
                row = rows[name]
                if finding is None:
                    self.assertEqual((row["verdict"], row["findings"]), ("pass", []), row)
                else:
                    self.assertEqual(row["verdict"], "named", row)
                    self.assertTrue(any(finding in text for text in row["findings"]), row)
        self.assertIn("50, larger than this checkout's 5", " ".join(rows["budget-50"]["findings"]))
        self.assertIn("2.37, higher than this checkout's 1.39", " ".join(rows["threshold-2.37"]["findings"]))

    def test_gate_values_documented(self):
        text = (SCRIPTS_DIR.parent / "docs/CAPTURE.md").read_text()
        self.assertIn("tighten a running host", text)
        self.assertIn("the audit compares", text)


class VirtualDisplayPolicyTests(unittest.TestCase):
    """The lease's fixed policies, in process."""

    def test_the_grid_tiles_the_display_with_four_areas_of_a_former_lease_display(self):
        self.assertEqual(display_host.DISPLAY_POINTS, (3456, 2234))
        self.assertEqual(len(display_host.AREAS), 4)
        cells = set()
        for x, y, width, height in display_host.AREAS:
            self.assertEqual((width, height), (1728, 1117))
            self.assertTrue(0 <= x and x + width <= 3456 and 0 <= y and y + height <= 2234)
            cells.add((x, y))
        self.assertEqual(cells, {(0, 0), (1728, 0), (0, 1117), (1728, 1117)})

    def test_state_lives_per_user_outside_any_checkout(self):
        state = display_host.state_directory()
        self.assertTrue(state.is_relative_to(Path.home() / "Library"), state)
        self.assertFalse(state.is_relative_to(SCRIPTS_DIR.parent), state)
        self.assertLess(len(str(display_host.paths(state)["socket"]).encode()), 104)
        with mock.patch.object(display_host, "state_directory", return_value=state):
            self.assertEqual(background_launch.state_directory(), state)

    def test_the_host_needs_nothing_from_its_checkout_once_running(self):
        source = (SCRIPTS_DIR / "display_host.py").read_text()
        imported = set(re.findall(r"^\s*(?:import|from) (\w+)", source, re.MULTILINE))
        self.assertLessEqual(imported, set(sys.stdlib_module_names), imported - set(sys.stdlib_module_names))
        import inspect
        self.assertIn('"-I"', inspect.getsource(background_launch._host_command))
        started = inspect.getsource(background_launch._start_host)
        for setting in ("start_new_session=True", "stdout=subprocess.DEVNULL", "stderr=subprocess.DEVNULL"):
            self.assertIn(setting, started)
        self.assertIn("shutil.copy2(args.binary, binary)", source)

    def test_no_slot_lock_scale_or_per_run_display_remains(self):
        source = (SCRIPTS_DIR / "background_launch.py").read_text()
        for gone in ("thrum-virtual-display-slot", "_acquire_screen_sharing_lock", "uuid.uuid4", "hidpi"):
            self.assertNotIn(gone, source)
        with self.assertRaises(TypeError):
            with background_launch.virtual_display({"THRUM_BACKGROUND": "1"}, hidpi=False):
                pass

    def test_nested_and_attended_calls_never_reach_the_host(self):
        nested = {"THRUM_BACKGROUND": "1", "THRUM_DISPLAY": "Thrum Shared Display#area=3:0,1117,1728,1117",
                  background_launch.VIRTUAL_ID: "99"}
        with mock.patch.object(sys, "platform", "darwin"), \
             mock.patch.object(background_launch, "_compile_helper", side_effect=AssertionError("compiled")), \
             mock.patch.object(background_launch, "_acquire", side_effect=AssertionError("asked the host")):
            with background_launch.virtual_display(nested) as (child, meta):
                self.assertEqual(meta["display_id"], 99)
                self.assertEqual(meta["run_area"], 3)
                self.assertEqual(child["THRUM_DISPLAY"], nested["THRUM_DISPLAY"])
            with background_launch.virtual_display({"THRUM_BACKGROUND": "0"}) as (_, meta):
                self.assertEqual(meta, {})
        attended = background_launch.attended(nested)
        self.assertNotIn("THRUM_DISPLAY", attended)

    def test_a_selector_without_an_area_parses_as_a_plain_name(self):
        self.assertEqual(background_launch.parse_selector("Built-in Retina Display"), ("Built-in Retina Display", None))
        self.assertEqual(background_launch.parse_selector(None), (None, None))
        value = background_launch.selector("Thrum Shared Display", 4, [1728, 1117, 1728, 1117])
        self.assertEqual(value, "Thrum Shared Display#area=4:1728,1117,1728,1117")


class LeaseLifetimeTests(unittest.TestCase):
    """WP9: every lease ends, by its limit, the launching run, the helper's death or the command's own end."""

    def test_host_connection_stays_open_until_the_helper_accepts_the_grant(self):
        for accepted in (True, False):
            sender, receiver = socket.socketpair()
            connection, host = socket.socketpair()
            helper = mock.Mock()
            with self.subTest(accepted=accepted), sender, receiver, connection, host:
                def receipt():
                    self.assertGreaterEqual(connection.fileno(), 0)
                    _, fds, _, _ = socket.recv_fds(receiver, 4096, 1)
                    self.assertEqual(len(fds), 1)
                    os.close(fds[0])
                    return '{"result":"ready"}' if accepted else ""

                helper.stdout.readline.side_effect = receipt
                with mock.patch.object(background_launch.select, "select", return_value=([helper.stdout], [], [])):
                    if accepted:
                        self.assertEqual(background_launch._transfer_grant(sender, {}, connection, helper),
                                         {"result": "ready"})
                    else:
                        with self.assertRaisesRegex(RuntimeError, "failed after the grant"):
                            background_launch._transfer_grant(sender, {}, connection, helper)
                self.assertEqual(connection.fileno(), -1)

    def test_limit_default_carried_and_bounded_limits_refused_before_allocation(self):
        self.assertEqual(background_launch.DEFAULT_LIMIT, 30 * 60)
        self.assertEqual(background_launch.MAX_LIMIT,
                         30 * 60 if background_launch.SLEEP_ASSERTION else 2 * 60 * 60)
        rig = Rig(self)
        run = rig.launch("default")
        ready = run.ready()
        self.assertEqual(ready["limit_seconds"], 30 * 60)
        self.assertAlmostEqual(float(run.held()["env"][background_launch.DEADLINE]), time.time() + 30 * 60, delta=30)
        run.release()
        self.assertEqual(run.wait(), 0)
        for limit in (1, 4.5, background_launch.MAX_LIMIT):
            with self.subTest(limit=limit):
                bounded = rig.launch(f"limit{limit}", sys.executable, "-c", "pass", args=("--limit", str(limit)))
                self.assertEqual(bounded.wait(), 0, bounded.text())
                self.assertEqual(bounded.row("ready")["limit_seconds"], limit)
        for limit in (background_launch.MAX_LIMIT + 1, 2 * 60 * 60 + 1, 0, -5, float("inf"), float("nan")):
            with self.subTest(refused=limit):
                with mock.patch.object(sys, "platform", "darwin"), \
                     mock.patch.object(background_launch, "_compile_helper", side_effect=AssertionError("compiled")):
                    with self.assertRaises(ValueError):
                        with background_launch.virtual_display({"THRUM_BACKGROUND": "1"}, limit=limit):
                            self.fail("a refused limit entered the lease")
        stderr = io.StringIO()
        with mock.patch.object(sys, "argv", ["background_launch.py", "--limit", "0", "--", "true"]), \
             mock.patch.object(background_launch, "_compile_helper", side_effect=AssertionError("compiled")), \
             redirect_stderr(stderr), self.assertRaises(SystemExit) as refused:
            background_launch.main()
        self.assertEqual(refused.exception.code, 2)
        self.assertIn("lease limit", stderr.getvalue())

    def test_nested_call_allocates_nothing_and_keeps_outer_deadline(self):
        outer = {"THRUM_BACKGROUND": "1", "THRUM_DISPLAY": "Thrum Shared Display#area=1:0,0,1728,1117",
                 background_launch.VIRTUAL_ID: "77", background_launch.DEADLINE: "1000.000"}
        with mock.patch.object(sys, "platform", "darwin"), \
             mock.patch.object(background_launch, "_compile_helper", side_effect=AssertionError("compiled")):
            for limit in (None, 60, background_launch.MAX_LIMIT):
                with background_launch.virtual_display(outer, limit=limit) as (child, meta):
                    self.assertEqual(meta["display_id"], 77)
                    self.assertEqual(child[background_launch.DEADLINE], "1000.000")
            with self.assertRaises(ValueError):
                with background_launch.virtual_display(outer, limit=background_launch.MAX_LIMIT + 1):
                    pass

    def test_launcher_passes_its_ancestors_excluding_launchd(self):
        captured = []

        def popen(cmd, *args, **kwargs):
            captured.append(cmd)
            raise RuntimeError("stop after capturing the helper's command")

        with mock.patch.object(sys, "platform", "darwin"), mock.patch.object(os, "setpgid"), \
             mock.patch.object(background_launch, "_compile_helper", return_value=helper_binary()), \
             mock.patch.object(background_launch.subprocess, "Popen", side_effect=popen):
            with self.assertRaises(RuntimeError):
                with background_launch.virtual_display({"THRUM_BACKGROUND": "1"}):
                    pass
        command = captured[0]
        self.assertEqual(command[1], "lease")
        entries = [tuple(map(int, entry.split(":"))) for entry in command[5].split(",") if entry]
        expected = []
        pid = os.getppid()
        while pid > 1:
            expected.append(pid)
            pid = int(subprocess.check_output(["/bin/ps", "-o", "ppid=", "-p", str(pid)], encoding="utf-8",
                                              errors="replace"))
        self.assertEqual([pid for pid, _, _ in entries], expected)
        self.assertTrue(entries)
        self.assertNotIn(1, [pid for pid, _, _ in entries])
        for pid, sec, usec in entries:
            self.assertEqual(background_launch._process_info(pid)[1:], (sec, usec))
        # A root-owned process, such as a Terminal's login, is described too.
        self.assertIsNotNone(background_launch._process_info(1))

    def test_limit_ends_the_lease_stops_the_command_and_exits_nonzero(self):
        rig = Rig(self)
        run = rig.launch("hung", args=("--limit", "1"), hold_flags=("ignore-term",))
        record = run.held()
        started = time.monotonic()
        self.assertEqual(run.wait(), background_launch.LEASE_ENDED_EXIT, run.text())
        self.assertLess(time.monotonic() - started, 30)
        release = run.rows()[-1]
        self.assertEqual((release["result"], release["reason"], release["freed"]), ("released", "limit", True))
        self.assertIn("lease ended: limit", run.text())
        until(lambda: not alive(record["pid"]), "the hung command stopped")

    def test_the_launching_runs_end_ends_the_lease(self):
        rig = Rig(self)
        parent = ("import subprocess, sys\n"
                  "launcher = subprocess.Popen(sys.argv[2:], stderr=open(sys.argv[1], 'w'))\n"
                  "print(launcher.pid, flush=True)\n"
                  "import time; time.sleep(600)\n")
        log = rig.dir / "orphan.log"
        proc = subprocess.Popen([sys.executable, "-c", parent, str(log), sys.executable,  # noqa: SIM115
                                 str(rig.dir / "launcher_driver.py"), "--", sys.executable, str(rig.dir / "hold.py"),
                                 "orphan", str(rig.dir), "ignore-term"],
                                env=rig.env, stdout=subprocess.PIPE, text=True, start_new_session=True)
        rig.runs.append(Run(rig, "orphan-parent", proc, log))
        launcher = int(proc.stdout.readline())
        record = rig.record("orphan") or until(lambda: rig.record("orphan"), "the orphan's command")
        proc.kill()
        proc.wait(timeout=5)
        until(lambda: not alive(launcher), "the launcher's end", seconds=30)
        until(lambda: not alive(record["pid"]), "the command stopped")
        rows = Run(rig, "orphan", None, log).rows()
        self.assertEqual((rows[-1]["result"], rows[-1]["reason"]), ("released", "run_gone"), rows)
        self.assertIn("lease ended: run_gone", log.read_text())

    def test_ordinary_end_returns_command_status_and_names_no_forced_end(self):
        rig = Rig(self)
        run = rig.launch("ordinary", env={"TEST_EXIT": "7"})
        run.held()
        run.release()
        self.assertEqual(run.wait(), 7, run.text())
        release = run.rows()[-1]
        self.assertEqual((release["result"], release["reason"], release["freed"]), ("released", "launcher", True))
        self.assertNotIn("lease ended", run.text())

    def test_helper_death_stops_command_and_exits_nonzero(self):
        rig = Rig(self)
        run = rig.launch("orphaned-helper", hold_flags=("ignore-term",))
        ready = run.ready()
        record = run.held()
        os.kill(ready["helper_pid"], signal.SIGKILL)
        self.assertNotEqual(run.wait(), 0, run.text())
        until(lambda: not alive(record["pid"]), "the command stopped")
        self.assertIn("helper_gone", run.text())


class LeaseCallerTests(unittest.TestCase):
    """WP9: every script that leases a display is classified in the lease-site record."""

    RECORD = SCRIPTS_DIR.parent / "tests/fixtures/platform-runtime-mac/lease-sites.json"
    OWN = {"background_launch.py", "check_background_windows.py", "test_background_launch.py"}
    # The thirteen lease sites the WP9 design names, by script and call.
    DESIGN_SITES = [
        ("scripts/apple_presentation.py", "native_entry"), ("scripts/game_sdk_proof.py", "native_entry"),
        ("scripts/game_ui.py", "native_entry"), ("scripts/game_ui.py", "native_entry"),
        ("scripts/mesh_stage_proof.py", "virtual_display"), ("scripts/ray_tracing_proof.py", "virtual_display"),
        ("scripts/sdk_crowd_match.py", "native_entry"), ("scripts/sdk_mcp.py", "native_entry"),
        ("scripts/sdk_outside_game.py", "native_entry"), ("scripts/sdk_publish_ready.py", "native_entry"),
        ("scripts/sdk_tools_page.py", "native_entry"), ("scripts/session_match.py", "native_entry"),
        ("scripts/showcase_frames.py", "virtual_display"),
    ]
    NEEDS = {"window", "presentation", "cadence", "screen recording"}

    # Calls that lease a display: the two entry points and the repository's wrappers of them.
    LEASE_CALLS = {"native_entry", "virtual_display", "leased"}

    @staticmethod
    def _scripts():
        import ast
        for path in sorted(SCRIPTS_DIR.rglob("*.py")):
            if path.name not in LeaseCallerTests.OWN:
                yield path.relative_to(SCRIPTS_DIR.parent).as_posix(), ast.parse(path.read_text(), filename=str(path))

    @staticmethod
    def _name(call):
        import ast
        func = call.func
        return func.id if isinstance(func, ast.Name) else getattr(func, "attr", None)

    @staticmethod
    def lease_calls():
        """(script, enclosing function, call, occurrence) for each lease call under scripts/."""
        import ast
        calls = []
        for script, tree in LeaseCallerTests._scripts():
            seen = {}

            def visit(node, scope):
                for child in ast.iter_child_nodes(node):
                    inner = scope
                    if isinstance(child, (ast.FunctionDef, ast.AsyncFunctionDef)):
                        inner = f"{scope}.{child.name}" if scope else child.name
                    if isinstance(child, ast.Call) and LeaseCallerTests._name(child) in LeaseCallerTests.LEASE_CALLS:
                        key = (script, scope or "<module>", LeaseCallerTests._name(child))
                        seen[key] = seen.get(key, 0) + 1
                        calls.append((*key, seen[key]))
                    visit(child, inner)

            visit(tree, "")
        return calls

    def test_lease_wrappers_are_followed(self):
        """A new context manager that wraps a lease must join LEASE_CALLS, so its callers are classified."""
        import ast
        for script, tree in self._scripts():
            for node in ast.walk(tree):
                if not isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
                    continue
                decorated = any(getattr(d, "id", getattr(d, "attr", None)) == "contextmanager"
                                for d in node.decorator_list)
                wraps = any(isinstance(call, ast.Call) and self._name(call) in self.LEASE_CALLS
                            for call in ast.walk(node))
                with self.subTest(function=(script, node.name)):
                    if decorated and wraps:
                        self.assertIn(node.name, self.LEASE_CALLS)

    def record(self):
        return json.loads(self.RECORD.read_text())["sites"]

    def test_every_lease_call_is_recorded_as_keeping_its_lease(self):
        kept = {(row["script"], row["function"], row["call"], row["occurrence"])
                for row in self.record() if row["outcome"] == "keeps_lease"}
        unlisted = [call for call in self.lease_calls() if call not in kept]
        self.assertEqual(unlisted, [], "classify each new lease site in " + str(self.RECORD))

    def test_record_lists_no_site_that_no_longer_exists(self):
        calls = set(self.lease_calls())
        for row in self.record():
            with self.subTest(row=(row["script"], row["function"])):
                self.assertTrue((SCRIPTS_DIR.parent / row["script"]).is_file())
                site = (row["script"], row["function"], row["call"], row["occurrence"])
                if row["outcome"] == "keeps_lease":
                    self.assertIn(site, calls, "the record lists a lease site that no longer exists")
                else:
                    self.assertNotIn(site, calls, "a site recorded off-screen still leases")

    def test_record_covers_the_design_sites_with_reasons(self):
        rows = self.record()
        # A narrowed site may now lease through a wrapper, so match the design's sites by script.
        listed = [row["script"] for row in rows]
        for script, _call in self.DESIGN_SITES:
            self.assertIn(script, listed)
        self.assertEqual(listed.count("scripts/game_ui.py"), 2)
        self.assertGreaterEqual(len(rows), len(self.DESIGN_SITES))
        for row in rows:
            with self.subTest(row=(row["script"], row["function"])):
                self.assertIn(row["outcome"], ("keeps_lease", "off_screen"))
                self.assertTrue(row["asserts"].strip())
                if row["outcome"] == "keeps_lease":
                    self.assertTrue(row["needs"] and set(row["needs"]) <= self.NEEDS, row)

    # A fake tool that, like `thrum run`, runs cargo from its compiler's folder, builds the game, then opens
    # its "window" (a file). The fake cargo compiles the game unless FAKE_FRESH says it is up to date.
    FAKE_TOOL = """
import os, pathlib, subprocess, sys
env = dict(os.environ, PATH=os.path.dirname(os.environ["RUSTC"]) + os.pathsep + os.environ["PATH"])
for args in (["check", "--message-format=json"], ["build", "--bin", "game", "--message-format=json"]):
    if subprocess.run(["cargo", *args], env=env, stdout=subprocess.DEVNULL).returncode:
        sys.exit("build failed")
pathlib.Path(sys.argv[1]).write_text("window")
if len(sys.argv) > 2:  # an edit: the tool rebuilds the game while its window runs
    env["FAKE_FRESH"] = "0"
    sys.exit(subprocess.run(["cargo", "build", "--bin", "game", "--message-format=json"], env=env,
                            stdout=subprocess.DEVNULL).returncode)
"""
    FAKE_CARGO = """#!/usr/bin/env python3
import json, os
fresh = os.environ.get("FAKE_FRESH") == "1"
for name in ("dep", "game"):
    print(json.dumps({"reason": "compiler-artifact", "target": {"name": name}, "fresh": fresh}), flush=True)
"""

    def _lease_build_rig(self, tmp):
        tmp = Path(tmp)
        toolchain = tmp / "toolchain"
        toolchain.mkdir()
        child_shim = Path(__file__).with_name("child_fixture_exec.sh").resolve()
        for name in ("rustc", "cargo"):
            (toolchain / name).symlink_to(child_shim)
            (toolchain / f"{name}.body").write_text(self.FAKE_CARGO)
        env = dict(os.environ, THRUM_LEASE_BUILD_RUSTC=str(toolchain / "rustc"), FAKE_FRESH="0")
        return tmp, env, [sys.executable, "-c", self.FAKE_TOOL]

    def test_switching_to_a_lease_keeps_cargos_compiler_input(self):
        import lease_build
        with tempfile.TemporaryDirectory() as tmp:
            tmp, env, _ = self._lease_build_rig(tmp)
            compiler = env[lease_build.REAL_RUSTC]
            cargo = Path(compiler).with_name("cargo.body")
            cargo.write_text('#!/usr/bin/env python3\nimport os\nprint(os.environ["RUSTC"])\n')
            log = tmp / "builds.jsonl"
            for mode in ("prebuild", "lease"):
                client = lease_build.shim_env(env, mode, log)
                self.assertNotEqual(client["RUSTC"], compiler)
                # The tool resolves Cargo beside its compiler. Both a monitored
                # build and the isolated rules lint must see the real compiler.
                shim = Path(client["RUSTC"]).with_name("cargo")
                for sub in ("build", "clippy"):
                    observed = subprocess.check_output([shim, sub], env=client, text=True)
                    self.assertEqual(observed.strip(), compiler)
                selected = dict(client, RUSTC=str(tmp / "other-compiler"))
                observed = subprocess.check_output([shim, "check"], env=selected, text=True)
                self.assertEqual(observed.strip(), selected["RUSTC"])
            self.assertEqual([row["subcommand"] for row in lease_build.rows(log)], ["build", "check"] * 2)

    def test_prebuild_stops_the_tool_after_its_build_and_the_guard_refuses_a_build_in_a_lease(self):
        import lease_build
        with tempfile.TemporaryDirectory() as tmp:
            tmp, env, tool = self._lease_build_rig(tmp)
            log = tmp / "builds.jsonl"
            # Without a prebuild, the leased run's first build compiles: refused before any window opens.
            window = tmp / "window-unbuilt"
            refused = subprocess.run([*tool, window], env=lease_build.guard(env, log), capture_output=True,
                                     text=True)
            self.assertNotEqual(refused.returncode, 0)
            self.assertFalse(window.exists())
            row = lease_build.rows(log)[-1]
            self.assertEqual((row["event"], row["mode"], row["first"]), ("refused", "lease", True))
            with self.assertRaises(AssertionError):
                lease_build.check_lease(log)
            log.unlink()
            # The prebuild runs the same command, stops it once the game is built, and opens nothing.
            window = tmp / "window-prebuild"
            built = lease_build.prebuild([*tool, window], tmp, env, log)
            self.assertEqual(built["event"], "prebuilt")
            self.assertIn("--bin", built["args"])
            self.assertFalse(window.exists(), "the prebuild opened the window")
            # Now fresh: the leased run builds nothing, opens its window, and a rebuild after an edit
            # inside the window is recorded, not refused.
            window = tmp / "window-leased"
            leased = subprocess.run([*tool, window, "edit"], env=lease_build.guard(dict(env, FAKE_FRESH="1"), log),
                                    capture_output=True, text=True)
            self.assertEqual(leased.returncode, 0, leased.stderr)
            self.assertTrue(window.exists())
            summary = lease_build.check_lease(log)
            self.assertEqual([row["subcommand"] for row in summary["first_builds_in_lease"]], ["check", "build"])
            self.assertEqual([row["compiled"] for row in summary["rebuilds_in_lease"]], [["dep", "game"]])

    def test_two_part_prebuild_waits_for_the_rules_result_only_when_agreed(self):
        import lease_build
        with tempfile.TemporaryDirectory() as tmp:
            tmp, env, tool = self._lease_build_rig(tmp)
            log = tmp / "joined.jsonl"
            proof = tmp / "checked"
            tool[-1] = """
import os, pathlib, subprocess, sys
key = "THRUM_LEASE_BUILD_JOIN"
assert os.environ[key] == "offer"
ack = str(os.getpid()) if sys.argv[2] != "other" else str(os.getppid())
cmd = [pathlib.Path(os.environ["RUSTC"]).with_name("cargo"), "build", "--lib",
       "--target-dir", "target/thrum-mac-reload", "--message-format=json"]
subprocess.run(cmd, check=True, env=dict(os.environ, **{key: ack}))
if sys.argv[2] == "fail":
    sys.exit("rules failed after the library build")
pathlib.Path(sys.argv[1]).touch()
"""
            with self.assertRaisesRegex(RuntimeError, "rules failed after the library build"):
                lease_build.prebuild([*tool, proof, "fail"], tmp, env, log)
            self.assertFalse(proof.exists())
            fallback = lease_build.prebuild([*tool, proof, "other"], tmp, env, log)
            self.assertFalse(fallback.get("joined"))
            self.assertFalse(proof.exists())
            joined = lease_build.prebuild([*tool, proof, "ok"], tmp, env, log)
            self.assertTrue(joined["joined"])
            self.assertTrue(proof.exists())
            self.assertNotIn(lease_build.JOIN, lease_build.guard(dict(env, THRUM_LEASE_BUILD_JOIN="offer"), log))

    def test_two_part_game_prebuild_stops_at_the_game_library_only(self):
        import lease_build
        with tempfile.TemporaryDirectory() as tmp:
            tmp, env, tool = self._lease_build_rig(tmp)
            log = tmp / "library.jsonl"
            tool[-1] = self.FAKE_TOOL.replace('"--bin", "game"', '"--lib", "--target-dir", "target/thrum-mac-reload"')
            window = tmp / "window"
            built = lease_build.prebuild([*tool, window], tmp, env, log)
            self.assertIn("--lib", built["args"])
            self.assertFalse(window.exists(), "a prebuild opened the two-part host")
            self.assertFalse(lease_build._game_build(dict(built, rc=1)))
            for other in (["build", "--lib"], ["build", "--lib", "--target-dir", "target/probe"]):
                self.assertFalse(lease_build._game_build(dict(built, args=other)))
            refused = subprocess.run([*tool, window], env=lease_build.guard(env, log), capture_output=True)
            self.assertNotEqual(refused.returncode, 0)
            self.assertFalse(window.exists())
            log.unlink()
            result = subprocess.run([*tool, window, "edit"], env=lease_build.guard(dict(env, FAKE_FRESH="1"), log),
                                    capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue(window.exists())
            summary = lease_build.check_lease(log)
            self.assertEqual([row["compiled"] for row in summary["rebuilds_in_lease"]], [["dep", "game"]])

    def test_guard_reads_cargo_text_output(self):
        import lease_build
        with tempfile.TemporaryDirectory() as tmp:
            tmp, env, _ = self._lease_build_rig(tmp)
            (tmp / "toolchain/cargo.body").write_text("#!/bin/sh\necho '   Compiling game v0.1.0' >&2\n")
            log = tmp / "builds.jsonl"
            result = subprocess.run(["cargo", "run", "-p", "game"], env=lease_build.guard(env, log),
                                    capture_output=True, text=True)
            self.assertEqual(result.returncode, lease_build.REFUSED_EXIT)
            self.assertEqual(lease_build.rows(log)[-1]["compiled"], ["game"])

    @staticmethod
    def _runs_tool(tree):
        """Whether a script starts the SDK tool's `run` or `mcp`, which build the game before its window."""
        import ast
        for node in ast.walk(tree):
            if isinstance(node, ast.List) and len(node.elts) >= 2:
                first, second = node.elts[:2]
                if (isinstance(first, ast.Name) and first.id == "tool" and isinstance(second, ast.Constant)
                        and second.value in ("run", "mcp")):
                    return True
        return False

    def test_no_kept_site_builds_inside_its_lease(self):
        trees = dict(self._scripts())
        for row in self.record():
            if row["outcome"] != "keeps_lease":
                continue
            with self.subTest(row=(row["script"], row["function"], row["occurrence"])):
                self.assertIn(row["in_lease"], ("nothing built", "guarded"), row)
                self.assertTrue(row["before_lease"].strip())
                text = " ".join([row["before_lease"], row.get("rebuilds", "")]).lower()
                for residual in ("residual", "stays inside", "stay inside", "compiles the game"):
                    self.assertNotIn(residual, text)
                source = (SCRIPTS_DIR.parent / row["script"]).read_text()
                if self._runs_tool(trees[row["script"]]):
                    self.assertEqual(row["in_lease"], "guarded", "a site that starts the SDK tool in its lease "
                                     "prebuilds and guards it")
                if row["in_lease"] == "guarded":
                    # Directly, or through sdk_outside_game.leased, which prebuilds and guards.
                    through_leased = "leased(" in source and "builds=" in source
                    self.assertTrue("lease_build.prebuild(" in source or through_leased, row)
                    self.assertTrue("lease_build.guard(" in source or through_leased, row)
                if row["function"] == "leased":
                    self.assertIn("lease_build.prebuild(", source)
                    self.assertIn("lease_build.guard(", source)

    def test_ad_hoc_rule_is_documented(self):
        root = SCRIPTS_DIR.parent
        for doc in ("docs/CAPTURE.md", "AGENTS.md"):
            with self.subTest(doc=doc):
                text = " ".join((root / doc).read_text().split())
                self.assertIn("does not test its window runs off-screen", text)
                self.assertIn("background_launch.py", text)


class SleepAssertionTests(unittest.TestCase):
    """WP9: the helper holds the display-sleep assertion only if the recorded measurement needs it."""

    RECORD = SCRIPTS_DIR.parent / "tests/fixtures/platform-runtime-mac/lease-sleep-measurement.json"

    def decision(self):
        record = json.loads(self.RECORD.read_text())
        arms = {arm["arm"]: arm for arm in record["arms"]}
        self.assertEqual(set(arms), {"control", "asleep_before", "asleep_during"})
        control = arms["control"]
        self.assertTrue(control["assertion"])
        for name, arm in arms.items():
            with self.subTest(arm=name):
                samples = arm["panel_samples"]
                self.assertGreaterEqual(arm["interval_s"], 10)
                self.assertGreaterEqual(samples[-1]["t"] - samples[0]["t"], 10 - 0.5)
                for key in ("submissions", "display_link_callbacks", "capture_produced"):
                    self.assertIn(key, arm)
        drop = all(
            not arms[name]["assertion"]
            and all(sample["asleep"] for sample in arms[name]["panel_samples"])
            and arms[name]["submissions"] >= 0.9 * control["submissions"]
            and arms[name]["capture_produced"]
            for name in ("asleep_before", "asleep_during"))
        self.assertEqual(record["decision"], "drop" if drop else "keep")
        return drop

    def test_helper_and_launcher_follow_the_recorded_decision(self):
        drop = self.decision()
        self.assertEqual(background_launch.SLEEP_ASSERTION, not drop)
        self.assertEqual(background_launch.MAX_LIMIT,
                         2 * 60 * 60 if drop else background_launch.DEFAULT_LIMIT)
        with tempfile.TemporaryDirectory() as tmp:
            binary = background_launch._compile_helper(tmp)
            policy = json.loads(subprocess.check_output([binary, "policy"], text=True))
        self.assertEqual(policy["sleep_assertion"], not drop)
        source = (SCRIPTS_DIR / "virtual_display.m").read_text()
        self.assertIn('@"sleep_assertion": @(kHoldsSleepAssertion)', source)
        if drop:
            self.assertNotIn("IOPMAssertion", source)
            self.assertNotIn("IOKit", source)


class CoveredWindowTests(unittest.TestCase):
    """WP18: the record of a game window behind the owner's windows, and the design's rule over it."""

    RECORD = SCRIPTS_DIR.parent / covered_window.RECORD

    @staticmethod
    def game(refresh=120, scale=2, **changes):
        figures = {"refresh_hz": refresh, "callbacks_per_s": refresh, "presented_per_s": refresh,
                   "one_period_share": 0.95,
                   "surface": {"point_extent": [640 / scale, 360 / scale], "pixel_extent": [640, 360], "scale": scale,
                               "asked_point_extent": [640 / scale, 360 / scale], "asked_pixel_extent": [640, 360],
                               "asked_scale": scale, "window_pixel_size": [640, 424]},
                   "captures": [{"produced": True, "width": 640, "height": 424, "blank": False, "digest": "a", "t": 0},
                                {"produced": True, "width": 640, "height": 424, "blank": False, "digest": "b", "t": 2}]}
        figures.update(changes)
        return figures

    def made_up_set(self, control=None, built_in=None):
        built_in = built_in or {}
        arms = [{"arm": "control", "games": [control or self.game(refresh=60)]}]
        for name in covered_window.BUILT_IN_ARMS:
            count = 2 if name == "two" else 1
            arms.append({"arm": name, "games": [built_in.get((name, index), self.game()) for index in range(count)]})
        return {"arms": arms}

    def below(self, bound):
        game = self.game()
        if bound == "cadence":
            game["presented_per_s"] = 0.89 * 120
        elif bound == "pacing":
            game["one_period_share"] = 0.89 * 0.95
        elif bound == "surface":
            game["surface"] = dict(game["surface"], pixel_extent=[639, 360])
        else:
            game["captures"] = [game["captures"][0], dict(game["captures"][1], digest="a")]
        return game

    def test_covered_window_rule_on_made_up_figures(self):
        # (1) Every game in the three built-in arms right gives `behind`.
        self.assertEqual(covered_window.decide([self.made_up_set()]), "behind")
        # (2) One game below one bound, for each bound in turn, gives `keep`.
        for bound in ("cadence", "pacing", "surface", "recording"):
            for where in (("covered", 0), ("behind", 0), ("two", 1)):
                with self.subTest(bound=bound, where=where):
                    taken = self.made_up_set(built_in={where: self.below(bound)})
                    self.assertFalse(covered_window.judge_set(taken["arms"])["void"])
                    self.assertEqual(covered_window.decide([taken]), "keep")
        # (3) A control that is not right makes its set void, and the next set decides.
        for bound in ("cadence", "surface", "recording"):
            with self.subTest(void_by=bound):
                control = self.below(bound)
                control["refresh_hz"] = 120
                void = self.made_up_set(control=control)
                self.assertTrue(covered_window.judge_set(void["arms"])["void"])
                self.assertEqual(covered_window.decide([void, self.made_up_set()]), "behind")
                kept = self.made_up_set(built_in={("covered", 0): self.below("cadence")})
                self.assertEqual(covered_window.decide([void, kept]), "keep")
        # A control below only the pacing bound does not void its set.
        self.assertFalse(covered_window.judge_set(self.made_up_set(control=self.below("pacing"))["arms"])["void"])
        # (4) Three void sets give `keep`.
        void = self.made_up_set(control=self.game(refresh=60, presented_per_s=10))
        self.assertEqual(covered_window.decide([void, void, void]), "keep")

    def test_covered_window_record_holds_every_arm_and_figure(self):
        record = json.loads(self.RECORD.read_text())
        self.assertEqual(covered_window.missing(record), [])
        self.assertEqual(record["rule"], covered_window.RULE)
        self.assertEqual(record["not_measured"], covered_window.NOT_MEASURED)
        self.assertTrue(record["built_in_screen"]["builtin"] and record["built_in_screen"]["main"])
        for taken in record["sets"]:
            for arm in taken["arms"]:
                with self.subTest(set=taken["set"], arm=arm["arm"]):
                    self.assertTrue(arm["panel_samples"] and arm["load_samples"])
                    self.assertFalse(any(row["builtin_asleep"] for row in arm["panel_samples"]))
                    self.assertEqual(arm["activations_of_measurement"], [])
                    for game in arm["games"]:
                        builtin = game["display"]["builtin"]
                        self.assertEqual(builtin, arm["arm"] != "control")
                        self.assertGreaterEqual(game["interval_s"], covered_window.MIN_INTERVAL_S - 1)

    def test_covered_window_outcome_follows_the_rule(self):
        record = json.loads(self.RECORD.read_text())
        self.assertIn(record["outcome"], ("behind", "keep"))
        self.assertEqual(record["outcome"], covered_window.decide(record["sets"]))
        for number, taken in enumerate(record["sets"], 1):
            judged = covered_window.judge_set(taken["arms"])
            self.assertEqual(taken["void"], judged["void"])
            # Sets stop at the first that is not void.
            self.assertEqual(judged["void"], number < len(record["sets"]))
        text = " ".join((SCRIPTS_DIR.parent / "docs/CAPTURE.md").read_text().split())
        self.assertIn(covered_window.RECORD, text)
        self.assertIn(f"outcome is `{record['outcome']}`", text)


BUILTIN = {"id": 1, "rect": [0, 0, 1728, 1117], "shared": False, "main": True, "mirrors": 0, "builtin": True}
SHARED_AT = lambda x, y: {"id": FAKE_ID, "rect": [x, y, 3456, 2234], "shared": True, "main": False, "mirrors": 0,
                          "builtin": False}
# The owner's arrangements the guard covers, each with the shared display where macOS put it: sharing an edge.
GUARD_CONFIGS = {
    "built-in screen alone": ([BUILTIN], (1728, 0)),
    "external display to the right": ([BUILTIN, {"id": 2, "rect": [1728, 0, 2560, 1440], "shared": False,
                                                 "main": False, "mirrors": 0, "builtin": False}], (4288, 0)),
    "external display above": ([BUILTIN, {"id": 2, "rect": [-416, -1440, 2560, 1440], "shared": False,
                                          "main": False, "mirrors": 0, "builtin": False}], (1728, 0)),
    "Screen Sharing Virtual Display only": ([{"id": 3, "rect": [0, 0, 1920, 1080], "shared": False, "main": True,
                                              "mirrors": 0, "builtin": False}], (1920, 0)),
}
LEASED_ENV = {"THRUM_VIRTUAL_DISPLAY_ID": str(FAKE_ID), "THRUM_DISPLAY": "Thrum Shared Display#area=1:0,0,1728,1117"}


class PointerGuardTests(unittest.TestCase):
    """WP19: the pointer guard, with the display list, window list, pointer and clock faked in a state folder of
    the test's own, so no test moves a real display or the real pointer."""

    def world(self, owners, shared_at, **extra):
        state = Path(tempfile.mkdtemp(prefix="wp19-", dir="/tmp")) / "pointer-guard"
        state.mkdir()
        self.addCleanup(shutil.rmtree, state.parent, True)
        world = {"displays": [dict(row, rect=list(row["rect"])) for row in owners] + [SHARED_AT(*shared_at)],
                 "pointer": [100, 100], "buttons": 0, "windows": [], "environments": {},
                 # As on the real system: a process that configured a display stops seeing later moves.
                 "configure_freezes": True, **extra}
        pointer_guard.paths(state)["world"].write_text(json.dumps(world))
        system = pointer_guard.system_for(state)
        self.assertIsInstance(system, pointer_guard.FileWorld)
        return state, system

    def edit(self, state, **changes):
        path = pointer_guard.paths(state)["world"]
        world = json.loads(path.read_text())
        world.update(changes)
        path.write_text(json.dumps(world))

    def guard(self, system, state):
        clock = [1000.0]
        return pointer_guard.Guard(system, state, clock=lambda: clock[0]), clock

    def run_for(self, guard, clock, seconds):
        end = clock[0] + seconds
        while clock[0] < end:
            if not guard.step():
                return False
            clock[0] += pointer_guard.POINTER_POLL
        return True

    def events(self, state, kind):
        path = pointer_guard.paths(state)["events"]
        rows = [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []
        return [row for row in rows if row["event"] == kind]

    def owners_and_shared(self, system):
        shared, owners, _ = pointer_guard.split(system.displays())
        return shared, owners

    def place(self, config):
        owners, at = GUARD_CONFIGS[config]
        state, system = self.world(owners, at)
        guard, clock = self.guard(system, state)
        self.run_for(guard, clock, 2)
        return state, system, guard, clock

    def assert_corner(self, system, owners_before):
        shared, owners = self.owners_and_shared(system)
        rects = [row["rect"] for row in owners]
        self.assertEqual(pointer_guard.arrangement(shared["rect"], rects)["touch"], "corner", (shared, rects))
        self.assertEqual([(row["id"], row["rect"], row["main"], row["mirrors"]) for row in owners],
                         [(row["id"], list(row["rect"]), row["main"], row["mirrors"]) for row in owners_before])
        return shared, owners

    def test_pointer_guard_1_places_the_shared_display_at_one_corner_moving_no_owner_display(self):
        for config, (owners, _) in GUARD_CONFIGS.items():
            with self.subTest(config=config):
                state, system, guard, _ = self.place(config)
                shared, _ = self.assert_corner(system, owners)
                places = self.events(state, "place")
                self.assertEqual(len(places), 1, places)
                self.assertEqual(places[0]["display"], FAKE_ID)
                self.assertEqual(guard.report["placement"]["shared_edge_points"], 0)
                self.assertIsNone(guard.report["refusal"])

    def test_pointer_guard_2_waits_while_a_run_window_is_on_the_shared_display(self):
        owners, at = GUARD_CONFIGS["built-in screen alone"]
        game = {"pid": 501, "layer": 0, "rect": [1800, 50, 640, 360]}
        finder = {"pid": 502, "layer": 0, "rect": [1779, 81, 920, 602]}
        menu = {"pid": 503, "layer": 24, "rect": [1728, 0, 3456, 30]}
        state, system = self.world(owners, at, windows=[game, finder, menu],
                                   environments={"501": LEASED_ENV, "502": {}, "503": {}})
        guard, clock = self.guard(system, state)
        self.run_for(guard, clock, 30)
        self.assertEqual(self.events(state, "place"), [])
        self.assertEqual(guard.report["waiting_for"], [501])
        self.assertEqual(system.displays()[-1]["rect"][:2], list(at))
        # An owner's window and the menu bar do not hold the display; the run's window going lets it move.
        self.edit(state, windows=[finder, menu])
        self.run_for(guard, clock, 6)
        self.assertEqual(len(self.events(state, "place")), 1)
        self.assert_corner(system, owners)
        self.assertEqual(guard.report["waiting_for"], [])
        # A window whose owner's environment cannot be read is treated as a run's.
        self.assertTrue(pointer_guard.run_window(game, lambda pid: None))

    def test_pointer_guard_3_places_again_after_a_reconfiguration_shares_an_edge(self):
        state, system, guard, clock = self.place("built-in screen alone")
        world = json.loads(pointer_guard.paths(state)["world"].read_text())
        external = {"id": 2, "rect": [1728, 0, 2560, 1440], "shared": False, "main": False, "mirrors": 0,
                    "builtin": False}
        world["displays"].insert(1, external)  # Plugged in: it now overlaps and shares edges with the shared display.
        world["displays"][-1]["rect"][:2] = [4288, 0]
        pointer_guard.paths(state)["world"].write_text(json.dumps(world))
        self.run_for(guard, clock, 6)
        self.assertEqual(len(self.events(state, "place")), 2)
        self.assert_corner(system, [BUILTIN, external])

    def test_pointer_guard_3_keeps_seeing_reconfigurations_after_its_own_placements(self):
        """The guard places the display; other processes move it to an edge, again and again; each time the guard
        places it again, and a pointer on the moved display comes back. The faked world freezes the display list of
        any process that configured a display, as CoreGraphics does, so a guard placing in its own process fails."""
        state, system, guard, clock = self.place("built-in screen alone")
        self.assertEqual(len(guard.report["placed"]), 1)
        self.assertEqual(system.frozen, None, "the guard's own process configured a display")
        for number, edge in enumerate(((1728, 0), (0, 1117), (-3456, 0), (1728, 0)), start=2):
            with self.subTest(edge=edge):
                world = json.loads(pointer_guard.paths(state)["world"].read_text())
                world["displays"][-1]["rect"][:2] = list(edge)
                world["pointer"] = [edge[0] + 864, edge[1] + 100] if edge[1] == 1117 else [edge[0] + 100, 500]
                # A run's window holds the display where it was moved, so the pointer's return is seen there.
                world["windows"] = [{"pid": 501, "layer": 0, "rect": [edge[0] + 32, edge[1] + 32, 640, 360]}]
                world["environments"] = {"501": LEASED_ENV}
                pointer_guard.paths(state)["world"].write_text(json.dumps(world))
                self.run_for(guard, clock, 1.0)
                self.assertTrue(pointer_guard.inside(system.pointer(), BUILTIN["rect"]), system.pointer())
                self.assertEqual(guard.report["placement"]["touch"], "edge")
                self.edit(state, windows=[])
                self.run_for(guard, clock, 6)
                self.assertEqual(len(self.events(state, "place")), number)
                self.assertEqual(len(guard.report["placed"]), number)
                self.assert_corner(system, [BUILTIN])
                self.assertEqual(guard.report["placement"]["touch"], "corner")
        # Every placement ran in a child, never in the guard's process.
        self.assertNotIn(os.getpid(), {row["pid"] for row in self.events(state, "place")})

    def test_pointer_guard_3_places_again_after_its_checkout_is_removed(self):
        """Builder and reviewer worktrees are removed while a guard they started runs on: the guard still places
        the display again after a reconfiguration, and still returns the pointer."""
        owners, at = GUARD_CONFIGS["built-in screen alone"]
        state, system = self.world(owners, at)
        checkout = state.parent / "checkout"
        (checkout / "scripts").mkdir(parents=True)
        shutil.copy2(SCRIPTS_DIR / "pointer_guard.py", checkout / "scripts/pointer_guard.py")
        # Started from inside the checkout, as a lease run there starts it.
        guard = subprocess.Popen([sys.executable, "-I", str(checkout / "scripts/pointer_guard.py"), "run", "--state",
                                  str(state)], cwd=checkout, stdin=subprocess.DEVNULL, start_new_session=True)
        self.addCleanup(lambda: guard.poll() is None and guard.kill())
        def placed(number):
            # The guard's record, written after its child finished and it read the result: the world is settled.
            try:
                record = json.loads(pointer_guard.paths(state)["status"].read_text())
            except (OSError, ValueError):
                return None
            return len(record["placed"]) == number and record["placement"]["touch"] == "corner" and record
        until(lambda: placed(1), "the first placement")
        shutil.rmtree(checkout)
        for number, edge in enumerate(((0, 1117), (1728, 0)), start=2):
            self.edit(state, displays=[BUILTIN, SHARED_AT(*edge)])
            until(lambda: placed(number), f"placement {number} with the checkout gone", seconds=8)
            self.assertEqual(pointer_guard.arrangement(system.displays()[-1]["rect"], [BUILTIN["rect"]])["touch"],
                             "corner")
        record = json.loads(pointer_guard.paths(state)["status"].read_text())
        self.assertIsNone(record["refusal"])
        self.assertEqual(len(record["placed"]), 3)
        self.edit(state, pointer=[2600, 1500])
        until(lambda: pointer_guard.inside(system.pointer(), BUILTIN["rect"]), "the pointer back", seconds=1.0)
        self.assertIsNone(guard.poll())
        guard.terminate()
        guard.wait(timeout=10)

    def test_pointer_guard_4_an_error_refusal_is_tried_again_after_a_minute(self):
        owners, at = GUARD_CONFIGS["built-in screen alone"]
        state, system = self.world(owners, at, place="refuse")
        guard, clock = self.guard(system, state)
        self.run_for(guard, clock, 30)
        self.assertEqual(len(self.events(state, "place")), 1)
        self.edit(state, place="accept")  # The displays wake: nothing in the arrangement changed.
        self.run_for(guard, clock, pointer_guard.ERROR_RETRY + 6)
        self.assertEqual(len(self.events(state, "place")), 2)
        self.assert_corner(system, owners)
        self.assertIsNone(guard.report["refusal"])

    def test_pointer_guard_8_a_newer_guard_replaces_a_running_older_one(self):
        owners, at = GUARD_CONFIGS["built-in screen alone"]
        state, _ = self.world(owners, at)
        old = subprocess.Popen(pointer_guard.command(state), stdin=subprocess.DEVNULL, start_new_session=True)
        self.addCleanup(lambda: old.poll() is None and old.kill())
        until(lambda: self.events(state, "place"), "the first guard placing the display")
        time.sleep(1.5)
        self.assertEqual(pointer_guard.ensure(state), {"pointer_guard": "running", "pid": old.pid})
        # Make the running guard's record say it is from older code, as a version-1 guard records none.
        status = pointer_guard.paths(state)["status"]
        record = json.loads(status.read_text())
        del record["version"]
        status.write_text(json.dumps(record))
        row = pointer_guard.ensure(state)
        self.assertEqual((row["pointer_guard"], row["replaced"]), ("replaced", {"pid": old.pid, "version": 1}))
        self.assertEqual(old.wait(timeout=5), 0)
        held, pid = until(lambda: pointer_guard.lock_owner(state)[0] and pointer_guard.lock_owner(state), "the new one")
        self.assertEqual(pid, row["pid"])
        until(lambda: json.loads(status.read_text()).get("pid") == pid, "the new guard's record")
        self.assertEqual(pointer_guard.ensure(state), {"pointer_guard": "running", "pid": pid})
        os.kill(pid, signal.SIGKILL)

    def test_pointer_guard_4_a_refused_placement_is_recorded_left_alone_and_the_pointer_still_returns(self):
        for mode, reason in (("refuse", "error"), ("snap", "macOS kept another arrangement"),
                             ("move-owner", "an owner's display moved")):
            with self.subTest(mode=mode):
                owners, at = GUARD_CONFIGS["external display to the right"]
                state, system = self.world(owners, at, place=mode)
                guard, clock = self.guard(system, state)
                self.run_for(guard, clock, 30)
                self.assertEqual(len(self.events(state, "place")), 1, "a refusal is not retried in a loop")
                self.assertIn(reason, guard.report["refusal"]["reason"])
                status = json.loads(pointer_guard.paths(state)["status"].read_text())
                self.assertEqual(status["refusal"], guard.report["refusal"])
                shared, owners_now = self.owners_and_shared(system)
                self.edit(state, pointer=[shared["rect"][0] + 500, shared["rect"][1] + 500])
                self.run_for(guard, clock, 1)
                point = system.pointer()
                self.assertTrue(any(pointer_guard.inside(point, row["rect"]) for row in owners_now), point)

    def test_pointer_guard_5_a_pointer_on_the_shared_display_is_back_within_one_second(self):
        for config in GUARD_CONFIGS:
            state, system, guard, clock = self.place(config)
            shared, owners = self.owners_and_shared(system)
            x, y, w, h = shared["rect"]
            areas = [(x + ax + aw / 2, y + ay + ah / 2) for ax, ay, aw, ah in display_host.AREAS]
            (cx, cy), = [tuple(point) for point in guard.report["placement"]["corner_points"]]
            near = (cx + (1 if cx == x else -1), cy + (1 if cy == y else -1))
            far = (x + w - 1 if cx == x else x, y + h - 1 if cy == y else y)
            for point in [*areas, near, far]:
                for buttons in (0, 1):
                    with self.subTest(config=config, point=point, buttons=buttons):
                        self.edit(state, pointer=list(point), buttons=buttons)
                        self.run_for(guard, clock, 1.0)
                        now = system.pointer()
                        self.assertTrue(any(pointer_guard.inside(now, row["rect"]) for row in owners), now)
                        self.assertEqual(self.events(state, "warp")[-1]["buttons"], buttons)

    def test_pointer_guard_6_a_pointer_on_an_owner_display_is_never_moved(self):
        for config in GUARD_CONFIGS:
            state, system, guard, clock = self.place(config)
            for touched in (False, True):  # Before any placement too: a fresh guard on an edge arrangement.
                _, owners = self.owners_and_shared(system)
                for row in owners:
                    x, y, w, h = row["rect"]
                    for point in ((x + w / 2, y + h / 2), (x, y), (x + w - 1, y), (x, y + h - 1),
                                  (x + w - 1, y + h - 1), (x + w / 2, y), (x + w / 2, y + h - 1), (x, y + h / 2),
                                  (x + w - 1, y + h / 2), (x + w - 0.01, y + h - 0.01)):
                        with self.subTest(config=config, display=row["id"], point=point):
                            self.edit(state, pointer=list(point))
                            self.run_for(guard, clock, 1.5)
                            self.assertEqual(tuple(system.pointer()), tuple(point))
                self.assertEqual(self.events(state, "warp"), [])
                if not touched:
                    owners_, at = GUARD_CONFIGS[config]
                    state, system = self.world(owners_, at, place="refuse")
                    guard, clock = self.guard(system, state)

    def test_pointer_guard_7_starts_only_with_the_display_online_and_exits_when_it_goes(self):
        owners, at = GUARD_CONFIGS["built-in screen alone"]
        state, system = self.world(owners, at)
        self.edit(state, displays=[BUILTIN])
        self.assertEqual(pointer_guard.run(state), 0)
        self.assertEqual(pointer_guard.lock_owner(state), (False, None))
        self.assertEqual(pointer_guard.ensure(state)["pointer_guard"], "not started")
        self.edit(state, displays=[BUILTIN, SHARED_AT(*at)])
        guard = subprocess.Popen(pointer_guard.command(state), stdin=subprocess.DEVNULL, start_new_session=True)
        self.addCleanup(lambda: guard.poll() is None and guard.kill())
        until(lambda: pointer_guard.lock_owner(state)[0], "the guard running")
        # The guard's record, written once its placement child has finished, so the edit below is not overwritten.
        until(lambda: pointer_guard.paths(state)["status"].exists() and
              json.loads(pointer_guard.paths(state)["status"].read_text() or "{}").get("placed"), "the guard placing the display")
        self.edit(state, displays=[BUILTIN])
        gone = time.monotonic()
        self.assertEqual(guard.wait(timeout=30), 0)
        self.assertLess(time.monotonic() - gone, 30)
        self.assertEqual(json.loads(pointer_guard.paths(state)["status"].read_text())["outcome"], "display_gone")
        # A private state folder with no faked world touches nothing real and starts nothing.
        bare = state.parent / "bare"
        self.assertIsNone(pointer_guard.system_for(bare))
        self.assertEqual(pointer_guard.ensure(bare)["pointer_guard"], "not started")

    def test_pointer_guard_7_returns_a_real_time_pointer_within_one_second(self):
        owners, at = GUARD_CONFIGS["built-in screen alone"]
        state, system = self.world(owners, at)
        guard = subprocess.Popen(pointer_guard.command(state), stdin=subprocess.DEVNULL, start_new_session=True)
        self.addCleanup(lambda: guard.poll() is None and guard.kill())
        until(lambda: self.events(state, "place"), "the guard placing the display")
        time.sleep(1.2)
        shared, _ = self.owners_and_shared(system)
        for buttons in (0, 1):
            self.edit(state, pointer=[shared["rect"][0] + 900, shared["rect"][1] + 600], buttons=buttons)
            moved = time.monotonic()
            until(lambda: pointer_guard.inside(system.pointer(), BUILTIN["rect"]), "the pointer back", seconds=1.0)
            self.assertLess(time.monotonic() - moved, 1.0)
        guard.terminate()
        guard.wait(timeout=10)

    def test_pointer_guard_8_three_starts_leave_one_guard(self):
        owners, at = GUARD_CONFIGS["built-in screen alone"]
        state, _ = self.world(owners, at)
        procs = [subprocess.Popen(pointer_guard.command(state), stdin=subprocess.DEVNULL, start_new_session=True)
                 for _ in range(3)]
        self.addCleanup(lambda: [proc.kill() for proc in procs if proc.poll() is None])
        until(lambda: sum(proc.poll() is not None for proc in procs) == 2, "two starts to lose the race")
        self.assertEqual(sorted(proc.returncode for proc in procs if proc.poll() is not None),
                         [pointer_guard.LOST_RACE_EXIT] * 2)
        survivor, = [proc for proc in procs if proc.poll() is None]
        self.assertEqual(pointer_guard.lock_owner(state), (True, survivor.pid))
        self.assertEqual(pointer_guard.ensure(state), {"pointer_guard": "running", "pid": survivor.pid})
        # Three ensures together also leave one.
        survivor.kill()
        survivor.wait()
        rows = [pointer_guard.ensure(state) for _ in range(3)]
        until(lambda: pointer_guard.lock_owner(state)[0], "one guard")
        time.sleep(1)
        live = [row["pid"] for row in rows if row.get("pid") and alive(row["pid"])]
        self.assertEqual(live, [pointer_guard.lock_owner(state)[1]])
        os.kill(live[0], signal.SIGKILL)

    def guarded_rig(self, **env):
        rig = Rig(self, **env)
        guard_state = rig.state / "pointer-guard"
        guard_state.mkdir(parents=True)
        owners, at = GUARD_CONFIGS["built-in screen alone"]
        world = {"displays": [BUILTIN, SHARED_AT(*at)], "pointer": [100, 100], "windows": [], "environments": {},
                 "configure_freezes": True}
        pointer_guard.paths(guard_state)["world"].write_text(json.dumps(world))
        return rig, guard_state

    def test_pointer_guard_8_a_lease_and_the_status_command_start_one_and_a_failed_start_is_reported(self):
        rig, guard_state = self.guarded_rig()
        first = rig.launch("first")
        first.ready()
        first.held()
        held, pid = until(lambda: pointer_guard.lock_owner(guard_state)[0] and pointer_guard.lock_owner(guard_state),
                          "the lease's guard")
        self.assertNotIn("pointer_guard_failed", first.text())
        second = rig.launch("second")
        second.ready()
        second.held()
        self.assertEqual(pointer_guard.lock_owner(guard_state), (True, pid), "a second lease starts no second guard")
        os.kill(pid, signal.SIGKILL)
        until(lambda: not pointer_guard.lock_owner(guard_state)[0], "the guard gone")
        report = rig.report()["pointer_guard"]
        self.assertEqual(report["start"]["pointer_guard"], "started")
        until(lambda: pointer_guard.lock_owner(guard_state)[0], "the status command's guard")
        for run in (first, second):
            run.release()
            self.assertEqual(run.wait(), 0, run.text())
        # A lease whose guard cannot start goes on and says so.
        failing, failing_state = self.guarded_rig(TEST_GUARD_FAIL="1")
        run = failing.launch("lease")
        run.ready()
        run.held()
        run.release()
        self.assertEqual(run.wait(), 0, run.text())
        row = run.row("pointer_guard_failed")
        self.assertIn("injected pointer guard failure", row["reason"])
        self.assertFalse(pointer_guard.lock_owner(failing_state)[0])

    def test_pointer_guard_9_killing_the_guard_leaves_the_host_display_and_leases(self):
        rig, guard_state = self.guarded_rig()
        first = rig.launch("first")
        lease = first.ready()
        first.held()
        _, pid = until(lambda: pointer_guard.lock_owner(guard_state)[0] and pointer_guard.lock_owner(guard_state),
                       "the guard")
        before = rig.status()
        os.kill(pid, signal.SIGKILL)
        until(lambda: not alive(pid), "the guard killed")
        time.sleep(1)
        after = rig.status()
        self.assertIsNotNone(after, "the host is still serving")
        self.assertEqual((after["display_id"], after["areas"]), (before["display_id"], before["areas"]))
        self.assertEqual(after["areas"][lease["area"] - 1]["state"], "held")
        self.assertIsNone(first.proc.poll())
        self.assertEqual(len(rig.events("create")), 1)
        second = rig.launch("second")
        second.ready()
        second.held()
        _, again = until(lambda: pointer_guard.lock_owner(guard_state)[0] and pointer_guard.lock_owner(guard_state),
                         "the next lease's guard")
        self.assertNotEqual(again, pid)
        for run in (first, second):
            run.release()
            self.assertEqual(run.wait(), 0, run.text())

    def test_pointer_guard_10_the_status_command_reports_the_guard_and_placement(self):
        rig, guard_state = self.guarded_rig()
        report = rig.report()["pointer_guard"]
        self.assertEqual(report["start"]["pointer_guard"], "started")
        until(lambda: self.events(guard_state, "place"), "the placement")
        time.sleep(0.5)
        report = rig.report()["pointer_guard"]
        self.assertTrue(report["running"])
        self.assertEqual(report["start"]["pointer_guard"], "running")
        self.assertEqual(report["placement"]["touch"], "corner")
        self.assertEqual(report["placement"]["shared"][:2], [1728, 1117])
        self.assertIsNone(report["refusal"])
        os.kill(report["pid"], signal.SIGKILL)
        world = json.loads(pointer_guard.paths(guard_state)["world"].read_text())
        world["displays"] = [BUILTIN]
        pointer_guard.paths(guard_state)["world"].write_text(json.dumps(world))
        report = rig.report()["pointer_guard"]
        self.assertFalse(report["running"])
        self.assertEqual(report["placement"], {"online": False})
        self.assertEqual(report["start"]["pointer_guard"], "not started")

    def test_pointer_guard_11_the_audit_names_a_checkout_whose_leases_start_no_guard(self):
        launcher = (SCRIPTS_DIR / "background_launch.py").read_text()
        self.assertEqual(launcher.count("        start_pointer_guard()\n"), 1)
        with tempfile.TemporaryDirectory(prefix="wp19-audit-") as directory:
            paths = {}
            for name in ("current", "no-guard-script", "lease-starts-none"):
                checkout = Path(directory) / name
                shutil.copytree(SCRIPTS_DIR, checkout / "scripts", ignore=shutil.ignore_patterns("__pycache__"))
                paths[name] = checkout
            (paths["no-guard-script"] / "scripts/pointer_guard.py").unlink()
            (paths["lease-starts-none"] / "scripts/background_launch.py").write_text(
                launcher.replace("        start_pointer_guard()\n", ""))
            result = subprocess.run([sys.executable, str(SCRIPTS_DIR / "display_host.py"), "audit", "--only", "--json",
                                     *map(str, paths.values())], capture_output=True, text=True, timeout=120)
        self.assertEqual(result.returncode, 1, result.stderr)
        rows = {Path(row["path"]).name: row for row in map(json.loads, result.stdout.splitlines())}
        self.assertEqual((rows["current"]["verdict"], rows["current"]["findings"]), ("pass", []))
        for name in ("no-guard-script", "lease-starts-none"):
            self.assertEqual(rows[name]["verdict"], "named", rows[name])
            self.assertTrue(any("start no pointer guard" in text for text in rows[name]["findings"]), rows[name])

    def test_pointer_guard_documented(self):
        capture = " ".join((SCRIPTS_DIR.parent / "docs/CAPTURE.md").read_text().split())
        for phrase in ("scripts/pointer_guard.py", "meets the owner's displays at one corner point",
                       "moved to the nearest point of the owner's screens within a second",
                       "a pointer on an owner's screen is never moved", "Its `pointer_guard` part says whether a pointer guard is running",
                       "names a checkout whose leases start no pointer guard"):
            self.assertIn(phrase, capture)
        agents = " ".join((SCRIPTS_DIR.parent / "AGENTS.md").read_text().split())
        self.assertIn("whose pointer guard keeps the owner's pointer off it", agents)

    def test_pointer_guard_uses_no_grant_and_reaches_nothing_of_the_host(self):
        source = (SCRIPTS_DIR / "pointer_guard.py").read_text()
        code = "\n".join(line for line in source.splitlines() if not line.lstrip().startswith("#"))
        code = re.sub(r'"""(.*?)"""', "", code, flags=re.S)
        for forbidden in ("CGEventTapCreate", "CGEventPost", "AXIsProcessTrusted", "AXUIElement", "CGDisplayCreateImage",
                          "CGWindowListCreateImage", "ScreenCaptureKit", "CGRequestScreenCaptureAccess",
                          "CGPreflight", "IOHIDRequestAccess", "IOPMAssertion", "caffeinate", "NSWindow", "AppKit",
                          "display_host", "socket", "CGDisplaySetDisplayMode", "CGConfigureDisplayMirrorOfDisplay",
                          "CGConfigureDisplayWithDisplayMode"):
            with self.subTest(call=forbidden):
                self.assertNotIn(forbidden, code)
        # Its one signal ends an older guard, the PID that holds the guard's own lock and wrote its status.
        self.assertEqual(code.count("kill("), 1)
        self.assertEqual(code.count("os.kill(pid, signal.SIGTERM)"), 1)
        self.assertEqual(code.count("CGConfigureDisplayOrigin(config"), 1)
        # The guard places only through its child; only the child's place_once configures a display.
        self.assertEqual(code.count("system.place("), 1)
        self.assertEqual(code.count("return system.place(display, origin)"), 1)
        self.assertEqual(code.count("self.placer("), 1)
        self.assertEqual(code.count("self.system.warp("), 1)


def sleeper_world(**changes):
    """A faked Mac for the display sleeper: the built-in panel lit, nothing holding the display, the owner away for
    twenty minutes under a ten-minute display-sleep time, and Screen Sharing not connected."""
    world = {"panel": {"online": True, "asleep": False}, "prevented": False, "user_active": False,
             "last_input": 1000.0 - 1200, "display_sleep_s": 600, "screen_sharing": False, "assertions": [],
             "after_sleep": "asleep"}
    world.update(changes)
    return world


LISTED = {
    "lease": {"pid": 51595, "process": "virtual-display", "type": "NoDisplaySleepAssertion",
              "name": "Thrum shared display lease"},
    "caffeinate": {"pid": 4923, "process": "caffeinate", "type": "PreventUserIdleDisplaySleep",
                   "name": "caffeinate command-line tool"},
    "another app": {"pid": 909, "process": "Google Chrome", "type": "NoDisplaySleepAssertion", "name": "Video Wake Lock"},
    "stale": {"pid": 661, "process": "coreaudiod", "type": "PreventUserIdleDisplaySleep",
              "name": "com.apple.audio.context217.preventuseridledisplaysleep"},
}


class DisplaySleeperTests(unittest.TestCase):
    """WP20: the display sleeper and the wake gate, with the panel's state, the system's assertion state, the owner's
    last input, the display-sleep time, the clock and the sleep call faked in a state folder of the test's own, so no
    test wakes or sleeps a real display."""

    def setUp(self):
        self.clock = [1000.0]

    def state(self, settings=None, **changes):
        state = Path(tempfile.mkdtemp(prefix="wp20-", dir="/tmp")) / "display-sleeper"
        state.mkdir()
        self.addCleanup(shutil.rmtree, state.parent, True)
        display_sleeper.paths(state)["world"].write_text(json.dumps(sleeper_world(**changes)))
        if settings is not None:
            display_sleeper.paths(state)["settings"].write_text(json.dumps(settings))
        return state

    def edit(self, state, **changes):
        path = display_sleeper.paths(state)["world"]
        world = json.loads(path.read_text())
        world.update(changes)
        path.write_text(json.dumps(world))

    def sleeper(self, state):
        system = display_sleeper.system_for(state, clock=lambda: self.clock[0])
        self.assertIsInstance(system, display_sleeper.FileWorld)
        return display_sleeper.Sleeper(system, state, clock=lambda: self.clock[0],
                                       now=lambda: 1.8e9 + self.clock[0])

    def run_for(self, sleeper, seconds, each=None):
        end = self.clock[0] + seconds
        while self.clock[0] < end:
            if each is not None:
                each()
            self.clock[0] += sleeper.step()

    def sleeps(self, state):
        path = display_sleeper.paths(state)["events"]
        rows = [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []
        return [row for row in rows if row["event"] == "sleep"]

    def logged(self, state, event):
        path = display_sleeper.paths(state)["log"]
        rows = [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []
        return [row for row in rows if row["event"] == event]

    def test_display_sleeper_1_sleeps_once_after_the_margin_and_none_before(self):
        state = self.state()
        sleeper = self.sleeper(state)
        start = self.clock[0]
        self.run_for(sleeper, 29)
        self.assertEqual(self.sleeps(state), [], "no sleep inside the margin")
        self.run_for(sleeper, 31)
        sleeps = self.sleeps(state)
        self.assertEqual(len(sleeps), 1, sleeps)
        self.assertGreaterEqual(sleeps[0]["t"] - start, display_sleeper.DEFAULTS["margin_s"])
        self.assertLessEqual(sleeps[0]["t"] - start, display_sleeper.DEFAULTS["margin_s"] + display_sleeper.POLL_LIT)
        self.run_for(sleeper, 600)
        self.assertEqual(len(self.sleeps(state)), 1, "an asleep panel is not slept again")
        self.assertEqual(len(self.logged(state, "sleep")), 1)

    def test_display_sleeper_1_a_changed_margin_is_read_on_the_next_pass(self):
        state = self.state(settings={"margin_s": 90})
        sleeper = self.sleeper(state)
        start = self.clock[0]
        self.run_for(sleeper, 120)
        self.assertGreaterEqual(self.sleeps(state)[0]["t"] - start, 90)

    def never_sleeps(self, state, seconds=3600, each=None):
        sleeper = self.sleeper(state)
        self.run_for(sleeper, seconds, each)
        self.assertEqual(self.sleeps(state), [])
        return sleeper

    def test_display_sleeper_2_no_sleep_while_anything_holds_or_the_owner_is_here(self):
        cases = {
            "owner's input newer than the owner-away time": ({}, display_sleeper.OWNER_HERE),
            "a lease's assertion": ({"prevented": True, "assertions": [LISTED["lease"]]}, display_sleeper.PREVENTED),
            "a caffeinate": ({"prevented": True, "assertions": [LISTED["caffeinate"]]}, display_sleeper.PREVENTED),
            "another app": ({"prevented": True, "assertions": [LISTED["another app"]]}, display_sleeper.PREVENTED),
            "user activity declared": ({"user_active": True}, display_sleeper.USER_ACTIVE),
            "Screen Sharing connected": ({"screen_sharing": True}, display_sleeper.SCREEN_SHARING),
            "the panel already asleep": ({"panel": {"online": True, "asleep": True}}, display_sleeper.PANEL_ASLEEP),
            "no built-in panel online": ({"panel": {"online": False, "asleep": None}}, display_sleeper.PANEL_ABSENT),
        }
        for label, (changes, reason) in cases.items():
            with self.subTest(label):
                self.clock[0] = 1000.0
                state = self.state(**changes)
                each = None
                if label.startswith("owner"):
                    # The owner touches the Mac every five minutes, inside the ten-minute owner-away time.
                    each = lambda: self.edit(state, last_input=self.clock[0] - (self.clock[0] % 300))
                sleeper = self.never_sleeps(state, each=each)
                self.assertIn(reason, sleeper.report["waiting_for"])

    def test_display_sleeper_2_no_sleep_while_the_wake_gate_is_held(self):
        state = self.state()
        with display_sleeper.wake_gate(state) as held:
            self.assertTrue(held)
            sleeper = self.never_sleeps(state, seconds=600)
        self.assertEqual(sleeper.report["waiting_for"], [display_sleeper.GATE_HELD])
        self.run_for(sleeper, 40)
        self.assertEqual(len(self.sleeps(state)), 1, "the gate let go, the margin runs and the sleep comes")

    def test_display_sleeper_3_any_condition_during_the_margin_starts_it_again(self):
        conditions = {"owner input": {"last_input": None}, "prevented": {"prevented": True},
                      "user activity": {"user_active": True}, "Screen Sharing": {"screen_sharing": True},
                      "panel asleep": {"panel": {"online": True, "asleep": True}},
                      "no panel": {"panel": {"online": False, "asleep": None}}, "gate": None}
        for label, change in conditions.items():
            with self.subTest(label):
                self.clock[0] = 1000.0
                state = self.state()
                sleeper = self.sleeper(state)
                self.run_for(sleeper, 20)
                if change is None:
                    with display_sleeper.wake_gate(state):
                        self.run_for(sleeper, 2)
                else:
                    if change.get("last_input", 0) is None:
                        change = {"last_input": self.clock[0]}
                        self.edit(state, **change)
                        self.run_for(sleeper, 2)
                        # The owner leaves: their input ages past the owner-away time only after ten minutes.
                        self.run_for(sleeper, 600)
                    else:
                        self.edit(state, **change)
                        self.run_for(sleeper, 2)
                        self.edit(state, **{key: sleeper_world()[key] for key in change})
                cleared = self.clock[0]
                self.run_for(sleeper, 28)
                self.assertEqual(self.sleeps(state), [], "the margin started again")
                self.run_for(sleeper, 10)
                sleeps = self.sleeps(state)
                self.assertEqual(len(sleeps), 1, label)
                self.assertGreaterEqual(sleeps[0]["t"] - cleared, 30 - display_sleeper.POLL_LIT)

    def test_display_sleeper_4_a_listed_assertion_with_display_sleep_not_prevented_does_not_stop_it(self):
        state = self.state(prevented=False, assertions=[LISTED["stale"], LISTED["another app"]])
        self.run_for(self.sleeper(state), 40)
        self.assertEqual(len(self.sleeps(state)), 1)

    def test_display_sleeper_5_the_owner_away_time_is_the_system_display_sleep_time(self):
        cases = [  # (display-sleep seconds, owner's input age, settings, sleeps)
            (600, 9 * 60, None, False), (600, 11 * 60, None, True), (120, 3 * 60, None, True),
            (0, 3 * 3600, None, False), (600, 6 * 60, {"owner_away_s": 300}, True),
            (600, 4 * 60, {"owner_away_s": 300}, False), (120, 3 * 60, {"owner_away_s": 300}, False)]
        for display_sleep, age, settings, sleeps in cases:
            with self.subTest(display_sleep=display_sleep, age=age, settings=settings):
                self.clock[0] = 1000.0
                state = self.state(settings=settings, display_sleep_s=display_sleep, last_input=1000.0 - age)
                sleeper = self.sleeper(state)
                # Forty seconds: input nine minutes old is still under ten minutes old at the margin's end.
                self.run_for(sleeper, 40)
                self.assertEqual(bool(self.sleeps(state)), sleeps, sleeper.report)
                if not sleeps:
                    reason = display_sleeper.NEVER if display_sleep == 0 else display_sleeper.OWNER_HERE
                    self.assertIn(reason, sleeper.report["waiting_for"])
        # With display sleep set to never, no sleep however long it runs.
        self.clock[0] = 1000.0
        self.never_sleeps(self.state(display_sleep_s=0), seconds=4 * 3600)

    def test_display_sleeper_6_an_unreadable_reading_means_no_sleep_a_record_and_a_next_pass(self):
        for reading in ("panel", "holds", "owner_idle", "display_sleep", "screen_sharing"):
            with self.subTest(reading):
                self.clock[0] = 1000.0
                state = self.state(fail=[reading])
                sleeper = self.never_sleeps(state, seconds=300)
                self.assertEqual(sleeper.report["last_failure"]["reading"], reading)
                self.assertIn(f"injected {reading} failure", sleeper.report["last_failure"]["error"])
                self.assertGreater(sleeper.report["failures"], 100, "each pass goes on")
                self.edit(state, fail=[])
                self.run_for(sleeper, 40)
                self.assertEqual(len(self.sleeps(state)), 1, "the next readable passes sleep the display")

    def test_display_sleeper_6_a_reading_that_fails_at_the_last_readings_means_no_sleep(self):
        state = self.state()
        sleeper = self.sleeper(state)
        self.run_for(sleeper, 28)
        calls = []
        original = sleeper.system.screen_sharing

        def fails_inside_the_gate():
            calls.append(display_sleeper.gate_held(state))
            raise OSError("injected late failure")
        sleeper.system.screen_sharing = fails_inside_the_gate
        self.run_for(sleeper, 4)
        self.assertEqual(self.sleeps(state), [])
        self.assertEqual(sleeper.report["last_failure"]["reading"], "screen_sharing")
        sleeper.system.screen_sharing = original
        self.run_for(sleeper, 40)
        self.assertEqual(len(self.sleeps(state)), 1)

    def test_display_sleeper_7_three_sleeps_answered_by_a_lit_panel_stand_it_down_until_the_owner_returns(self):
        state = self.state(after_sleep="lit")
        sleeper = self.sleeper(state)
        self.run_for(sleeper, 9 * 60)
        self.assertEqual(len(self.sleeps(state)), 3)
        stood = self.logged(state, "stood_down")
        self.assertEqual(len(stood), 1)
        self.assertIn("until", stood[0])
        self.assertEqual(sleeper.report["stood_down"]["until"], "the owner's next input")
        self.run_for(sleeper, 3600)
        self.assertEqual(len(self.sleeps(state)), 3, "no further sleep call until the owner's input")
        self.assertIn(display_sleeper.STOOD_DOWN, sleeper.report["waiting_for"])
        # The owner comes back, then leaves: after the owner-away time and the margin, the sleeper acts again.
        self.edit(state, last_input=self.clock[0], after_sleep="asleep")
        self.run_for(sleeper, 600 + 40)
        self.assertEqual(len(self.sleeps(state)), 4)
        self.assertIsNone(sleeper.report["stood_down"])
        self.assertEqual(len(self.logged(state, "resumed")), 1)

    def test_display_sleeper_7_a_panel_lit_by_a_hold_or_the_owner_is_no_bounce(self):
        for label, change in (("a lease", {"prevented": True}), ("user activity", {"user_active": True}),
                              ("the owner", None)):
            with self.subTest(label):
                self.clock[0] = 1000.0
                state = self.state()
                sleeper = self.sleeper(state)
                for _ in range(4):
                    self.run_for(sleeper, 40)
                    count = len(self.sleeps(state))
                    self.edit(state, panel={"online": True, "asleep": False},
                              **(change or {"last_input": self.clock[0]}))
                    self.run_for(sleeper, 3)
                    self.edit(state, **({key: sleeper_world()[key] for key in change} if change else
                                        {"last_input": self.clock[0] - 1200}))
                    self.assertGreaterEqual(count, 1)
                self.assertIsNone(sleeper.report["stood_down"], label)
                self.assertEqual(self.logged(state, "stood_down"), [])

    def test_display_sleeper_8_the_sleeper_holds_the_gate_alone_for_its_last_readings_and_the_call(self):
        state = self.state()
        self.run_for(self.sleeper(state), 40)
        sleeps = self.sleeps(state)
        self.assertEqual(len(sleeps), 1)
        self.assertTrue(sleeps[0]["gate_held"], "the sleep call was made with the gate held alone")
        self.assertFalse(display_sleeper.gate_held(state), "and the gate let go after it")

    def test_display_sleeper_8_a_lease_holds_the_gate_until_its_assertion_is_active(self):
        rig = Rig(self)
        sleeper_state = rig.state / "display-sleeper"
        sleeper_state.mkdir(parents=True)
        display_sleeper.paths(sleeper_state)["world"].write_text(json.dumps(sleeper_world()))
        sleeper = self.sleeper(sleeper_state)
        self.run_for(sleeper, 20)  # The margin is running.
        marker = rig.dir / "gate-pause"
        run = rig.launch("lease", env={"TEST_GATE_PAUSE": str(marker), "TEST_GATE_PAUSE_S": "1.5"})
        for stage in ("acquire", "transfer"):
            until(lambda: Path(f"{marker}.{stage}").exists(), f"the lease inside its gate ({stage})")
            self.assertTrue(display_sleeper.gate_held(sleeper_state), stage)
            # The margin runs out while the lease is inside the gate: no sleep call.
            self.run_for(sleeper, 15)
            self.assertEqual(self.sleeps(sleeper_state), [], stage)
            self.assertIn(display_sleeper.GATE_HELD, sleeper.report["waiting_for"])
        ready = run.ready()
        self.assertTrue(ready["sleep_assertion"], "the helper's assertion is active at ready")
        until(lambda: not display_sleeper.gate_held(sleeper_state), "the gate free once the helper is ready")
        self.assertNotIn("wake_gate_not_held", run.text())
        # Now the system shows the lease's assertion, which holds the display for the lease's life.
        self.edit(sleeper_state, prevented=True, assertions=[LISTED["lease"]])
        self.run_for(sleeper, 120)
        self.assertEqual(self.sleeps(sleeper_state), [])
        run.held()
        run.release()
        self.assertEqual(run.wait(), 0, run.text())
        source = (SCRIPTS_DIR / "background_launch.py").read_text()
        lease = source[source.index("def virtual_display("):source.index("class DisplayDeferred")]
        gate = lease.index("with wake_gate():")
        self.assertLess(gate, lease.index("_acquire(binary"))
        self.assertLess(lease.index("_acquire(binary"), lease.index("_transfer_grant(ours"))
        block = lease[gate:lease.index("lease_deadline = ")]
        self.assertIn("_transfer_grant(ours", block, "the gate is held until the helper reports ready")

    def sleeper_rig(self, **env):
        rig = Rig(self, **env)
        state = rig.state / "display-sleeper"
        state.mkdir(parents=True)
        # The owner is at the Mac, so no rig's sleeper sleeps anything.
        display_sleeper.paths(state)["world"].write_text(json.dumps(sleeper_world(idle_s=0.0, last_input=None)
                                                                     | {"after_sleep": "asleep"}))
        world = json.loads(display_sleeper.paths(state)["world"].read_text())
        world.pop("last_input")
        display_sleeper.paths(state)["world"].write_text(json.dumps(world))
        return rig, state

    def test_display_sleeper_9_three_starts_leave_one_sleeper(self):
        _, state = self.sleeper_rig()
        procs = [subprocess.Popen(display_sleeper.command(state), stdin=subprocess.DEVNULL, start_new_session=True)
                 for _ in range(3)]
        self.addCleanup(lambda: [proc.kill() for proc in procs if proc.poll() is None])
        until(lambda: sum(proc.poll() is not None for proc in procs) == 2, "two starts to lose the race")
        self.assertEqual(sorted(proc.returncode for proc in procs if proc.poll() is not None),
                         [display_sleeper.LOST_RACE_EXIT] * 2)
        survivor, = [proc for proc in procs if proc.poll() is None]
        self.assertEqual(display_sleeper.lock_owner(state), (True, survivor.pid))
        self.assertEqual(display_sleeper.ensure(state), {"display_sleeper": "running", "pid": survivor.pid})
        survivor.kill()
        survivor.wait()
        rows = [display_sleeper.ensure(state) for _ in range(3)]
        until(lambda: display_sleeper.lock_owner(state)[0], "one sleeper")
        time.sleep(1)
        live = [row["pid"] for row in rows if row.get("pid") and alive(row["pid"])]
        self.assertEqual(live, [display_sleeper.lock_owner(state)[1]])
        os.kill(live[0], signal.SIGKILL)

    def test_display_sleeper_9_a_lease_and_the_status_command_start_one_and_the_stop_command_ends_it(self):
        rig, state = self.sleeper_rig()
        first = rig.launch("first")
        first.ready()
        first.held()
        _, pid = until(lambda: display_sleeper.lock_owner(state)[0] and display_sleeper.lock_owner(state),
                       "the lease's sleeper")
        self.assertNotIn("display_sleeper_failed", first.text())
        second = rig.launch("second")
        second.ready()
        second.held()
        self.assertEqual(display_sleeper.lock_owner(state), (True, pid), "a second lease starts no second sleeper")
        stopped = subprocess.run([sys.executable, str(SCRIPTS_DIR / "display_sleeper.py"), "stop", "--state",
                                  str(state)], capture_output=True, text=True, timeout=30)
        self.assertEqual(stopped.returncode, 0, stopped.stdout + stopped.stderr)
        self.assertEqual(json.loads(stopped.stdout)["result"], "stopped")
        self.assertFalse(alive(pid))
        self.assertEqual(json.loads(display_sleeper.paths(state)["status"].read_text())["outcome"], "stopped")
        for run in (first, second):
            self.assertIsNone(run.proc.poll(), "the stop command ends no lease")
        report = rig.report()["display_sleeper"]
        self.assertEqual(report["start"]["display_sleeper"], "started")
        _, by_status = until(lambda: display_sleeper.lock_owner(state)[0] and display_sleeper.lock_owner(state),
                             "the status command's sleeper")
        display_sleeper.stop(state)
        third = rig.launch("third")
        third.ready()
        third.held()
        _, again = until(lambda: display_sleeper.lock_owner(state)[0] and display_sleeper.lock_owner(state),
                         "the next lease's sleeper")
        self.assertNotIn(again, (pid, by_status))
        for run in (first, second, third):
            run.release()
            self.assertEqual(run.wait(), 0, run.text())

    def test_display_sleeper_9_a_lease_whose_sleeper_cannot_start_goes_on_and_says_so(self):
        rig, state = self.sleeper_rig(TEST_SLEEPER_FAIL="1")
        run = rig.launch("lease")
        run.ready()
        run.held()
        run.release()
        self.assertEqual(run.wait(), 0, run.text())
        row = run.row("display_sleeper_failed")
        self.assertIn("injected display sleeper failure", row["reason"])
        self.assertFalse(display_sleeper.lock_owner(state)[0])

    def test_display_sleeper_10_killing_the_sleeper_leaves_the_host_display_guard_and_leases(self):
        rig, state = self.sleeper_rig()
        guard_state = rig.state / "pointer-guard"
        guard_state.mkdir(parents=True)
        owners, at = GUARD_CONFIGS["built-in screen alone"]
        pointer_guard.paths(guard_state)["world"].write_text(json.dumps(
            {"displays": [BUILTIN, SHARED_AT(*at)], "pointer": [100, 100], "windows": [], "environments": {}}))
        first = rig.launch("first")
        lease = first.ready()
        first.held()
        _, pid = until(lambda: display_sleeper.lock_owner(state)[0] and display_sleeper.lock_owner(state),
                       "the sleeper")
        _, guard = until(lambda: pointer_guard.lock_owner(guard_state)[0] and pointer_guard.lock_owner(guard_state),
                         "the guard")
        before = rig.status()
        os.kill(pid, signal.SIGKILL)
        until(lambda: not alive(pid), "the sleeper killed")
        time.sleep(1)
        after = rig.status()
        self.assertIsNotNone(after, "the host is still serving")
        self.assertEqual((after["display_id"], after["areas"]), (before["display_id"], before["areas"]))
        self.assertEqual(after["areas"][lease["area"] - 1]["state"], "held")
        self.assertIsNone(first.proc.poll())
        self.assertEqual(pointer_guard.lock_owner(guard_state), (True, guard), "the pointer guard runs on")
        self.assertFalse(display_sleeper.gate_held(state), "a killed sleeper leaves no gate held")
        self.assertEqual(len(rig.events("create")), 1)
        second = rig.launch("second")
        second.ready()
        second.held()
        _, again = until(lambda: display_sleeper.lock_owner(state)[0] and display_sleeper.lock_owner(state),
                         "the next lease's sleeper")
        self.assertNotEqual(again, pid)
        for run in (first, second):
            run.release()
            self.assertEqual(run.wait(), 0, run.text())

    def test_display_sleeper_11_the_status_command_and_the_log_report_the_sleeper(self):
        rig, state = self.sleeper_rig()
        display_sleeper.paths(state)["settings"].write_text(json.dumps({"margin_s": 45, "owner_away_s": 240}))
        report = rig.report()["display_sleeper"]
        self.assertEqual(report["start"]["display_sleeper"], "started")
        until(lambda: display_sleeper.paths(state)["status"].exists(), "the sleeper's first pass")
        time.sleep(0.5)
        report = rig.report()["display_sleeper"]
        self.assertTrue(report["running"])
        self.assertEqual((report["margin_s"], report["owner_away_s"], report["owner_away_s_in_force"]), (45, 240, 240))
        self.assertEqual(report["last_refusal"]["reasons"], [display_sleeper.OWNER_HERE])
        self.assertIsNone(report["last_sleep"])
        os.kill(report["pid"], signal.SIGKILL)
        # A sleep and a standing down are each one line of the per-user log, and the report shows the last sleep.
        own = self.state(after_sleep="lit")
        sleeper = self.sleeper(own)
        self.run_for(sleeper, 9 * 60)
        rows = [json.loads(line) for line in display_sleeper.paths(own)["log"].read_text().splitlines()]
        self.assertEqual([row["event"] for row in rows], ["sleep", "sleep", "sleep", "stood_down"])
        shown = display_sleeper.report(own)
        self.assertEqual(shown["sleeps"], 3)
        self.assertEqual(shown["last_sleep"]["owner_away_s"], 600)
        self.assertEqual(shown["stood_down"]["until"], "the owner's next input")
        self.assertEqual(shown["owner_away_s"], "macOS's display-sleep time")

    def test_display_sleeper_12_the_audit_names_a_checkout_whose_leases_start_no_sleeper(self):
        launcher = (SCRIPTS_DIR / "background_launch.py").read_text()
        self.assertEqual(launcher.count("        start_display_sleeper()\n"), 1)
        self.assertEqual(launcher.count("        with wake_gate():\n"), 1)
        with tempfile.TemporaryDirectory(prefix="wp20-audit-") as directory:
            paths = {}
            for name in ("current", "no-sleeper-script", "lease-starts-none", "lease-takes-no-gate"):
                checkout = Path(directory) / name
                shutil.copytree(SCRIPTS_DIR, checkout / "scripts", ignore=shutil.ignore_patterns("__pycache__"))
                paths[name] = checkout
            (paths["no-sleeper-script"] / "scripts/display_sleeper.py").unlink()
            (paths["lease-starts-none"] / "scripts/background_launch.py").write_text(
                launcher.replace("        start_display_sleeper()\n", ""))
            (paths["lease-takes-no-gate"] / "scripts/background_launch.py").write_text(
                launcher.replace("        with wake_gate():\n", "        if True:\n"))
            result = subprocess.run([sys.executable, str(SCRIPTS_DIR / "display_host.py"), "audit", "--only", "--json",
                                     *map(str, paths.values())], capture_output=True, text=True, timeout=120)
        self.assertEqual(result.returncode, 1, result.stderr)
        rows = {Path(row["path"]).name: row for row in map(json.loads, result.stdout.splitlines())}
        self.assertEqual((rows["current"]["verdict"], rows["current"]["findings"]), ("pass", []))
        for name, words in (("no-sleeper-script", "start no display sleeper"),
                            ("lease-starts-none", "start no display sleeper"),
                            ("lease-takes-no-gate", "take no wake gate")):
            self.assertEqual(rows[name]["verdict"], "named", rows[name])
            self.assertTrue(any(words in text for text in rows[name]["findings"]), rows[name])

    def test_display_sleeper_writes_no_setting_and_reaches_nothing_of_the_host(self):
        source = (SCRIPTS_DIR / "display_sleeper.py").read_text()
        code = "\n".join(line for line in source.splitlines() if not line.lstrip().startswith("#"))
        code = re.sub(r'"""(.*?)"""', "", code, flags=re.S)
        for forbidden in ("IOPMAssertionCreate", "IOPMAssertionDeclare", "caffeinate", "IOPMSetPMPreferences",
                          "IOPMSetActivePMPreferences", "sudo", "\"-a\"", "\"-c\"", "\"-b\"", "NSWindow", "AppKit",
                          "display_host", "pointer_guard", "socket", "CGEventPost", "AXIsProcessTrusted",
                          "IOHIDRequestAccess", "CGRequestScreenCaptureAccess", "killpg"):
            with self.subTest(call=forbidden):
                self.assertNotIn(forbidden, code)
        self.assertEqual(re.findall(r'"/usr/bin/pmset", "[^"]*"', code), ['"/usr/bin/pmset", "displaysleepnow"'])
        self.assertEqual(code.count("os.kill("), 1, "only the stop command signals, and only the sleeper's own PID")
        self.assertEqual(code.count("self.system.sleep()"), 1)
        # The one sleep call is made inside the gate, after the last readings.
        try_sleep = code[code.index("def try_sleep"):code.index("def watch_sleep")]
        self.assertLess(try_sleep.index("gate_alone(self.state)"), try_sleep.index("self.read(full=True)"))
        self.assertLess(try_sleep.index("self.read(full=True)"), try_sleep.index("self.system.sleep()"))

    def test_display_sleeper_documented(self):
        capture = " ".join((SCRIPTS_DIR.parent / "docs/CAPTURE.md").read_text().split())
        for phrase in ("scripts/display_sleeper.py", "sleep margin", "owner-away time", "wake gate",
                       "scripts/night_report.py", "Its `display_sleeper` part says whether a display sleeper is running",
                       "whose leases start no display sleeper", "settings.json"):
            self.assertIn(phrase, capture)
        agents = " ".join((SCRIPTS_DIR.parent / "AGENTS.md").read_text().split())
        self.assertIn("display sleeper", agents)


GATHER_SCALE = 10.0


class WakeGateTests(unittest.TestCase):
    """WP21.1: a lease wakes a sleeping panel itself, through the wake gate, and leases that find it asleep gather and
    start together on one wake. The panel, its wake and cycle, Screen Sharing and the lease's gathering clock are
    faked in a state folder of the test's own (the clock runs ten times faster), so no test wakes a real display."""

    def rig(self, gather_s=60, **world):
        base = time.time()
        rig = Rig(self, TEST_GATHER_CLOCK=f"{base:.6f}:{GATHER_SCALE}")
        rig.base = base
        state = rig.state / "display-sleeper"
        state.mkdir(parents=True)
        # The owner is at the Mac, so the leases' own sleeper never sleeps the faked panel.
        faked = sleeper_world(**{"panel": {"online": True, "asleep": True}, "record_reads": True, "idle_s": 0.0,
                                 **world})
        faked.pop("last_input")
        display_sleeper.paths(state)["world"].write_text(json.dumps(faked))
        display_sleeper.paths(state)["settings"].write_text(json.dumps({"gather_s": gather_s}))
        rig.sleeper = state
        return rig

    def real(self, rig, fake):
        """The real time at which the gathering clock read ``fake``."""
        return rig.base + (fake - rig.base) / GATHER_SCALE

    def world(self, rig):
        return json.loads(display_sleeper.paths(rig.sleeper)["world"].read_text())

    def edit(self, rig, **changes):
        world = self.world(rig)
        world.update(changes)
        partial = display_sleeper.paths(rig.sleeper)["world"].with_suffix(".edit")
        partial.write_text(json.dumps(world))
        partial.replace(display_sleeper.paths(rig.sleeper)["world"])

    def events(self, rig, kind=None):
        path = display_sleeper.paths(rig.sleeper)["events"]
        rows = [json.loads(line) for line in path.read_text().splitlines() if line.strip()] if path.exists() else []
        return [row for row in rows if kind is None or row["event"] == kind]

    def finish(self, *runs):
        for run in runs:
            run.release()
        for run in runs:
            self.assertEqual(run.wait(), 0, run.text())

    def test_wake_gate_1_a_lease_finding_the_panel_asleep_wakes_it_once_inside_the_gate_and_starts_once_lit(self):
        rig = self.rig(gather_s=0)
        run = rig.launch("lease")
        ready = run.ready()
        record = run.held()
        wakes = self.events(rig, "wake")
        self.assertEqual(len(wakes), 1, wakes)
        self.assertEqual(wakes[0]["name"], "Thrum lease wake", "declared under Thrum's name")
        self.assertEqual(wakes[0]["pid"], run.proc.pid)
        self.assertTrue(wakes[0]["gate_held"], "the wake is made inside the gate")
        self.assertTrue(wakes[0]["lit"])
        self.assertLess(wakes[0]["unix"], record["t"], "the command starts only after the panel reports lit")
        reads = [row for row in self.events(rig, "panel") if row["pid"] == run.proc.pid]
        self.assertTrue(reads and all(row["gate_held"] for row in reads), "every reading of the panel is in the gate")
        self.assertTrue(reads[0]["asleep"], "the first reading found it asleep")
        self.assertTrue(ready["sleep_assertion"], "the helper's assertion is active at ready")
        released = self.events(rig, "wake_released")
        self.assertEqual([row["assertion"] for row in released], [wakes[0]["assertion"]])
        self.assertLess(released[0]["unix"], record["t"])
        self.assertEqual(self.world(rig)["wake_assertions"], [], "no declaration of the lease's remains")
        until(lambda: not display_sleeper.gate_held(rig.sleeper), "the gate free once the helper is ready")
        self.assertEqual((ready["panel"]["panel"], ready["panel"]["woke"], ready["panel"]["wakes"]),
                         ("asleep", True, 1))
        self.assertFalse(self.world(rig)["panel"]["asleep"])
        source = (SCRIPTS_DIR / "background_launch.py").read_text()
        lease = source[source.index("def virtual_display("):source.index("class DisplayDeferred")]
        block = lease[lease.index("with wake_gate():"):lease.index("lease_deadline = ")]
        self.assertLess(block.index("panel_for_start("), block.index("_acquire(binary"))
        self.assertLess(block.index("_transfer_grant(ours"), block.index("woken.release(assertion)"))
        self.finish(run)

    def test_wake_gate_2_a_lease_finding_the_panel_lit_makes_no_wake_and_waits_for_no_gather(self):
        rig = self.rig(panel={"online": True, "asleep": False})
        started = time.time()
        run = rig.launch("lease")
        ready = run.ready()
        record = run.held()
        self.assertEqual(self.events(rig, "wake"), [])
        self.assertEqual((ready["panel"]["panel"], ready["waited_s"], ready["panel"]["woke"]), ("lit", 0.0, False))
        self.assertLess(record["t"] - started, 60 / GATHER_SCALE / 2, "no gather time passed")
        self.assertEqual(display_sleeper.gathering(rig.sleeper), [])
        self.finish(run)

    def test_wake_gate_3_a_panel_dark_after_a_wake_is_cycled_and_woken_again_or_the_lease_ends_75(self):
        rig = self.rig(gather_s=0, wake="lit_after_cycle")
        run = rig.launch("cycled")
        ready = run.ready()
        run.held()
        self.assertEqual([row["event"] for row in self.events(rig) if row["event"] in ("wake", "cycle")],
                         ["wake", "cycle", "wake"])
        self.assertEqual((ready["panel"]["wakes"], ready["panel"]["cycled"]), (2, True))
        self.finish(run)

        rig = self.rig(gather_s=0, wake="dark")
        run = rig.launch("dark")
        self.assertEqual(run.wait(), 75, run.text())
        self.assertEqual([row["event"] for row in self.events(rig) if row["event"] in ("wake", "cycle")],
                         ["wake", "cycle", "wake"])
        deferred = run.row("deferred")
        self.assertEqual(deferred["operation"], "wake the built-in panel")
        self.assertIn("built-in panel", deferred["reason"])
        self.assertIsNone(rig.record("dark"), "its command never started")
        self.assertIsNone(run.row("ready"))
        self.assertEqual(self.world(rig)["wake_assertions"], [], "no declaration of its own remains")
        self.assertEqual(len(self.events(rig, "wake_released")), 2)
        status = rig.status()
        self.assertTrue(status is None or all(row["state"] == "free" for row in status["areas"]), status)
        self.assertEqual(rig.host_log("granted"), [], "it asked for no area")
        self.assertFalse(display_sleeper.gate_held(rig.sleeper))
        self.assertEqual(display_sleeper.gathering(rig.sleeper), [])

    def test_wake_gate_4_two_leases_asking_twenty_seconds_apart_start_together_sixty_seconds_after_the_first(self):
        rig = self.rig(gather_s=60)
        first = rig.launch("first")
        until(lambda: display_sleeper.gathering(rig.sleeper), "the first lease waiting")
        time.sleep(20 / GATHER_SCALE)
        second = rig.launch("second")
        one, two = first.ready(seconds=40), second.ready(seconds=40)
        a, b = first.held(), second.held()
        p1, p2 = one["panel"], two["panel"]
        self.assertEqual(p1["anchor"], p1["asked"], "the first lease's gather counts from its own asking")
        self.assertEqual(p2["anchor"], p1["asked"], "the second's counts from the first's")
        self.assertTrue(15 <= p2["asked"] - p1["asked"] <= 30, (p1, p2))
        self.assertEqual((p1["starts_by"], p2["starts_by"]), (p1["asked"] + 60, p1["asked"] + 60))
        self.assertTrue(60 <= one["waited_s"] <= 60 + 2 * GATHER_SCALE * 0.25, one["waited_s"])
        self.assertTrue(abs((p2["asked"] + two["waited_s"]) - (p1["asked"] + one["waited_s"])) <= GATHER_SCALE * 0.5)
        first_start = a["t"] - self.real(rig, p1["asked"])
        self.assertTrue(60 / GATHER_SCALE <= first_start <= 60 / GATHER_SCALE + 1.5, first_start)
        self.assertLess(abs(a["t"] - b["t"]), 1.0, "the two commands start at the same moment")
        wakes = self.events(rig, "wake")
        self.assertEqual(len(wakes), 1, "one wake for the two")
        self.assertEqual(sorted([p1["woke"], p2["woke"]]), [False, True])
        self.finish(first, second)

    def test_wake_gate_5_leases_start_as_soon_as_one_waits_for_each_run_area(self):
        rig = self.rig(gather_s=60)
        started = time.time()
        runs = [rig.launch(f"area{index}") for index in range(len(display_host.AREAS))]
        readies = [run.ready(seconds=40) for run in runs]
        records = [run.held() for run in runs]
        self.assertLess(max(record["t"] for record in records) - started, 60 / GATHER_SCALE * 0.75,
                        "they started well before the gather time")
        self.assertIn("areas", [ready["panel"]["started_by"] for ready in readies])
        self.assertEqual(len(self.events(rig, "wake")), 1)
        self.assertEqual(len({ready["area"] for ready in readies}), len(runs))
        self.finish(*runs)

    def test_wake_gate_6_waiting_leases_start_when_anything_else_lights_the_panel_with_no_wake_of_their_own(self):
        rig = self.rig(gather_s=60)
        runs = [rig.launch("one"), rig.launch("two")]
        until(lambda: len(display_sleeper.gathering(rig.sleeper)) == 2, "two leases waiting")
        lit_at = time.time()
        self.edit(rig, panel={"online": True, "asleep": False})
        readies = [run.ready() for run in runs]
        records = [run.held() for run in runs]
        self.assertLess(max(record["t"] for record in records) - lit_at, 60 / GATHER_SCALE / 2)
        self.assertEqual(self.events(rig, "wake"), [])
        self.assertEqual([ready["panel"]["started_by"] for ready in readies], ["lit", "lit"])
        self.assertEqual([ready["panel"]["woke"] for ready in readies], [False, False])
        self.finish(*runs)

    def test_wake_gate_7_with_the_gather_time_at_0_a_lease_wakes_and_starts_at_once(self):
        rig = self.rig(gather_s=0)
        started = time.time()
        run = rig.launch("lease")
        ready = run.ready()
        record = run.held()
        self.assertLess(ready["waited_s"], 1.0, ready["panel"])
        self.assertLess(record["t"] - started, 60 / GATHER_SCALE / 2)
        self.assertEqual(len(self.events(rig, "wake")), 1)
        self.finish(run)

    def test_wake_gate_8_a_leases_limit_counts_from_its_start_and_its_receipt_says_how_long_it_waited(self):
        rig = self.rig(gather_s=60)
        run = rig.launch("limited", args=("--limit", "3"))
        ready = run.ready(seconds=40)
        record = run.held()
        self.assertTrue(60 <= ready["waited_s"] <= 65, ready)
        self.assertEqual(ready["panel"]["waited_s"], ready["waited_s"])
        waited_real = record["t"] - self.real(rig, ready["panel"]["asked"])
        self.assertGreater(waited_real, 3, "it waited longer than its limit before it started")
        self.assertTrue(2.5 <= ready["lease_deadline"] - record["t"] <= 3.0, (ready["lease_deadline"], record["t"]))
        self.assertEqual(run.wait(), background_launch.LEASE_ENDED_EXIT, run.text())
        ended = time.time()
        self.assertGreater(ended - record["t"], 2.5, "the limit ran from the start, not from the asking")
        self.assertEqual(run.row("released")["reason"], "limit")

    def test_wake_gate_9_a_waiting_lease_interrupted_or_whose_run_is_gone_leaves_and_the_others_start_on_time(self):
        rig = self.rig(gather_s=60)
        interrupted = rig.launch("interrupted")
        until(lambda: display_sleeper.gathering(rig.sleeper), "the first lease waiting")
        anchor = display_sleeper.gathering(rig.sleeper)[0]["asked"]
        parent = ("import subprocess, sys\n"
                  "launcher = subprocess.Popen(sys.argv[2:], stderr=open(sys.argv[1], 'w'))\n"
                  "print(launcher.pid, flush=True)\n"
                  "import time; time.sleep(600)\n")
        log = rig.dir / "orphan.log"
        proc = subprocess.Popen([sys.executable, "-c", parent, str(log), sys.executable,  # noqa: SIM115
                                 str(rig.dir / "launcher_driver.py"), "--", sys.executable, str(rig.dir / "hold.py"),
                                 "orphan", str(rig.dir)],
                                env=rig.env, stdout=subprocess.PIPE, text=True, start_new_session=True)
        rig.runs.append(Run(rig, "orphan-parent", proc, log))
        orphan = int(proc.stdout.readline())
        stays = rig.launch("stays")
        until(lambda: len(display_sleeper.gathering(rig.sleeper)) == 3, "three leases waiting")
        os.kill(interrupted.proc.pid, signal.SIGTERM)
        proc.kill()
        proc.wait(timeout=5)
        self.assertEqual(interrupted.wait(), background_launch.LEASE_ENDED_EXIT, interrupted.text())
        self.assertIn("lease ended: signal", interrupted.text())
        until(lambda: not alive(orphan), "the orphaned lease's end")
        self.assertIn("lease ended: run_gone", log.read_text())
        until(lambda: len(display_sleeper.gathering(rig.sleeper)) == 1, "one lease left waiting")
        ready = stays.ready(seconds=40)
        record = stays.held()
        self.assertEqual(ready["panel"]["anchor"], anchor, "the one left still counts from the first's asking")
        self.assertEqual(ready["panel"]["starts_by"], anchor + 60)
        start = record["t"] - self.real(rig, anchor)
        self.assertTrue(60 / GATHER_SCALE <= start <= 60 / GATHER_SCALE + 1.5, start)
        self.assertIsNone(rig.record("interrupted"))
        self.assertIsNone(rig.record("orphan"))
        self.assertEqual(len(self.events(rig, "wake")), 1)
        self.finish(stays)

    def test_wake_gate_10_a_nested_lease_and_one_under_screen_sharing_or_with_no_panel_neither_wake_nor_wait(self):
        rig = self.rig(gather_s=60)
        nested = rig.launch("nested", env={"THRUM_DISPLAY": "Thrum Shared Display#area=1:0,0,960,540",
                                           "THRUM_VIRTUAL_DISPLAY_ID": str(FAKE_ID)})
        started = time.time()
        record = nested.held()
        self.assertLess(record["t"] - started, 60 / GATHER_SCALE / 2)
        self.assertIsNone(nested.row("ready"), "a nested lease asks for nothing")
        self.finish(nested)
        for name, world, panel in (("sharing", {"screen_sharing": True}, "screen_sharing"),
                                   ("no-panel", {"panel": {"online": False, "asleep": None}}, "absent")):
            rig = self.rig(gather_s=60, **world)
            started = time.time()
            run = rig.launch(name)
            ready = run.ready()
            record = run.held()
            self.assertEqual((ready["panel"]["panel"], ready["waited_s"]), (panel, 0.0), name)
            self.assertLess(record["t"] - started, 60 / GATHER_SCALE / 2, name)
            self.assertEqual(self.events(rig, "wake"), [], name)
            self.finish(run)

    def test_wake_gate_11_the_status_command_prints_the_gather_time_and_the_leases_waiting(self):
        rig = self.rig(gather_s=60)
        runs = [rig.launch("one"), rig.launch("two")]
        until(lambda: len(display_sleeper.gathering(rig.sleeper)) == 2, "two leases waiting")
        shown = rig.report()["display_sleeper"]
        self.assertEqual(shown["gather_s"], 60)
        waiting = shown["leases_waiting"]
        self.assertEqual(sorted(row["pid"] for row in waiting), sorted(run.proc.pid for run in runs))
        self.assertTrue(all(row["starts_by"] == waiting[0]["anchor"] + 60 for row in waiting), waiting)
        for run in runs:
            run.ready(seconds=40)
        self.assertEqual(rig.report()["display_sleeper"]["leases_waiting"], [])
        self.finish(*runs)

    def test_wake_gate_documented(self):
        capture = " ".join((SCRIPTS_DIR.parent / "docs/CAPTURE.md").read_text().split())
        agents = " ".join((SCRIPTS_DIR.parent / "AGENTS.md").read_text().split())
        for text in (capture, agents):
            for phrase in ("wakes nothing itself", "gather time", "gather_s", "leases_waiting"):
                self.assertIn(phrase, text)


NIGHT_BASE = datetime.datetime(2026, 12, 20, 1, 0, 0, tzinfo=datetime.timezone(datetime.timedelta(hours=1)))
LEASE_ROW = ("virtual-display", "NoDisplaySleepAssertion", "Thrum shared display lease")


def night_log(rows):
    """A power log in ``pmset -g log``'s own form from (second, text) rows; text is "on", "off" or an assertion
    (pid, process, action, type, name, id, flags)."""
    lines = []
    for second, row in rows:
        stamp = (NIGHT_BASE + datetime.timedelta(seconds=second)).strftime("%Y-%m-%d %H:%M:%S %z")
        if row in ("on", "off"):
            lines.append(f"{stamp} Notification        \tDisplay is turned {row}                    \t          ")
        elif isinstance(row, str):
            lines.append(f"{stamp} Assertions          \tSummary- [System: {row}] Using AC(Charge: 77)          ")
        else:
            pid, process, action, kind, name, ident, flags = row
            lines.append(f"{stamp} Assertions          \tPID {pid}({process}) {action} {kind} \"{name}\" 00:00:00  "
                         f"id:0x0x{ident} [System: {flags}]          ")
    return "\n".join(lines) + "\n"


class NightReportTests(unittest.TestCase):
    """WP20.2: the night report, on made-up power logs and on the tracked extract of 18 December 2026."""

    def report(self, rows, start=0, end=3600, margin=30.0):
        directory = Path(tempfile.mkdtemp(prefix="wp20-night-"))
        self.addCleanup(shutil.rmtree, directory, True)
        log = directory / "pmset.log"
        log.write_text(night_log(rows))
        at = lambda second: (NIGHT_BASE + datetime.timedelta(seconds=second)).isoformat()
        result = subprocess.run([sys.executable, str(SCRIPTS_DIR / "night_report.py"), "--log", str(log), "--from",
                                 at(start), "--to", at(end), "--margin", str(margin), "--json"], capture_output=True,
                                text=True, timeout=60)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    @staticmethod
    def lease(second, action, flags, ident="5001"):
        return second, (51595, *LEASE_ROW[:1], action, LEASE_ROW[1], LEASE_ROW[2], ident, flags)

    def test_night_report_1_lit_only_under_a_lease_and_asleep_30_seconds_after_holds(self):
        row = self.report([(0, "PrevIdle"), (0, "off"), (600, "on"), self.lease(600, "Created", "PrevIdle PrevDisp"),
                           self.lease(1800, "ClientDied", "PrevIdle"), (1830, "off")])
        self.assertTrue(row["holds"], row)
        self.assertEqual((row["on_s"], row["held_s"]), (1230, 1200))
        self.assertEqual(row["held_by_h"], {"Thrum's leases": round(1200 / 3600, 3)})
        self.assertEqual(row["by_name"], {"Thrum's leases": ["Thrum shared display lease"]})
        self.assertEqual((row["turned_on"], row["lit_with_no_cause_s"], row["longest_no_cause_s"]), (1, 30, 30))

    def test_night_report_2_ten_minutes_lit_after_a_lease_does_not_hold_and_is_named(self):
        row = self.report([(0, "PrevIdle"), (0, "off"), (600, "on"), self.lease(600, "Created", "PrevIdle PrevDisp"),
                           self.lease(1200, "ClientDied", "PrevIdle"), (1800, "off")])
        self.assertFalse(row["holds"], row)
        self.assertEqual(row["longest_no_cause_s"], 600)
        self.assertEqual(row["longest_no_cause_began"], (NIGHT_BASE + datetime.timedelta(seconds=1200)).astimezone()
                         .isoformat(timespec="seconds"))
        self.assertEqual(row["stretches_over_limit"], 1)

    def test_night_report_3_ten_minutes_lit_after_a_caffeinate_wake_does_not_hold(self):
        wake = lambda second, action, flags: (second, (43292, "caffeinate", action, "UserIsActive",
                                                       "caffeinate command-line tool", "9001", flags))
        row = self.report([(0, "PrevIdle"), (0, "off"), wake(600, "Created", "PrevIdle DeclUser"), (600, "on"),
                           wake(603, "TimedOut", "PrevIdle DeclUser"), (603, "PrevIdle"), (1203, "off")])
        self.assertFalse(row["holds"], row)
        self.assertEqual(row["held_by_h"], {"other tools": round(3 / 3600, 3)})
        self.assertEqual(row["by_name"], {"other tools": ["caffeinate"]})
        self.assertEqual(row["longest_no_cause_s"], 600)

    def test_night_report_4_time_lit_under_the_owner_input_is_the_owners(self):
        owner = lambda second, action, flags: (second, (652, "WindowServer", action, "UserIsActive",
                                                        "com.apple.iohideventsystem.queue.tickle serviceID:1 product:"
                                                        "Apple Internal Keyboard / Trackpad eventType:3", "9002", flags))
        row = self.report([(0, "PrevIdle"), (0, "off"), owner(600, "Created", "PrevIdle DeclUser"), (600, "on"),
                           owner(1800, "Summary", "PrevIdle DeclUser"), (2400, "PrevIdle"), (2420, "off")])
        self.assertTrue(row["holds"], row)
        self.assertEqual(row["held_by_h"], {"the owner's input": 0.5})
        self.assertEqual(row["lit_with_no_cause_s"], 20)
        self.assertEqual(row["by_name"], {}, "the owner's device is not named")

    def test_night_report_5_a_listed_assertion_without_the_state_is_no_cause(self):
        stale = lambda second, action, flags: (second, (661, "coreaudiod", action, "PreventUserIdleDisplaySleep",
                                                        "com.apple.audio.context217.preventuseridledisplaysleep",
                                                        "5002", flags))
        row = self.report([(0, "PrevIdle"), (0, "on"), stale(10, "Created", "PrevIdle"),
                           stale(10, "Summary", "PrevIdle"), (1000, "off")])
        self.assertFalse(row["holds"], row)
        self.assertEqual(row["held_s"], 0)
        self.assertEqual(row["lit_with_no_cause_s"], 1000)

    def test_night_report_6_a_display_on_at_either_edge_is_counted_from_and_to_the_edges(self):
        rows = [(0, "PrevIdle"), (0, "on"), self.lease(10, "Created", "PrevIdle PrevDisp"),
                self.lease(3000, "ClientDied", "PrevIdle"), (3020, "off"), (5000, "on"),
                self.lease(5000, "Created", "PrevIdle PrevDisp", "5003")]
        row = self.report(rows, start=1000, end=6000)
        self.assertEqual(row["on_s"], 2020 + 1000)
        self.assertEqual(row["held_s"], 2000 + 1000, row)
        self.assertEqual((row["turned_on"], row["lit_with_no_cause_s"]), (1, 20))
        self.assertTrue(row["holds"])
        # With no notice before the window, the first notice inside it says what the display was at the start.
        row = self.report(rows[2:], start=1000, end=6000)
        self.assertEqual(row["on_s"], 3020)

    def test_night_report_the_night_of_18_december_does_not_hold(self):
        fixture = SCRIPTS_DIR.parent / "tests/fixtures/platform-runtime-mac/power-log-night-20261218.jsonl"
        result = subprocess.run([sys.executable, str(SCRIPTS_DIR / "night_report.py"), "--log", str(fixture),
                                 "--from", "2026-12-18T22:00:00+01:00", "--to", "2026-12-19T06:40:00+01:00",
                                 "--margin", "30", "--json"], capture_output=True, text=True, timeout=60)
        self.assertEqual(result.returncode, 0, result.stderr)
        row = json.loads(result.stdout)
        self.assertFalse(row["holds"])
        self.assertGreater(row["lit_with_no_cause_h"], 1.0)
        self.assertGreater(row["longest_no_cause_s"], 240)
        self.assertGreater(row["held_by_h"]["Thrum's leases"], 2.0)
        events = [json.loads(line) for line in fixture.read_text().splitlines()]
        self.assertTrue(all({"t", "kind"} <= set(event) for event in events))
        self.assertTrue(all("system" in event for event in events if event["kind"] in ("state", "assertion")))
        classes = {event["class"] for event in events if event["kind"] == "assertion"}
        self.assertLessEqual(classes, {"lease", "sitting", "display hold", "thrum", "tool", "owner", "app"})
        kept = {event.get("name") for event in events if event["kind"] == "assertion" and event.get("name")}
        self.assertEqual(kept, {"Thrum shared display lease", "caffeinate"}, "no other app's name is kept")
        self.assertTrue(all("name" not in event for event in events if event.get("class") in ("app", "owner")))
        self.assertNotIn("Chrome", fixture.read_text())


class SystemReportTests(unittest.TestCase):
    """WP17: Mac power, process and log readers decode raw stdout/stderr with UTF-8 replacement."""

    @staticmethod
    def _emit_bytes(expected_prefix, stdout_bytes, stderr_bytes=b"", returncode=0):
        real_run = subprocess.run

        def fake_run(args, *positional, **kwargs):
            if list(args[:len(expected_prefix)]) != list(expected_prefix):
                raise AssertionError(f"unexpected command {args!r}, expected prefix {expected_prefix!r}")
            emitter = (
                "import sys; "
                f"sys.stdout.buffer.write({stdout_bytes!r}); "
                f"sys.stderr.buffer.write({stderr_bytes!r}); "
                f"sys.exit({returncode!r})"
            )
            return real_run([sys.executable, "-c", emitter], *positional, **kwargs)

        return fake_run

    def test_assertion_readers_return_only_requested_pid_with_malformed_bytes(self):
        import check_background_windows

        stdout = (
            b"2026-12-14 12:00:00 +0000\n"
            b"Listed by owning process:\n"
            b"   pid 111(App\xa5Name): [0x00000001] 00:01:00 PreventUserIdleDisplaySleep named: \"Other \xa5 Hold\"\n"
            b"   pid 4242(virtual-display): [0x00000002] 00:00:05 PreventUserIdleDisplaySleep named: \"Lease \xff Hold\"\n"
            b"   pid 9999(Other): [0x00000003] 00:00:01 PreventUserIdleSystemSleep named: \"After\"\n"
        )
        stderr = b"pmset stderr noise \xa5\xff\n"
        fake = self._emit_bytes(["/usr/bin/pmset", "-g", "assertions"], stdout, stderr)

        with mock.patch.object(subprocess, "run", side_effect=fake):
            idle_rows = assertions_owned_by([4242])
        with mock.patch.object(check_background_windows.subprocess, "run", side_effect=fake):
            helper_rows = check_background_windows.helper_assertions(4242)
            owned_rows = check_background_windows.owned_assertions({4242})

        for rows in (idle_rows, helper_rows, owned_rows):
            self.assertEqual(len(rows), 1, rows)
            self.assertIn("pid 4242(virtual-display)", rows[0])
            self.assertIn("Lease \ufffd Hold", rows[0])
            self.assertNotIn("pid 111", rows[0])

    def test_assertion_readers_return_empty_for_unrelated_malformed_assertion(self):
        import check_background_windows

        stdout = (
            b"Listed by owning process:\n"
            b"   pid 111(App\xa5Name): [0x00000001] 00:01:00 PreventUserIdleDisplaySleep named: \"Other \xa5 Hold\"\n"
        )
        stderr = b"pmset warning \xa5\n"
        fake = self._emit_bytes(["/usr/bin/pmset", "-g", "assertions"], stdout, stderr)

        with mock.patch.object(subprocess, "run", side_effect=fake):
            self.assertEqual(assertions_owned_by([4242]), [])
        with mock.patch.object(check_background_windows.subprocess, "run", side_effect=fake):
            self.assertEqual(check_background_windows.helper_assertions(4242), [])
            self.assertEqual(check_background_windows.owned_assertions({4242}), [])

    def test_wake_check_finds_outside_user_activity_with_malformed_bytes(self):
        import check_background_windows

        since = datetime.datetime(2026, 12, 14, 12, 0, 0, tzinfo=datetime.timezone.utc)
        stdout = (
            b"2026-12-14 11:59:59 +0000 Assertions PID 10(Old\xa5App) Created UserIsActive \"Before\"\n"
            b"2026-12-14 12:00:01 +0000 Assertions PID 20(Noise\xa5App) Created PreventUserIdleSystemSleep \"Noise \xff\"\n"
            b"2026-12-14 12:00:02 +0000 Assertions PID 30(virtual-display) Created UserIsActive \"Thrum shared display lease \xa5\"\n"
            b"2026-12-14 12:00:03 +0000 Assertions PID 40(WindowServer) Created UserIsActive \"HID \xa5 Activity\"\n"
        )
        stderr = b"pmset log warning \xa5\xff\n"
        fake = self._emit_bytes(["/usr/bin/pmset", "-g", "log"], stdout, stderr)

        with mock.patch.object(check_background_windows.subprocess, "run", side_effect=fake):
            wakes = check_background_windows.outside_wakes(since)

        self.assertEqual(len(wakes), 1, wakes)
        self.assertIn("Created UserIsActive", wakes[0])
        self.assertIn("HID \ufffd Activity", wakes[0])

    def test_process_scan_finds_foreign_helper_with_malformed_bytes(self):
        import check_background_windows

        own_tmp = str(check_background_windows.ROOT / "tmp/virtual-display/virtual-display").encode("utf-8")
        own_state = str(background_launch.state_directory() / "virtual-display").encode("utf-8")
        stdout = (
            b"  101 /Applications/Bad\xa5App.app/Contents/MacOS/Bad\xffApp --flag\n"
            + b"  202 " + own_tmp + b" lease 1\n"
            + b"  203 " + own_state + b" display 2\n"
            + b" 9001 /other/checkout/tmp/virtual-display/virtual-display lease arg-\xa5\n"
            + b" 9002 /usr/bin/tail -f /tmp/log-\xff.txt\n"
        )
        stderr = b"ps stderr \xa5\xff\n"
        fake = self._emit_bytes(["/bin/ps", "-axww", "-o", "pid=,command="], stdout, stderr)

        with mock.patch.object(check_background_windows.subprocess, "run", side_effect=fake):
            found = check_background_windows.foreign_helpers()

        self.assertEqual(
            found,
            [{"pid": 9001, "command": "/other/checkout/tmp/virtual-display/virtual-display lease arg-\ufffd"}],
        )

    def test_input_idle_seconds_survives_malformed_bytes(self):
        import check_background_windows

        stdout = (
            b"  | \"Bad\xa5Property\" = \"value\xff\"\n"
            b"  | \"HIDIdleTime\" = 12000000000\n"
        )
        stderr = b"ioreg stderr \xa5\n"
        fake = self._emit_bytes(["/usr/sbin/ioreg", "-c", "IOHIDSystem", "-d", "4"], stdout, stderr)

        with mock.patch.object(check_background_windows.subprocess, "run", side_effect=fake):
            self.assertEqual(check_background_windows.input_idle_seconds(), 12.0)

    def test_colorsync_reading_counts_in_window_requests_with_malformed_bytes(self):
        now = 1_797_250_000.5

        def stamp(offset_s):
            return datetime.datetime.fromtimestamp(now - offset_s).strftime("%Y-%m-%d %H:%M:%S.%f").encode("ascii")

        stdout = (
            b"Timestamp               Ty Process[PID:TID]\n"
            + stamp(25.0) + b" Df colorsync.displayservices[80:1] XPC_DISPLAY_INFO_REQUEST old\n"
            + stamp(5.0) + b" Df colorsync.displayservices[80:1] unrelated \xa5 message\n"
            + stamp(4.0) + b" Df colorsync.displayservices[80:1] XPC_DISPLAY_INFO_REQUEST from Bad\xa5App\xff\n"
            + stamp(2.0) + b" Df colorsync.displayservices[80:1] XPC_DISPLAY_INFO_REQUEST clean\n"
        )
        stderr = b"log stderr \xa5\xff\n"
        fake = self._emit_bytes(["/usr/bin/log", "show"], stdout, stderr)

        with (mock.patch.object(display_host.time, "time", return_value=now),
              mock.patch.object(display_host.subprocess, "run", side_effect=fake)):
            reading = display_host.colorsync_reading(window=10)

        self.assertEqual(reading["requests"], 2)
        self.assertEqual(reading["value"], 0.2)

    def test_colorsync_reading_nonzero_exit_still_raises_unavailable_with_malformed_stderr(self):
        stderr = b"log failure \xa5\xff detail\n"
        fake = self._emit_bytes(["/usr/bin/log", "show"], b"", stderr, returncode=1)

        with mock.patch.object(display_host.subprocess, "run", side_effect=fake):
            with self.assertRaises(display_host.ReadingUnavailable) as raised:
                display_host.colorsync_reading(window=10)

        self.assertIn("log show exited 1", str(raised.exception))
        self.assertIn("detail", str(raised.exception))



if __name__ == "__main__":
    unittest.main()
