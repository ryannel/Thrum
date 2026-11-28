"""Replay the fixed measurement window using disposable archive bundles."""

import gzip
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from merge_check_archive import COMMAND, ROUTINE_AGE, digest, prune, write_json
from verify_merge_window import LIMIT, summarize


def make_complete(directory, *, reused=False, over=0):
    archive = directory / "archive"
    archive.mkdir(parents=True)
    activated = 10000
    sequence = 0
    previous = digest("before activation")
    previous_key = digest("before activation tree")
    pushes, timed = [], []

    def push(key, at, subject):
        nonlocal previous, previous_key, sequence
        sequence += 1
        tip = digest(f"commit {sequence}")
        pushes.append({"previous": previous, "commit": tip, "pushed_s": at, "reflog_write_s": at + 0.5,
                       "command": COMMAND, "checkout_key": key, "previous_key": previous_key,
                       "subjects": [f"{tip} GATE-TIME fixture: {subject}"]})
        previous, previous_key = tip, key
        return tip

    def run(key, pushed_s, seconds, selection):
        invocation = digest(f"invocation {key}")[:32]
        output = archive / invocation
        output.mkdir()
        ending = pushed_s - 1
        stem = f"{key[:24]}-{digest(COMMAND)[:16]}-42-{ending * 10 ** 9}"
        row = {"command": COMMAND, "started_s": ending - seconds, "seconds": seconds,
               "exit": 0, "lock": None, "role": "build",
               **{field: f"/rotated/checks/{stem}.{field}" for field in ("stdout", "stderr")}}
        timed.append(row)
        streams = {
            "stdout": f"merge verification cache: warm\nselected: {selection}\n"
                      "./dev check step times (wall):\n  240.0 s  tests\n",
            "stderr": "Finished `test` profile [unoptimized] target(s) in 3.25s\n"
                      "Nextest run ID fixture\nSummary [  2.000s] 1 test run\n",
        }
        for field, value in streams.items():
            with gzip.open(output / f"{field}.gz", "wt") as stream:
                stream.write(value)
        write_json(output / "record.json", {
            "id": invocation, "state": "complete", "command": COMMAND,
            "candidate": previous, "base": digest("base"), "checkout_key": key,
            "started_s": row["started_s"] + 0.01, "ended_s": ending - 0.1, "exit": 0,
            "host": "arm64", "load_samples": [{"at_s": ending - 0.5, "load_average": [1, 1, 1]}],
            "streams": {field: digest(value) for field, value in streams.items()},
        })
        write_json(output / "ledger.json", {"id": invocation, "row": row})
        return output

    start = push(digest("activation tree"), activated, "activate")
    write_json(directory / "activation.json", {"commit": start, "pushed_s": activated, "command": COMMAND})
    push(previous_key, activated + 15, "record a plan-only push")
    first = None
    for i in range(LIMIT + 1):
        stamp = activated + (i + 1) * 800
        key = digest(f"Rust tree {i}")
        push(key, stamp, f"Rust landing {i + 1}")
        current = run(key, stamp, 301 if i < over else 240, "the test binaries of 1 packages")
        if first is None:
            first = current
        if i == 0 and reused:
            no_rust = digest("script-only tree")
            push(no_rust, stamp + 400, "script-only landing")
            run(no_rust, stamp + 400, 240, "no Rust test binary; the change reaches no package")
            push(key, stamp + 500, "restore the first tree and reuse its check")
    write_json(archive / "timed.json", timed)
    write_json(archive / "pushes.json", pushes)
    return first


def make_fixtures(parent):
    complete = parent / "complete"
    first = make_complete(complete)
    missing = parent / "missing-early"
    shutil.copytree(complete, missing)
    shutil.rmtree(missing / "archive" / first.name)
    make_complete(parent / "duplicate", reused=True)
    make_complete(parent / "six-over", over=6)


class MergeWindow(unittest.TestCase):
    def test_cache_summary_uses_launcher_output(self):
        stdout = (
            "merge verification cache: warm candidate=fixture\n"
            "==> selection\nselected: the test binaries of 1 packages\n"
            "==> script suites\nmerge verification cache: reset (fixture output)\n"
            "./dev check step times (wall):\n  2.0 s  tests\n"
            "merge verification cache: retained=12 bytes\n"
        )
        self.assertEqual(
            ["merge verification cache: warm candidate=fixture",
             "merge verification cache: retained=12 bytes"],
            summarize(stdout, "")["cache"],
        )

    def test_audit(self):
        with tempfile.TemporaryDirectory() as scratch:
            directory = Path(scratch)
            make_fixtures(directory)
            for label, verdict, count, over in (
                ("complete", "pass", 20, 0), ("missing-early", "incomplete", 19, 0),
                ("duplicate", "pass", 20, 0), ("six-over", "miss", 20, 6),
            ):
                with self.subTest(label=label):
                    run = subprocess.run([sys.executable, str(Path(__file__).with_name("verify_merge_window.py")),
                                          str(directory / label)], capture_output=True, text=True, timeout=10)
                    self.assertEqual(int(verdict != "pass"), run.returncode, run.stderr)
                    result = json.loads(run.stdout)
                    self.assertEqual((verdict, count, 20 - count, over),
                                     (result["verdict"], result["count"], result["remaining"], result["over_300"]))
                    self.assertEqual(240, result["median_seconds"])
                    dispositions = [push["disposition"] for push in result["pushes"]]
                    self.assertIn("plan-only push", dispositions)
                    self.assertFalse(any("Rust landing 21" in subject for push in result["pushes"]
                                         for subject in push["subjects"]))
                    if label == "missing-early":
                        gap = next(push for push in result["pushes"] if push["commit"] == result["gaps"][0]["commit"])
                        self.assertNotIn("seconds", gap)
                    if label == "duplicate":
                        self.assertEqual(1, dispositions.count("same timed invocation already counted"))
                        self.assertEqual(1, dispositions.count("no Rust test binary"))

    def test_activation_keeps_window_output_past_routine_retention(self):
        with tempfile.TemporaryDirectory() as scratch:
            archive = Path(scratch)
            activation_s = ROUTINE_AGE + 100
            outside = archive / ("0" * 32)
            inside = archive / ("1" * 32)
            for directory, started in ((outside, 50), (inside, activation_s + 1)):
                directory.mkdir()
                write_json(directory / "record.json", {"started_s": started})
            now = activation_s + ROUTINE_AGE + 100
            prune(archive, now, activation_s)
            self.assertFalse(outside.exists())
            self.assertTrue(inside.exists())
            prune(archive, now, None)
            self.assertFalse(inside.exists())


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--fixtures":
        make_fixtures(Path(sys.argv[2]))
    else:
        unittest.main()
