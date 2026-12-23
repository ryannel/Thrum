"""The device lock: one holder at a time, nothing taken twice, and the command's own exit code."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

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

    def test_waits_read_as_seconds_minutes_or_hours(self):
        self.assertEqual([device_lock.seconds(text) for text in ("90", "10s", "5m", "1h")], [90, 10, 300, 3600])


if __name__ == "__main__":
    unittest.main()
