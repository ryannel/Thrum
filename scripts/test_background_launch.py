#!/usr/bin/env python3
"""CPU tests for the shared virtual display: scripts/background_launch.py leases, scripts/display_host.py
and the helper in scripts/virtual_display.m. No test creates a display: the host's display child and its
display-list query are replaced by fakes, and the real helper creates none."""

import atexit
from contextlib import ExitStack, redirect_stderr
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
import display_host  # noqa: E402

FAKE_ID = 4242
KNOWN_UUID = "C3BD1722-E9CE-4CD4-9ACC-4115902043E2"

# The host's display child, faked: it checks it holds the host's lock as the real one does,
# records what it was asked, and holds its "display" until the host closes its input.
FAKE_DISPLAY = """
import fcntl, json, os, sys, time
def log(event, **extra):
    with open(os.environ['TEST_EVENTS'], 'a') as f:
        f.write(json.dumps({'event': event, 'pid': os.getpid(), 'ppid': os.getppid(), 't': time.time(), **extra}) + '\\n')
fcntl.flock(int(sys.argv[2]), fcntl.LOCK_EX | fcntl.LOCK_NB)
log('create', argv=sys.argv[1:], display_id=%d)
print(json.dumps({'result': 'ready', 'display_id': %d, 'uuid': os.environ.get('TEST_UUID', '%s'),
                  'name': 'Thrum Shared Display', 'display_pid': os.getpid()}), flush=True)
sys.stdin.read()
time.sleep(float(os.environ.get('TEST_REMOVE_DELAY', '0')))
log('remove', display_id=%d)
""" % (FAKE_ID, FAKE_ID, KNOWN_UUID, FAKE_ID)

# The host's display-list query, faked: it answers, or hangs like a wedged Mac.
FAKE_SCREENS = """
import json, os, time
with open(os.environ['TEST_EVENTS'], 'a') as f:
    f.write(json.dumps({'event': 'query', 'pid': os.getpid(), 't': time.time()}) + '\\n')
time.sleep(float(os.environ.get('TEST_QUERY_SLEEP', '0')))
print(json.dumps({'screens': [{'id': 1, 'name': 'Built-in Retina Display'},
                              {'id': %d, 'name': 'Thrum Shared Display'}]}))
""" % FAKE_ID

HOST_DRIVER = """
import os, sys
sys.path.insert(0, %r)
import display_host
here = os.path.dirname(os.path.abspath(__file__))
display_host.display_command = lambda binary, fd: [sys.executable, os.path.join(here, 'fake_display.py'), 'display', str(fd)]
display_host.screens_command = lambda binary: [sys.executable, os.path.join(here, 'fake_screens.py')]
for name in ('IDLE', 'QUERY_TIMEOUT', 'PROTOCOL'):
    if 'TEST_HOST_' + name in os.environ:
        setattr(display_host, name, type(getattr(display_host, name))(float(os.environ['TEST_HOST_' + name])))
sys.exit(display_host.main(sys.argv[1:]))
""" % str(SCRIPTS_DIR)

LAUNCHER_DRIVER = """
import os, sys
from pathlib import Path
sys.path.insert(0, %r)
import background_launch
here = os.path.dirname(os.path.abspath(__file__))
state = Path(os.environ['TEST_STATE'])
background_launch.state_directory = lambda: state
background_launch._compile_helper = lambda directory: Path(os.environ['TEST_HELPER'])
background_launch._host_command = lambda binary: [sys.executable, os.path.join(here, 'host_driver.py'),
    '--binary', str(binary), '--state', str(state), '--checkout', 'test-host-checkout']
if 'TEST_AREA_WAIT' in os.environ:
    background_launch.AREA_WAIT = float(os.environ['TEST_AREA_WAIT'])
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
    state = subprocess.run(["/bin/ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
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
        test.addCleanup(self.close)
        self.state = self.dir / "state"
        self.events_path = self.dir / "events.jsonl"
        for name, text in (("fake_display.py", FAKE_DISPLAY), ("fake_screens.py", FAKE_SCREENS),
                           ("host_driver.py", HOST_DRIVER), ("launcher_driver.py", LAUNCHER_DRIVER),
                           ("hold.py", HOLD)):
            (self.dir / name).write_text(text)
        self.env = {key: value for key, value in os.environ.items()
                    if not key.startswith(("THRUM_", "TEST_")) and key != "ORCHESTRATE_ROLE"}
        self.env.update(THRUM_BACKGROUND="1", TEST_STATE=str(self.state), TEST_EVENTS=str(self.events_path),
                        TEST_HELPER=str(helper_binary()))
        self.env.update({"TEST_HOST_IDLE": "5", **env})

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
        return subprocess.Popen([sys.executable, str(self.dir / "host_driver.py"), "--binary", str(helper_binary()),
                                 "--state", str(self.state), "--checkout", "test-host-checkout", *args],
                                env={**self.env, **(env or {})}, stdin=subprocess.DEVNULL,
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)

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
        for pid in filter(None, pids):
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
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
        self.assertEqual(lost.returncode, 0)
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

    def test_08_the_host_exits_after_the_idle_minute_and_a_late_lease_gets_a_new_host(self):
        self.assertEqual(display_host.IDLE, 60)
        rig = Rig(self, TEST_HOST_IDLE="1.5", TEST_REMOVE_DELAY="1.0")
        first = rig.launch("first", sys.executable, "-c", "pass")
        self.assertEqual(first.wait(), 0, first.text())
        host_pid = first.row("ready")["host_pid"]
        released = time.time()
        time.sleep(.8)
        self.assertTrue(alive(host_pid), "the host left before the idle minute")
        self.assertFalse(rig.events("remove"))
        until(lambda: rig.host_log("idle_exit"), "the idle exit", seconds=5)
        self.assertGreaterEqual(rig.host_log("idle_exit")[0]["time"] - released, 1.4)
        # Arrives while the host removes its display and exits.
        late = rig.launch("late", sys.executable, "-c", "pass")
        self.assertEqual(late.wait(), 0, late.text())
        self.assertNotEqual(late.row("ready")["host_pid"], host_pid)
        creates, removes = rig.events("create"), rig.events("remove")
        self.assertEqual(len(creates), 2)
        self.assertLessEqual(removes[0]["t"], creates[1]["t"], "two displays existed at once")
        until(lambda: not alive(late.row("ready")["host_pid"]), "the second host's idle exit", seconds=6)
        self.assertFalse(display_host.paths(rig.state)["socket"].exists())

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
        rig = Rig(self, TEST_HOST_IDLE="0.2")
        record = display_host.paths(rig.state)["uuid"]
        for attempt in range(2):
            run = rig.launch(f"same{attempt}", sys.executable, "-c", "pass")
            self.assertEqual(run.wait(), 0, run.text())
            self.assertEqual(record.read_text().strip(), KNOWN_UUID)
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
            pid = int(subprocess.check_output(["/bin/ps", "-o", "ppid=", "-p", str(pid)], text=True))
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



if __name__ == "__main__":
    unittest.main()
