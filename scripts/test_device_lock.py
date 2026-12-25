"""The device lock: who draws together, who is alone, nothing taken twice, and the command's own exit code."""
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import time
import unittest
from unittest import mock

import device_lock


class DeviceLock(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.env = {key: value for key, value in os.environ.items() if not key.startswith("THRUM_LOCK")}
        self.env["THRUM_LOCK_DIR"] = folder.name

    def lock(self, devices, argv, wait="0"):
        return subprocess.run(device_lock.wrap(devices, argv, wait=wait), env=self.env, text=True, capture_output=True)

    def test_a_busy_device_is_unjudged_and_a_free_one_runs_the_command(self):
        inner = device_lock.wrap("gpu", ["true"], wait="0")
        # The inner wrapper is told the GPU is held for it, so it runs. Without that it finds it busy.
        self.assertEqual(self.lock("quiet", inner).returncode, 0)
        without = ["env", "-u", "THRUM_LOCKS_HELD", *inner]
        busy = self.lock("quiet", without)
        self.assertEqual(busy.returncode, device_lock.UNJUDGED)
        self.assertIn("gpu was busy", busy.stderr)
        self.assertEqual(self.lock("chrome", without).returncode, 0)

    def test_the_command_learns_what_is_held_and_its_exit_code_passes_through(self):
        shown = self.lock(["simulator", "gpu"], ["/bin/sh", "-c", 'echo "$THRUM_LOCKS_HELD"; exit 3'])
        self.assertEqual((shown.returncode, shown.stdout), (3, "gpu,simulator\n"))
        holder = (Path(self.env["THRUM_LOCK_DIR"]) / "gpu.lock").read_text()
        self.assertIn("held by process", holder)

    def test_a_tool_that_compiles_does_so_before_the_device_is_its_own(self):
        thrum, said = (Path(self.env["THRUM_LOCK_DIR"]) / name for name in ("thrum", "said"))
        thrum.write_text('#!/bin/sh\necho "$1 ${THRUM_ONLY_COMPILE-draws} ${THRUM_LOCKS_HELD-free}" >> "$THRUM_LOCK_DIR/said"\n'
                         'test "$2" != broken\n')
        thrum.chmod(0o755)
        self.assertEqual(self.lock("gpu", [thrum, "shot"]).returncode, 0)
        self.assertEqual(said.read_text(), "shot 1 free\nshot draws gpu\n")
        said.unlink()
        # What does not compile never waits, and what compiles nothing runs once.
        self.assertEqual(self.lock("gpu", [thrum, "view", "broken"]).returncode, 1)
        self.assertEqual(self.lock("gpu", [thrum, "docs"]).returncode, 0)
        self.assertEqual(said.read_text(), "view 1 free\ndocs draws gpu\n")

    def give_back(self, files):
        for file in files:
            file.close()

    def test_a_few_draw_together_and_who_measures_is_alone(self):
        with mock.patch.dict(os.environ, self.env, clear=True):
            drawing = [device_lock.take("gpu", 0) for _ in range(device_lock.SIDE_BY_SIDE["gpu"])]
            self.assertTrue(all(drawing))
            self.assertIsNone(device_lock.take("gpu", 0), "every place is taken")
            self.give_back(drawing.pop())
            self.assertIsNone(device_lock.take("gpu", 0, alone=True, turn=60), "others still draw")
            for files in drawing:
                self.give_back(files)
            measuring = device_lock.take("gpu", 0, alone=True, turn=60)
            self.assertIsNone(device_lock.take("gpu", 0), "somebody measures")
            self.give_back(measuring)
            screen = device_lock.take("simulator", 0)
            self.assertIsNone(device_lock.take("simulator", 0), "one screen")
            self.give_back(screen)

    def test_nothing_measures_inside_a_command_that_shares(self):
        shared = self.lock("gpu", device_lock.wrap("quiet", ["true"], wait="0"))
        self.assertEqual(shared.returncode, 2)
        self.assertIn("start the outer command under quiet", shared.stderr)
        self.assertEqual(self.lock("quiet", device_lock.wrap("quiet", ["true"], wait="0")).returncode, 0)

    def test_a_run_that_asks_again_at_once_comes_after_the_one_that_waits(self):
        with mock.patch.dict(os.environ, self.env, clear=True):
            first = device_lock.take("gpu", 0)
            waiting = subprocess.Popen(device_lock.wrap("quiet", ["true"], wait="8s"), stderr=subprocess.PIPE, text=True)
            self.assertIn("waiting up to 8 s for gpu", waiting.stderr.readline())
            self.assertIsNone(device_lock.take("gpu", 0), "it would keep out the one that measures")
            self.give_back(first)
            self.assertEqual(waiting.wait(), 0)
            waiting.stderr.close()

    def test_whoever_waits_to_draw_comes_before_one_that_measures_for_a_while(self):
        with mock.patch.dict(os.environ, self.env, clear=True):
            drawing = [device_lock.take("gpu", 0) for _ in range(device_lock.SIDE_BY_SIDE["gpu"])]
            commands = []
            for devices in ("gpu", "quiet"):
                commands.append(subprocess.Popen(device_lock.wrap(devices, ["true"], wait="30s"),
                                                 stderr=subprocess.PIPE, text=True))
                self.assertIn("waiting", commands[-1].stderr.readline())
            self.give_back(drawing.pop())
            self.assertEqual(commands[0].wait(), 0)
            for files in drawing:
                self.give_back(files)
            self.assertEqual(commands[1].wait(), 0)
            for command in commands:
                command.stderr.close()

    def test_those_that_draw_and_those_that_measure_take_turns(self):
        order = []

        def wait_for(name, **how):
            files = device_lock.take("gpu", 20, **how)
            order.append(name)
            self.give_back(files)

        with mock.patch.dict(os.environ, self.env, clear=True), mock.patch("sys.stderr"):
            first = device_lock.take("gpu", 0, alone=True, turn=1)
            waiting = [threading.Thread(target=wait_for, args=("measures",), kwargs={"alone": True, "turn": 1}),
                       threading.Thread(target=wait_for, args=("draws",)),
                       threading.Thread(target=wait_for, args=("draws",))]
            for thread in waiting:
                thread.start()
            time.sleep(1.5)
            self.assertEqual(order, [])
            self.give_back(first)
            for thread in waiting:
                thread.join()
        self.assertEqual(order, ["draws", "draws", "measures"], "the turn to measure was over")

    def test_those_that_measure_go_one_after_another(self):
        with mock.patch.dict(os.environ, self.env, clear=True):
            first = device_lock.take("gpu", 0, alone=True, turn=60)
            drawing = subprocess.Popen(device_lock.wrap("gpu", ["true"], wait="30s"), stderr=subprocess.PIPE, text=True)
            self.assertIn("waiting", drawing.stderr.readline())
            second = subprocess.Popen(device_lock.wrap("quiet", ["sleep", "1"], wait="30s"), stderr=subprocess.PIPE,
                                      text=True)
            self.assertIn("waiting", second.stderr.readline())
            time.sleep(0.5)
            self.give_back(first)
            time.sleep(1)
            self.assertIsNone(drawing.poll(), "it waits for both that measure")
            for command in (second, drawing):
                self.assertEqual(command.wait(), 0)
                command.stderr.close()

    def test_a_look_at_a_lock_is_not_taken_for_a_hold(self):
        with tempfile.NamedTemporaryFile() as named, open(named.name) as mine, open(named.name) as other:
            self.assertTrue(device_lock.lock(other, device_lock.fcntl.LOCK_EX))
            looked = threading.Timer(0.005, device_lock.fcntl.flock, (other, device_lock.fcntl.LOCK_UN))
            looked.start()
            self.assertFalse(device_lock.taken(mine), "the other run only looked")
            looked.join()
            self.assertTrue(device_lock.lock(other, device_lock.fcntl.LOCK_SH))
            self.assertTrue(device_lock.taken(mine))

    def test_waits_read_as_seconds_minutes_or_hours(self):
        self.assertEqual([device_lock.seconds(text) for text in ("90", "10s", "5m", "1h")], [90, 10, 300, 3600])


if __name__ == "__main__":
    unittest.main()
