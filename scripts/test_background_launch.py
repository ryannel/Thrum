#!/usr/bin/env python3
"""CPU unit tests for scripts/background_launch.py virtual-display leases and Screen Sharing handling."""

from contextlib import redirect_stderr
import fcntl
import io
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import background_launch  # noqa: E402


SCREEN_SHARING_SCREENS = [
    {"id": 21, "name": background_launch.SCREEN_SHARING_DISPLAY_NAME, "builtin": False, "main": True},
]
PHYSICAL_SCREENS = [
    {"id": 1, "name": "Built-in Retina Display", "builtin": True, "main": True},
]


class FakePipe:
    def __init__(self, lines):
        self._lines = list(lines)
        self.closed = False

    def readline(self):
        return self._lines.pop(0) if self._lines else ""

    def read(self):
        rest = "".join(self._lines)
        self._lines.clear()
        return rest

    def close(self):
        self.closed = True


class FakeStdin:
    def __init__(self, on_close=None):
        self.closed = False
        self._on_close = on_close

    def close(self):
        self.closed = True
        if self._on_close is not None:
            self._on_close()


class FakeHelper:
    def __init__(self, ready_line, teardown_line="", rc=0, on_stdin_close=None):
        self.stdin = FakeStdin(on_stdin_close)
        lines = [ready_line + "\n"]
        if teardown_line:
            lines.append(teardown_line + "\n")
        self.stdout = FakePipe(lines)
        self._rc = rc
        self.wait_called = False

    def wait(self, timeout=None):
        self.wait_called = True
        return self._rc


def parse_stderr_json(buf):
    return [json.loads(line) for line in buf.getvalue().splitlines() if line.strip()]


class VirtualDisplayPolicyTests(unittest.TestCase):
    def _patch_env(self, *, screens_seq, online_seq, helper_factory, lock_path):
        screens_iter = iter(screens_seq)
        last_screens = screens_seq[-1]

        def fake_query_screens(_binary, **_kwargs):
            nonlocal last_screens
            try:
                last_screens = next(screens_iter)
            except StopIteration:
                pass
            return last_screens

        online_iter = iter(online_seq)
        last_online = online_seq[-1]

        def fake_online_displays():
            nonlocal last_online
            try:
                last_online = next(online_iter)
            except StopIteration:
                pass
            return set(last_online)

        def fake_run(cmd, *args, **kwargs):
            return subprocess.CompletedProcess(cmd, 0)

        def fake_select(rlist, wlist, xlist, timeout=None):
            return (rlist, [], [])

        return [
            mock.patch.object(sys, "platform", "darwin"),
            mock.patch.object(os, "setpgid"),
            mock.patch.object(background_launch, "_compile_helper", return_value=Path("/fake/virtual-display")),
            mock.patch.object(background_launch, "_query_screens", side_effect=fake_query_screens),
            mock.patch.object(background_launch, "online_displays", side_effect=fake_online_displays),
            mock.patch.object(background_launch, "_screen_sharing_lock_path", return_value=lock_path),
            mock.patch.object(background_launch, "REMOVAL_WAIT", 0.06),
            mock.patch.object(background_launch, "SCREEN_SHARING_REMOVAL_WAIT", 0.06),
            mock.patch.object(background_launch.subprocess, "run", side_effect=fake_run),
            mock.patch.object(background_launch.subprocess, "Popen", side_effect=helper_factory),
            mock.patch.object(background_launch.select, "select", side_effect=fake_select),
        ]

    def _run_with_patches(self, patches, fn):
        from contextlib import ExitStack
        with ExitStack() as stack:
            for p in patches:
                stack.enter_context(p)
            return fn()

    def test_physical_display_removed_emits_true(self):
        with tempfile.TemporaryDirectory() as tmp:
            lock_path = Path(tmp) / "slot.lock"
            captured_popen = {}

            def make_helper(cmd, **kwargs):
                captured_popen["kwargs"] = kwargs
                name = cmd[2]
                ready = json.dumps({"result": "ready", "name": name, "display_id": 41, "helper_pid": 9001})
                drained = json.dumps({"result": "drained", "display_id": 41, "drained": True})
                return FakeHelper(ready, drained, rc=0)

            screens_seq = [
                PHYSICAL_SCREENS,
                None,  # placeholder filled dynamically below
                PHYSICAL_SCREENS,
            ]

            def dynamic_query(_binary, **_kwargs):
                step = dynamic_query.calls
                dynamic_query.calls += 1
                if step == 0:
                    return PHYSICAL_SCREENS
                if step == 1:
                    return PHYSICAL_SCREENS + [{"id": 41, "name": dynamic_query.name, "builtin": False, "main": False}]
                return PHYSICAL_SCREENS

            dynamic_query.calls = 0
            dynamic_query.name = ""

            def make_helper_recording(cmd, **kwargs):
                dynamic_query.name = cmd[2]
                return make_helper(cmd, **kwargs)

            patches = self._patch_env(
                screens_seq=screens_seq,
                online_seq=[{1, 41}, {1}],
                helper_factory=make_helper_recording,
                lock_path=lock_path,
            )
            patches[3] = mock.patch.object(background_launch, "_query_screens", side_effect=dynamic_query)

            stderr = io.StringIO()

            def body():
                with redirect_stderr(stderr):
                    with background_launch.virtual_display({"THRUM_BACKGROUND": "1"}) as (child, receipt):
                        self.assertEqual(receipt["display_id"], 41)
                        self.assertEqual(child[background_launch.VIRTUAL_ID], "41")

            self._run_with_patches(patches, body)
            rows = parse_stderr_json(stderr)
            self.assertEqual(len(rows), 2)
            self.assertEqual(rows[0]["result"], "ready")
            self.assertEqual(rows[1]["result"], "released")
            self.assertTrue(rows[1]["removed"])
            self.assertNotIn("pass_fds", captured_popen["kwargs"])
            self.assertFalse(lock_path.exists())

    def test_physical_display_still_online_raises_runtime_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            lock_path = Path(tmp) / "slot.lock"

            def dynamic_query(_binary, **_kwargs):
                step = dynamic_query.calls
                dynamic_query.calls += 1
                if step == 1:
                    return PHYSICAL_SCREENS + [{"id": 42, "name": dynamic_query.name, "builtin": False, "main": False}]
                return PHYSICAL_SCREENS

            dynamic_query.calls = 0
            dynamic_query.name = ""

            def make_helper(cmd, **kwargs):
                dynamic_query.name = cmd[2]
                ready = json.dumps({"result": "ready", "name": cmd[2], "display_id": 42, "helper_pid": 9002})
                drained = json.dumps({"result": "drained", "display_id": 42, "drained": True})
                return FakeHelper(ready, drained, rc=0)

            patches = self._patch_env(
                screens_seq=[PHYSICAL_SCREENS],
                online_seq=[{1, 42}],
                helper_factory=make_helper,
                lock_path=lock_path,
            )
            patches[3] = mock.patch.object(background_launch, "_query_screens", side_effect=dynamic_query)

            stderr = io.StringIO()

            def body():
                with redirect_stderr(stderr):
                    with background_launch.virtual_display({"THRUM_BACKGROUND": "1"}):
                        pass

            with self.assertRaisesRegex(RuntimeError, "Display 42 is still online"):
                self._run_with_patches(patches, body)

    def test_screen_sharing_clean_exit_emits_removed_false_and_preserves_exit_codes(self):
        for expected_rc in (0, 7):
            with self.subTest(expected_rc=expected_rc):
                with tempfile.TemporaryDirectory() as tmp:
                    lock_path = Path(tmp) / "slot.lock"
                    captured_popen = {}

                    def dynamic_query(_binary, **_kwargs):
                        step = dynamic_query.calls
                        dynamic_query.calls += 1
                        if step == 1:
                            return SCREEN_SHARING_SCREENS + [
                                {"id": 50, "name": dynamic_query.name, "builtin": False, "main": False}
                            ]
                        return SCREEN_SHARING_SCREENS

                    dynamic_query.calls = 0
                    dynamic_query.name = ""

                    def make_helper(cmd, **kwargs):
                        captured_popen["kwargs"] = kwargs
                        dynamic_query.name = cmd[2]
                        ready = json.dumps({"result": "ready", "name": cmd[2], "display_id": 50, "helper_pid": 9010})
                        drained = json.dumps({"result": "drained", "display_id": 50, "drained": True})
                        return FakeHelper(ready, drained, rc=0)

                    patches = self._patch_env(
                        screens_seq=[SCREEN_SHARING_SCREENS],
                        online_seq=[{21, 50}],
                        helper_factory=make_helper,
                        lock_path=lock_path,
                    )
                    patches[3] = mock.patch.object(background_launch, "_query_screens", side_effect=dynamic_query)
                    patches.append(mock.patch.object(background_launch.subprocess, "call", return_value=expected_rc))
                    patches.append(mock.patch.object(sys, "argv", ["background_launch.py", "--", "fake-cmd"]))

                    stderr = io.StringIO()

                    def body():
                        with redirect_stderr(stderr):
                            return background_launch.main()

                    rc = self._run_with_patches(patches, body)
                    self.assertEqual(rc, expected_rc)
                    rows = parse_stderr_json(stderr)
                    self.assertEqual(len(rows), 2)
                    self.assertEqual(rows[0]["result"], "ready")
                    self.assertEqual(rows[1]["result"], "released")
                    self.assertFalse(rows[1]["removed"])
                    self.assertTrue(rows[1]["drained"])
                    self.assertIn("pass_fds", captured_popen["kwargs"])
                    self.assertEqual(len(captured_popen["kwargs"]["pass_fds"]), 1)

    def test_screen_sharing_mode_deferral_emits_removed_false_and_exits_75(self):
        with tempfile.TemporaryDirectory() as tmp:
            lock_path = Path(tmp) / "slot.lock"

            def make_helper(cmd, **kwargs):
                deferred = json.dumps({
                    "result": "deferred",
                    "operation": "applySettings",
                    "display_id": 55,
                    "macOS": "Version 15.0",
                    "remedy": "Rerun",
                })
                return FakeHelper(deferred, "", rc=75)

            patches = self._patch_env(
                screens_seq=[SCREEN_SHARING_SCREENS, SCREEN_SHARING_SCREENS],
                online_seq=[{21, 55}],
                helper_factory=make_helper,
                lock_path=lock_path,
            )
            patches.append(mock.patch.object(sys, "argv", ["background_launch.py", "--", "fake-cmd"]))

            stderr = io.StringIO()

            def body():
                with redirect_stderr(stderr):
                    return background_launch.main()

            rc = self._run_with_patches(patches, body)
            self.assertEqual(rc, 75)
            rows = parse_stderr_json(stderr)
            self.assertEqual(len(rows), 2)
            self.assertEqual(rows[0]["result"], "deferred")
            self.assertEqual(rows[0]["operation"], "applySettings")
            self.assertEqual(rows[1]["result"], "removed_after_failure")
            self.assertFalse(rows[1]["removed"])
            self.assertEqual(rows[1]["display_id"], 55)

    def test_screen_sharing_unclean_helper_exit_or_drained_false_raises_runtime_error(self):
        cases = [
            ("exit_1_drained_false", 1, {"result": "cleanup_failed", "display_id": 60, "drained": False}),
            ("exit_2_no_receipt", 2, None),
            ("exit_0_drained_false", 0, {"result": "cleanup_failed", "display_id": 60, "drained": False}),
        ]
        for label, helper_rc, teardown_payload in cases:
            with self.subTest(label=label):
                with tempfile.TemporaryDirectory() as tmp:
                    lock_path = Path(tmp) / "slot.lock"

                    def dynamic_query(_binary, **_kwargs):
                        step = dynamic_query.calls
                        dynamic_query.calls += 1
                        if step == 1:
                            return SCREEN_SHARING_SCREENS + [
                                {"id": 60, "name": dynamic_query.name, "builtin": False, "main": False}
                            ]
                        return SCREEN_SHARING_SCREENS

                    dynamic_query.calls = 0
                    dynamic_query.name = ""

                    def make_helper(cmd, **kwargs):
                        dynamic_query.name = cmd[2]
                        ready = json.dumps({"result": "ready", "name": cmd[2], "display_id": 60, "helper_pid": 9020})
                        teardown = json.dumps(teardown_payload) if teardown_payload is not None else ""
                        return FakeHelper(ready, teardown, rc=helper_rc)

                    patches = self._patch_env(
                        screens_seq=[SCREEN_SHARING_SCREENS],
                        online_seq=[{21, 60}],
                        helper_factory=make_helper,
                        lock_path=lock_path,
                    )
                    patches[3] = mock.patch.object(background_launch, "_query_screens", side_effect=dynamic_query)

                    stderr = io.StringIO()
                    with self.assertRaises(RuntimeError):
                        def body():
                            with redirect_stderr(stderr):
                                with background_launch.virtual_display({"THRUM_BACKGROUND": "1"}):
                                    pass
                        self._run_with_patches(patches, body)

    def test_nested_call_with_display_metadata_bypasses_allocation_and_lock(self):
        with tempfile.TemporaryDirectory() as tmp:
            lock_path = Path(tmp) / "slot.lock"
            # Hold an exclusive lock on the Screen Sharing slot file; a nested call must not block or touch it.
            fd = os.open(lock_path, os.O_CREAT | os.O_RDWR, 0o600)
            try:
                fcntl.flock(fd, fcntl.LOCK_EX)
                nested_env = {
                    "THRUM_BACKGROUND": "1",
                    "THRUM_DISPLAY": "T-outer12345",
                    background_launch.VIRTUAL_ID: "99",
                }
                with mock.patch.object(background_launch, "_screen_sharing_lock_path", return_value=lock_path), \
                     mock.patch.object(background_launch, "_compile_helper", side_effect=AssertionError("compiled")), \
                     mock.patch.object(background_launch, "_acquire_screen_sharing_lock", side_effect=AssertionError("locked")):
                    with background_launch.virtual_display(nested_env) as (child, meta):
                        self.assertEqual(meta["display_id"], 99)
                        self.assertEqual(meta["display_name"], "T-outer12345")
                        self.assertEqual(child[background_launch.VIRTUAL_ID], "99")
            finally:
                os.close(fd)

    def test_non_screen_sharing_concurrent_leases_do_not_serialize(self):
        with tempfile.TemporaryDirectory() as tmp:
            lock_path = Path(tmp) / "slot.lock"
            # Hold the Screen Sharing lock externally AND run two leases concurrently with a barrier.
            fd = os.open(lock_path, os.O_CREAT | os.O_RDWR, 0o600)
            try:
                fcntl.flock(fd, fcntl.LOCK_EX)
                barrier = threading.Barrier(2, timeout=3.0)
                errors = []
                active_names = {}
                name_lock = threading.Lock()

                def make_helper(cmd, **kwargs):
                    self.assertNotIn("pass_fds", kwargs)
                    name = cmd[2]
                    with name_lock:
                        display_id = 70 + len(active_names)
                        active_names[name] = display_id
                    ready = json.dumps({"result": "ready", "name": name, "display_id": display_id, "helper_pid": 9100})
                    drained = json.dumps({"result": "drained", "display_id": display_id, "drained": True})
                    return FakeHelper(ready, drained, rc=0)

                def fake_query(_binary, **_kwargs):
                    with name_lock:
                        extra = [
                            {"id": did, "name": name, "builtin": False, "main": False}
                            for name, did in active_names.items()
                        ]
                    return PHYSICAL_SCREENS + extra

                patches = self._patch_env(
                    screens_seq=[PHYSICAL_SCREENS],
                    online_seq=[{1}],
                    helper_factory=make_helper,
                    lock_path=lock_path,
                )
                patches[3] = mock.patch.object(background_launch, "_query_screens", side_effect=fake_query)

                def worker():
                    try:
                        with redirect_stderr(io.StringIO()):
                            with background_launch.virtual_display({"THRUM_BACKGROUND": "1"}):
                                barrier.wait()
                    except BaseException as exc:
                        errors.append(exc)

                def body():
                    threads = [threading.Thread(target=worker), threading.Thread(target=worker)]
                    for t in threads:
                        t.start()
                    for t in threads:
                        t.join(timeout=5.0)
                        self.assertFalse(t.is_alive())

                self._run_with_patches(patches, body)
                self.assertEqual(errors, [])
            finally:
                os.close(fd)


class ScreenSharingKernelLockTests(unittest.TestCase):
    """Real multi-process POSIX flock inheritance and launcher-SIGKILL tests (CPU-only)."""

    def _write_fake_helper(self, path):
        path.write_text(
            f"#!{sys.executable}\n"
            "import json, os, sys, time\n"
            "events_file = os.environ['TEST_EVENTS_FILE']\n"
            "label = os.environ['TEST_LABEL']\n"
            "drain_sleep = float(os.environ.get('TEST_DRAIN_SLEEP', '0'))\n"
            "display_id = int(os.environ['TEST_DISPLAY_ID'])\n"
            "def log(event, **extra):\n"
            "    with open(events_file, 'a') as f:\n"
            "        f.write(json.dumps({'label': label, 'event': event, 'pid': os.getpid(), 't': time.monotonic(), **extra}) + '\\n')\n"
            "if len(sys.argv) == 2 and sys.argv[1] == 'screens':\n"
            "    screens = [{'id': 21, 'name': 'Screen Sharing Virtual Display', 'builtin': False, 'main': True}]\n"
            "    name_file = os.environ.get('TEST_ACTIVE_NAME_FILE')\n"
            "    if name_file and os.path.exists(name_file):\n"
            "        info = json.loads(open(name_file).read())\n"
            "        screens.append({'id': info['id'], 'name': info['name'], 'builtin': False, 'main': False})\n"
            "    print(json.dumps({'screens': screens}), flush=True)\n"
            "    sys.exit(0)\n"
            "name = sys.argv[2]\n"
            "name_file = os.environ['TEST_ACTIVE_NAME_FILE']\n"
            "with open(name_file, 'w') as f:\n"
            "    f.write(json.dumps({'id': display_id, 'name': name}))\n"
            "log('helper_started', display_id=display_id)\n"
            "print(json.dumps({'result': 'ready', 'name': name, 'display_id': display_id, 'helper_pid': os.getpid()}), flush=True)\n"
            "sys.stdin.read()\n"
            "log('helper_eof')\n"
            "if drain_sleep:\n"
            "    time.sleep(drain_sleep)\n"
            "log('helper_drained')\n"
            "try:\n"
            "    print(json.dumps({'result': 'drained', 'display_id': display_id, 'drained': True}), flush=True)\n"
            "except BrokenPipeError:\n"
            "    pass\n"
        )
        path.chmod(0o755)

    def _write_launcher_driver(self, path):
        path.write_text(
            f"#!{sys.executable}\n"
            "import json, os, subprocess, sys, time\n"
            "from pathlib import Path\n"
            "from unittest import mock\n"
            f"sys.path.insert(0, {str(SCRIPTS_DIR)!r})\n"
            "import background_launch\n"
            "helper = Path(os.environ['TEST_FAKE_HELPER'])\n"
            "lock_path = Path(os.environ['TEST_LOCK_PATH'])\n"
            "events_file = os.environ['TEST_EVENTS_FILE']\n"
            "label = os.environ['TEST_LABEL']\n"
            "hold_seconds = float(os.environ.get('TEST_HOLD_SECONDS', '0'))\n"
            "def log(event, **extra):\n"
            "    with open(events_file, 'a') as f:\n"
            "        f.write(json.dumps({'label': label, 'event': event, 'pid': os.getpid(), 't': time.monotonic(), **extra}) + '\\n')\n"
            "real_run = subprocess.run\n"
            "def fake_run(cmd, *args, **kwargs):\n"
            "    if cmd and str(cmd[0]).endswith('caffeinate'):\n"
            "        return subprocess.CompletedProcess(cmd, 0)\n"
            "    return real_run(cmd, *args, **kwargs)\n"
            "def fake_query_screens(_binary, **_kwargs):\n"
            "    screens = [{'id': 21, 'name': 'Screen Sharing Virtual Display', 'builtin': False, 'main': True}]\n"
            "    name_file = os.environ.get('TEST_ACTIVE_NAME_FILE')\n"
            "    if name_file and os.path.exists(name_file):\n"
            "        info = json.loads(open(name_file).read())\n"
            "        screens.append({'id': info['id'], 'name': info['name'], 'builtin': False, 'main': False})\n"
            "    return screens\n"
            "with mock.patch.object(background_launch, '_compile_helper', return_value=helper), \\\n"
            "     mock.patch.object(background_launch, '_query_screens', side_effect=fake_query_screens), \\\n"
            "     mock.patch.object(background_launch, '_screen_sharing_lock_path', return_value=lock_path), \\\n"
            "     mock.patch.object(background_launch, 'online_displays', return_value={21, int(os.environ['TEST_DISPLAY_ID'])}), \\\n"
            "     mock.patch.object(background_launch, 'SCREEN_SHARING_REMOVAL_WAIT', 0.05), \\\n"
            "     mock.patch.object(background_launch.subprocess, 'run', side_effect=fake_run):\n"
            "    log('launcher_entering')\n"
            "    with background_launch.virtual_display({'THRUM_BACKGROUND': '1'}) as (child, receipt):\n"
            "        log('launcher_ready', display_id=receipt['display_id'])\n"
            "        if os.environ.get('TEST_CHECK_CHILD_NO_LOCK_FD') == '1':\n"
            "            probe = subprocess.run([\n"
            "                sys.executable, '-c',\n"
            "                'import os, sys\\n'\n"
            "                'st = os.stat(sys.argv[1])\\n'\n"
            "                'inherited = []\\n'\n"
            "                'for fd in range(3, 64):\\n'\n"
            "                '    try:\\n'\n"
            "                '        fst = os.fstat(fd)\\n'\n"
            "                '        if (fst.st_dev, fst.st_ino) == (st.st_dev, st.st_ino): inherited.append(fd)\\n'\n"
            "                '    except OSError: pass\\n'\n"
            "                'sys.exit(0 if not inherited else 42)',\n"
            "                str(lock_path),\n"
            "            ], env=child)\n"
            "            assert probe.returncode == 0, f'child inherited lock fd: {probe.returncode}'\n"
            "        if hold_seconds:\n"
            "            time.sleep(hold_seconds)\n"
            "    log('launcher_done')\n"
        )
        path.chmod(0o755)

    def _read_events(self, path):
        if not path.exists():
            return []
        return [json.loads(line) for line in path.read_text().splitlines() if line.strip()]

    def _wait_event(self, path, label, event, timeout=30.0):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            for row in self._read_events(path):
                if row["label"] == label and row["event"] == event:
                    return row
            time.sleep(0.02)
        raise AssertionError(f"Timed out waiting for {(label, event)}; events={self._read_events(path)}")

    def _cleanup_proc(self, proc):
        if proc is None:
            return
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=5)
        for stream in (proc.stdout, proc.stderr):
            if stream is not None and not stream.closed:
                stream.close()

    def test_concurrent_outer_leases_serialize_and_child_does_not_inherit_lock_fd(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            helper = tmp_path / "fake_helper.py"
            driver = tmp_path / "driver.py"
            lock_path = tmp_path / "slot.lock"
            events = tmp_path / "events.jsonl"
            self._write_fake_helper(helper)
            self._write_launcher_driver(driver)

            base_env = dict(
                os.environ,
                TEST_FAKE_HELPER=str(helper),
                TEST_LOCK_PATH=str(lock_path),
                TEST_EVENTS_FILE=str(events),
            )
            p1 = None
            p2 = None
            try:
                p1 = subprocess.Popen(
                    [sys.executable, str(driver)],
                    env=dict(
                        base_env,
                        TEST_LABEL="run1",
                        TEST_DISPLAY_ID="101",
                        TEST_ACTIVE_NAME_FILE=str(tmp_path / "name1.json"),
                        TEST_HOLD_SECONDS="0.35",
                        TEST_CHECK_CHILD_NO_LOCK_FD="1",
                    ),
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    text=True,
                )
                self._wait_event(events, "run1", "launcher_ready")
                p2 = subprocess.Popen(
                    [sys.executable, str(driver)],
                    env=dict(
                        base_env,
                        TEST_LABEL="run2",
                        TEST_DISPLAY_ID="102",
                        TEST_ACTIVE_NAME_FILE=str(tmp_path / "name2.json"),
                        TEST_HOLD_SECONDS="0.05",
                    ),
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    text=True,
                )
                out1, err1 = p1.communicate(timeout=30)
                out2, err2 = p2.communicate(timeout=30)
            finally:
                self._cleanup_proc(p1)
                self._cleanup_proc(p2)
            self.assertEqual(p1.returncode, 0, err1)
            self.assertEqual(p2.returncode, 0, err2)

            rows = self._read_events(events)
            run1_drained = next(r for r in rows if r["label"] == "run1" and r["event"] == "helper_drained")
            run2_started = next(r for r in rows if r["label"] == "run2" and r["event"] == "helper_started")
            self.assertGreaterEqual(run2_started["t"], run1_drained["t"])

    def test_launcher_sigkill_keeps_lock_held_until_helper_drains_and_exits(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            helper = tmp_path / "fake_helper.py"
            driver = tmp_path / "driver.py"
            lock_path = tmp_path / "slot.lock"
            events = tmp_path / "events.jsonl"
            self._write_fake_helper(helper)
            self._write_launcher_driver(driver)

            base_env = dict(
                os.environ,
                TEST_FAKE_HELPER=str(helper),
                TEST_LOCK_PATH=str(lock_path),
                TEST_EVENTS_FILE=str(events),
            )
            p1 = None
            p2 = None
            try:
                p1 = subprocess.Popen(
                    [sys.executable, str(driver)],
                    env=dict(
                        base_env,
                        TEST_LABEL="killed",
                        TEST_DISPLAY_ID="201",
                        TEST_ACTIVE_NAME_FILE=str(tmp_path / "name_killed.json"),
                        TEST_HOLD_SECONDS="10.0",
                        TEST_DRAIN_SLEEP="0.35",
                    ),
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    text=True,
                )
                self._wait_event(events, "killed", "launcher_ready")
                p2 = subprocess.Popen(
                    [sys.executable, str(driver)],
                    env=dict(
                        base_env,
                        TEST_LABEL="waiter",
                        TEST_DISPLAY_ID="202",
                        TEST_ACTIVE_NAME_FILE=str(tmp_path / "name_waiter.json"),
                        TEST_HOLD_SECONDS="0.05",
                    ),
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    text=True,
                )
                self._wait_event(events, "waiter", "launcher_entering")
                time.sleep(0.08)
                os.kill(p1.pid, signal.SIGKILL)
                self.assertEqual(p1.wait(timeout=5), -signal.SIGKILL)

                out2, err2 = p2.communicate(timeout=30)
            finally:
                self._cleanup_proc(p1)
                self._cleanup_proc(p2)
            self.assertEqual(p2.returncode, 0, err2)

            rows = self._read_events(events)
            killed_eof = next(r for r in rows if r["label"] == "killed" and r["event"] == "helper_eof")
            killed_drained = next(r for r in rows if r["label"] == "killed" and r["event"] == "helper_drained")
            waiter_started = next(r for r in rows if r["label"] == "waiter" and r["event"] == "helper_started")
            self.assertGreaterEqual(killed_drained["t"] - killed_eof["t"], 0.30)
            self.assertGreaterEqual(waiter_started["t"], killed_drained["t"])


class LeaseLifetimeTests(unittest.TestCase):
    """WP9: every lease ends, by its limit, the launching run, or the helper's death."""

    def _allocating_patches(self, captured, ready_id=81):
        def make_helper(cmd, **kwargs):
            captured.append(cmd)
            ready = json.dumps({"result": "ready", "name": cmd[2], "display_id": ready_id, "helper_pid": 9300})
            drained = json.dumps({"result": "drained", "display_id": ready_id, "drained": True, "reason": "launcher"})
            return FakeHelper(ready, drained, rc=0)

        def query(_binary, **_kwargs):
            names = [cmd[2] for cmd in captured]
            return PHYSICAL_SCREENS + [{"id": ready_id, "name": name, "builtin": False, "main": False}
                                       for name in names[-1:]]

        return [
            mock.patch.object(sys, "platform", "darwin"),
            mock.patch.object(os, "setpgid"),
            mock.patch.object(background_launch, "_compile_helper", return_value=Path("/fake/virtual-display")),
            mock.patch.object(background_launch, "_query_screens", side_effect=query),
            mock.patch.object(background_launch, "online_displays", return_value={1}),
            mock.patch.object(background_launch.subprocess, "Popen", side_effect=make_helper),
            mock.patch.object(background_launch.select, "select", side_effect=lambda r, w, x, t=None: (r, [], [])),
        ]

    def _lease(self, limit=None, base=None):
        from contextlib import ExitStack
        captured = []
        with ExitStack() as stack:
            for patch in self._allocating_patches(captured):
                stack.enter_context(patch)
            with redirect_stderr(io.StringIO()):
                with background_launch.virtual_display(base or {"THRUM_BACKGROUND": "1"}, limit=limit) as (child, _):
                    pass
        return captured[0], child

    def test_limit_default_carried_and_bounded_limits_refused_before_allocation(self):
        command, child = self._lease()
        self.assertEqual(float(command[5]), 30 * 60)
        self.assertEqual(background_launch.DEFAULT_LIMIT, 30 * 60)
        deadline = float(child[background_launch.DEADLINE])
        self.assertAlmostEqual(deadline, time.time() + 30 * 60, delta=30)
        self.assertEqual(background_launch.MAX_LIMIT,
                         30 * 60 if background_launch.SLEEP_ASSERTION else 2 * 60 * 60)
        for limit in (1, 4.5, 600, background_launch.MAX_LIMIT):
            with self.subTest(limit=limit):
                command, _ = self._lease(limit)
                self.assertEqual(float(command[5]), limit)
        for limit in (background_launch.MAX_LIMIT + 1, 2 * 60 * 60 + 1, 0, -5, float("inf"), float("nan")):
            with self.subTest(refused=limit):
                with mock.patch.object(sys, "platform", "darwin"), \
                     mock.patch.object(background_launch, "_compile_helper", side_effect=AssertionError("compiled")), \
                     mock.patch.object(background_launch.subprocess, "Popen", side_effect=AssertionError("allocated")):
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
        outer = {"THRUM_BACKGROUND": "1", "THRUM_DISPLAY": "T-outer00001", background_launch.VIRTUAL_ID: "77",
                 background_launch.DEADLINE: "1000.000"}
        with mock.patch.object(sys, "platform", "darwin"), \
             mock.patch.object(background_launch, "_compile_helper", side_effect=AssertionError("compiled")), \
             mock.patch.object(background_launch.subprocess, "Popen", side_effect=AssertionError("allocated")):
            for limit in (None, 60, background_launch.MAX_LIMIT):
                with background_launch.virtual_display(outer, limit=limit) as (child, meta):
                    self.assertEqual(meta["display_id"], 77)
                    self.assertEqual(child[background_launch.DEADLINE], "1000.000")
            with self.assertRaises(ValueError):
                with background_launch.virtual_display(outer, limit=background_launch.MAX_LIMIT + 1):
                    pass

    def test_launcher_passes_its_ancestors_excluding_launchd(self):
        command, _ = self._lease()
        entries = [tuple(map(int, entry.split(":"))) for entry in command[6].split(",") if entry]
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

    # A fake helper that runs as a real process and ends the lease the way the
    # real one does: it reports the end, signals the launcher, waits for its pipe.
    FAKE_HELPER = (
        "import json, os, signal, sys, time\n"
        "mode = os.environ['TEST_HELPER_MODE']\n"
        "owner = int(sys.argv[1])\n"
        "def emit(row):\n"
        "    print(json.dumps(row), flush=True)\n"
        "emit({'result': 'ready', 'name': sys.argv[2], 'display_id': 91, 'helper_pid': os.getpid(),\n"
        "      'limit_seconds': float(sys.argv[5]), 'sleep_assertion': False})\n"
        "open(os.environ['TEST_HELPER_READY'], 'w').close()\n"
        "if mode == 'die':\n"
        "    time.sleep(0.5)\n"
        "    os._exit(9)\n"
        "if mode in ('limit', 'run_gone'):\n"
        "    time.sleep(0.3)\n"
        "    emit({'result': 'ending', 'reason': mode, 'display_id': 91})\n"
        "    os.kill(owner, signal.SIGCONT)\n"
        "    os.kill(owner, signal.SIGTERM)\n"
        "sys.stdin.read()\n"
        "emit({'result': 'drained', 'display_id': 91, 'drained': True,\n"
        "      'reason': 'launcher' if mode == 'normal' else mode})\n"
    )

    DRIVER = (
        "import os, sys\n"
        "from pathlib import Path\n"
        "from unittest import mock\n"
        "sys.path.insert(0, {scripts!r})\n"
        "import background_launch\n"
        "helper = Path(os.environ['TEST_FAKE_HELPER'])\n"
        "screens = [{{'id': 1, 'name': 'Built-in Retina Display', 'builtin': True, 'main': True}}]\n"
        "def query(_binary, **_kwargs):\n"
        "    return screens + [{{'id': 91, 'name': n, 'builtin': False, 'main': False}} for n in names]\n"
        "names = []\n"
        "real_popen = background_launch.subprocess.Popen\n"
        "def popen(cmd, *args, **kwargs):\n"
        "    if str(cmd[0]) == str(helper):\n"
        "        names.append(cmd[2])\n"
        "        cmd = [sys.executable, str(helper), *map(str, cmd[1:])]\n"
        "    return real_popen(cmd, *args, **kwargs)\n"
        "with mock.patch.object(background_launch, '_compile_helper', return_value=helper), \\\n"
        "     mock.patch.object(background_launch, '_query_screens', side_effect=query), \\\n"
        "     mock.patch.object(background_launch, 'online_displays', return_value={{1}}), \\\n"
        "     mock.patch.object(background_launch.subprocess, 'Popen', side_effect=popen), \\\n"
        "     mock.patch.object(sys, 'argv', ['background_launch.py', '--limit', '5', '--', *sys.argv[1:]]):\n"
        "    sys.exit(background_launch.main())\n"
    )

    # The wrapped command ignores SIGTERM, like a hung game, and records its PID.
    HUNG = ("import os, signal, sys, time\n"
            "signal.signal(signal.SIGTERM, signal.SIG_IGN)\n"
            "open(sys.argv[1], 'w').write(str(os.getpid()))\n"
            "time.sleep(float(sys.argv[2]))\n"
            "sys.exit(int(sys.argv[3]))\n")

    def _run(self, mode, sleep=60, rc=0):
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            helper = tmp_path / "fake_helper.py"
            helper.write_text(self.FAKE_HELPER)
            driver = tmp_path / "driver.py"
            driver.write_text(self.DRIVER.format(scripts=str(SCRIPTS_DIR)))
            hung = tmp_path / "hung.py"
            hung.write_text(self.HUNG)
            pid_file = tmp_path / "command.pid"
            env = dict(os.environ, THRUM_BACKGROUND="1", TEST_FAKE_HELPER=str(helper), TEST_HELPER_MODE=mode,
                       TEST_HELPER_READY=str(tmp_path / "ready"))
            env.pop(background_launch.VIRTUAL_ID, None)
            started = time.monotonic()
            result = subprocess.run([sys.executable, str(driver), sys.executable, str(hung), str(pid_file),
                                     str(sleep), str(rc)], env=env, capture_output=True, text=True, timeout=60)
            elapsed = time.monotonic() - started
            command = int(pid_file.read_text()) if pid_file.exists() else None
        rows = [json.loads(line) for line in result.stderr.splitlines() if line.startswith("{")]
        return result, rows, command, elapsed

    def _assert_gone(self, pid):
        self.assertIsNotNone(pid)
        state = subprocess.run(["/bin/ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout
        self.assertFalse(state.strip() and not state.strip().startswith("Z"), f"command {pid} still runs")

    def test_helper_ended_lease_stops_command_reports_reason_and_exits_nonzero(self):
        for reason in ("limit", "run_gone"):
            with self.subTest(reason=reason):
                result, rows, command, elapsed = self._run(reason)
                self.assertEqual(result.returncode, background_launch.LEASE_ENDED_EXIT, result.stderr)
                self.assertLess(elapsed, 30)
                release = rows[-1]
                self.assertEqual(release["result"], "released")
                self.assertEqual(release["reason"], reason)
                self.assertIn(f"lease ended: {reason}", result.stderr)
                self._assert_gone(command)

    def test_ordinary_end_returns_command_status_and_names_no_forced_end(self):
        result, rows, command, _ = self._run("normal", sleep=0.2, rc=7)
        self.assertEqual(result.returncode, 7, result.stderr)
        self.assertEqual(rows[-1]["result"], "released")
        self.assertEqual(rows[-1]["reason"], "launcher")
        self.assertNotIn("lease ended", result.stderr)

    def test_helper_death_stops_command_and_exits_nonzero(self):
        result, rows, command, elapsed = self._run("die")
        self.assertNotEqual(result.returncode, 0, result.stderr)
        self.assertLess(elapsed, 30)
        self.assertEqual(rows[-1]["result"], "helper_gone")
        self._assert_gone(command)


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
