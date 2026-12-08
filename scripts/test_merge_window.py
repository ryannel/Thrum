"""Replay the fixed measurement window using disposable archive bundles."""

import gzip
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from merge_check_archive import (
    COMMAND, MAIN, PLAN_PUSH_EXCLUSION, ROUTINE_AGE, SETTINGS_EXCLUSION, WINDOWS, Collector, activation_window,
    archive_path, checkout_key, collect_pushes, digest, discover_gpu_free_activation,
    discover_overlap_activation, prune, read_json, write_json,
)
from verify_merge_window import (
    BASELINE_DEC07, FOUR_DAY_SECONDS, GPU_VERDICT_OVERDUE_SECONDS, LIMIT,
    four_day_readout, retention_boundary, summarize, window,
)


def fixture_git(root, *args):
    return subprocess.check_output(
        ["git", "-c", "user.name=Merge Test", "-c", "user.email=merge@example.invalid", *args],
        cwd=root, text=True,
    ).strip()


def fixture_commit(root, path, contents):
    destination = root / path
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text(contents)
    fixture_git(root, "add", path)
    fixture_git(root, "commit", "-qm", path)
    return fixture_git(root, "rev-parse", "HEAD")


def make_complete(directory, *, reused=False, over=0, activated=10000, seed="", final_memo=False):
    archive = directory / "archive"
    archive.mkdir(parents=True)
    sequence = 0
    previous = digest("before activation")
    previous_key = digest("before activation tree")
    pushes, timed = [], []

    def push(key, at, subject):
        nonlocal previous, previous_key, sequence
        sequence += 1
        tip = digest(f"{seed}commit {sequence}")
        pushes.append({"previous": previous, "commit": tip, "pushed_s": at, "reflog_write_s": at + 0.5,
                       "command": COMMAND, "checkout_key": key, "previous_key": previous_key,
                       "subjects": [f"{tip} GATE-TIME fixture: {subject}"]})
        previous, previous_key = tip, key
        return tip

    def run(key, pushed_s, seconds, selection, *, earlier=False):
        invocation = digest(f"earlier invocation {key}" if earlier else f"invocation {key}")[:32]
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

    start = push(digest(f"{seed}activation tree"), activated, "activate")
    write_json(directory / "activation.json", {"commit": start, "pushed_s": activated, "command": COMMAND})
    plan = push(previous_key, activated + 15, "record a plan-only push")
    pushes[-1]["equal_tree_range"] = {"from": start, "through": plan, "commits": [plan],
                                     "paths": ["docs/plans/STATUS.md"], "diff": "plan fixture",
                                     "exclusion": PLAN_PUSH_EXCLUSION}
    first = None
    for i in range(LIMIT + 1):
        stamp = activated + (i + 1) * 800
        key = digest(f"{seed}Rust tree {i}")
        push(key, stamp, f"Rust landing {i + 1}")
        current = run(key, stamp, 301 if i < over else 240, "the test binaries of 1 packages")
        if final_memo and i == LIMIT - 1:
            ledger = timed[-1]
            run(key, stamp - 600, 240, "the test binaries of 1 packages", earlier=True)
            (archive / "memos").mkdir()
            write_json(archive / "memos/version.json", {
                "memo": ledger, "written_s": stamp - 0.9, "observed_through_s": stamp + 1.1,
            })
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


def retime_first_run(archive, invocation_dir, command_start, archive_start):
    timed = read_json(archive / "timed.json")
    first = timed[0]
    first["started_s"] = round(command_start, 1)
    end = command_start + first["seconds"]
    for stream in ("stdout", "stderr"):
        first[stream] = first[stream].rsplit("-", 1)[0] + f"-{round(end * 10**9)}.{stream}"
    record = read_json(invocation_dir / "record.json")
    record.update(started_s=archive_start, ended_s=end - 0.001)
    write_json(invocation_dir / "record.json", record)
    write_json(invocation_dir / "ledger.json", {"id": record["id"], "row": first})
    write_json(archive / "timed.json", timed)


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
                                          str(directory / label)], capture_output=True, text=True, timeout=60)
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
            prune(archive, now, [(float("-inf"), retention_boundary(activation_window(archive), archive))])
            self.assertTrue(outside.exists())
            self.assertTrue(inside.exists())
            prune(archive, now, [])
            self.assertFalse(outside.exists())
            self.assertFalse(inside.exists())

    def test_pinned_pre_activation_exclusion_survives_collector_expiry(self):
        with tempfile.TemporaryDirectory() as scratch:
            common = Path(scratch)
            archive = archive_path(common)
            window_dir = archive.parent / "WP5/post-WP21"
            first = make_complete(window_dir)
            (window_dir / "archive").rename(archive)
            activation_s = read_json(window_dir / "activation.json")["pushed_s"]
            command_start = activation_s - 2 * 3600
            retime_first_run(archive, archive / first.name, command_start, command_start + 0.01)
            before = window(window_dir, archive)
            last_push = before["pushes"][-1]["pushed_s"]
            after_window = last_push + 86400
            now = after_window + ROUTINE_AGE + 86400
            expired = archive / ("e" * 32)
            over_budget = archive / ("f" * 32)
            for directory, started in ((expired, after_window), (over_budget, now - 86400)):
                directory.mkdir()
                write_json(directory / "record.json", {"id": directory.name, "state": "complete",
                           "started_s": started, "exit": 37, "checkout_key": None})
                with gzip.open(directory / "stderr.gz", "wt") as stream:
                    stream.write("dirty caller assertion failed\n")
            source = common / "orchestrate/check-runs.jsonl"
            source.write_text(json.dumps({"command": COMMAND, "exit": 1, "started_s": now - 2, "seconds": 1}) + "\n")
            Collector(common, archive).poll(now)
            self.assertFalse(expired.exists())
            self.assertTrue(over_budget.exists())
            with patch("merge_check_archive.ROUTINE_BYTES", 0):
                prune(archive, now, [(float("-inf"), retention_boundary(window_dir, archive))])
            self.assertFalse(over_budget.exists())
            after = window(window_dir, archive)
            self.assertEqual(before["pushes"], after["pushes"])
            self.assertEqual(("pass", 20), (after["verdict"], after["count"]))
            self.assertEqual("invocation started before or at activation", after["pushes"][1]["disposition"])
            if destination := os.environ.get("WP18_RETENTION_EVIDENCE"):
                output = Path(destination)
                output.mkdir(parents=True, exist_ok=True)
                write_json(output / "retention.json", {"last_counted_push_s": last_push,
                           "failed_check_started_s": after_window,
                           "expired_by_age": not expired.exists(), "expired_by_cap": not over_budget.exists(),
                           "age_days_at_prune": (now - after_window) / 86400,
                           "activation_pinned": (window_dir / "activation.json").is_file(),
                           "qualifying_pushes_unchanged": before["pushes"] == after["pushes"],
                           "audit": after})

    def test_pinned_gap_reserves_score_slot_and_expires_output_beyond_latest_end(self):
        with tempfile.TemporaryDirectory() as scratch:
            common = Path(scratch)
            archive = archive_path(common)
            window_dir = activation_window(archive)
            first = make_complete(window_dir)
            (window_dir / "archive").rename(archive)
            binding = archive / first.name / "ledger.json"
            saved = read_json(binding)
            binding.unlink()
            before = window(window_dir, archive)
            self.assertEqual(("incomplete", 19, 1), (before["verdict"], before["count"], before["remaining"]))
            gap = next(push for push in before["pushes"] if push["disposition"].startswith("gap:"))
            self.assertNotIn("seconds", gap)
            pushes = read_json(archive / "pushes.json")
            last = pushes[-1]
            possible_end = last["pushed_s"] + 1
            last["reflog_write_s"] = None
            write_json(archive / "pushes.json", pushes)
            self.assertEqual(possible_end, retention_boundary(window_dir, archive))
            write_json(archive / "pushes.json", pushes[:-1])
            self.assertEqual(float("inf"), retention_boundary(window_dir, archive))
            write_json(archive / "pushes.json", pushes)

            now = possible_end + ROUTINE_AGE + 2 * 86400
            boundary, expired, over_budget = (archive / (char * 32) for char in "def")
            for directory, start in ((boundary, possible_end), (expired, possible_end + 86400),
                                     (over_budget, now - 86400)):
                directory.mkdir()
                write_json(directory / "record.json", {"id": directory.name, "state": "complete",
                           "started_s": start, "exit": 37, "checkout_key": None})
                with gzip.open(directory / "stderr.gz", "wt") as stream:
                    stream.write("dirty caller assertion failed\n")
            Collector(common, archive).poll(now)
            self.assertFalse(expired.exists())
            self.assertTrue(over_budget.exists())
            with patch("merge_check_archive.ROUTINE_BYTES", 0):
                Collector(common, archive).poll(now)
            self.assertFalse(over_budget.exists())
            self.assertTrue(boundary.exists())
            self.assertTrue((archive / first.name / "stdout.gz").exists())
            window_with_gap = window(window_dir, archive)
            self.assertEqual(before, window_with_gap)
            self.assertTrue((window_dir / "activation.json").is_file())
            write_json(binding, saved)
            restored = window(window_dir, archive)
            self.assertEqual(("pass", 20, 0), (restored["verdict"], restored["count"], restored["remaining"]))
            self.assertFalse(any(push["commit"] == last["commit"] for push in restored["pushes"]))
            if destination := os.environ.get("WP18_RETENTION_EVIDENCE"):
                output = Path(destination)
                output.mkdir(parents=True, exist_ok=True)
                write_json(output / "gap-retention.json", {
                    "latest_possible_end": possible_end, "boundary_record_retained": boundary.is_dir(),
                    "expired_by_age": not expired.exists(), "expired_by_cap": not over_budget.exists(),
                    "gap_audit_unchanged": before == window_with_gap,
                    "gap_audit": before, "restored_audit": restored,
                })

    def test_four_windows_survive_routine_expiry_independently(self):
        with tempfile.TemporaryDirectory() as scratch:
            common = Path(scratch)
            archive = archive_path(common)
            old_dir = activation_window(archive)
            new_dir = activation_window(archive, "post-WP22")
            make_complete(old_dir, over=6)
            (old_dir / "archive").rename(archive)
            old_pushes = read_json(archive / "pushes.json")
            old_timed = read_json(archive / "timed.json")
            old_before = window(old_dir, archive)
            collector = Collector(common, archive)
            new_start = 2 * ROUTINE_AGE + 20000
            collector.poll(new_start - 1)
            self.assertEqual(["post-WP21"], list(read_json(archive / "windows.json")["windows"]))

            first = make_complete(new_dir, activated=new_start, seed="second ")
            new_archive = new_dir / "archive"
            new_pushes = read_json(new_archive / "pushes.json")
            new_timed = read_json(new_archive / "timed.json")
            (new_archive / first.name / "ledger.json").unlink()
            mark, following = new_pushes[:2]
            old_end = old_pushes[-2]
            mark.update(previous=old_end["commit"], previous_key=old_end["checkout_key"])
            fetched = digest("fetched status")
            followed_by = {"from": mark["commit"], "through": fetched, "commits": [fetched],
                           "paths": ["docs/plans/STATUS.md"], "diff": "original status diff",
                           "exclusion": "plan-only fetch advancement"}
            following.update(previous=fetched, preceding_range=followed_by)
            following["equal_tree_range"]["from"] = fetched
            retained = old_pushes[:-1] + new_pushes
            for item in new_archive.iterdir():
                if item.is_dir():
                    item.rename(archive / item.name)
            write_json(archive / "pushes.json", retained)
            write_json(archive / "timed.json", old_timed + new_timed)
            source = common / "orchestrate/check-runs.jsonl"
            source.write_text("".join(json.dumps(row) + "\n" for row in new_timed))
            collector.poll(new_start + 1)
            self.assertEqual(["post-WP21", "post-WP22"], list(read_json(archive / "windows.json")["windows"]))
            new_before = window(new_dir, archive)
            self.assertEqual(("incomplete", 19, 1),
                             tuple(new_before[field] for field in ("verdict", "count", "remaining")))
            self.assertEqual(1, len(new_before["gaps"]))
            self.assertEqual("plan-only fetch advancement", new_before["pushes"][0]["preceding_disposition"])
            self.assertEqual(followed_by, new_before["pushes"][0]["preceding_range"])

            latest_dir = activation_window(archive, "post-WP25")
            latest_start = new_start + 2 * ROUTINE_AGE
            latest_first = make_complete(latest_dir, activated=latest_start, seed="third ", over=3)
            latest_archive = latest_dir / "archive"
            latest_pushes = read_json(latest_archive / "pushes.json")
            prior = retained[-1]
            latest_pushes[0].update(previous=prior["commit"], previous_key=prior["checkout_key"])
            for item in latest_archive.iterdir():
                if item.is_dir():
                    item.rename(archive / item.name)
            write_json(archive / "pushes.json", retained + latest_pushes)
            collector.timed.extend(read_json(latest_archive / "timed.json"))
            write_json(archive / "timed.json", collector.timed)
            latest_before = window(latest_dir, archive)
            self.assertEqual(("pass", 20, 3),
                             tuple(latest_before[field] for field in ("verdict", "count", "over_300")))

            fourth_dir = activation_window(archive, "post-WP26")
            fourth_start = latest_start + 2 * ROUTINE_AGE
            fourth_first = make_complete(fourth_dir, activated=fourth_start, seed="fourth ", over=5)
            fourth_archive = fourth_dir / "archive"
            fourth_pushes = read_json(fourth_archive / "pushes.json")
            prior = latest_pushes[-1]
            fourth_pushes[0].update(previous=prior["commit"], previous_key=prior["checkout_key"])
            for item in fourth_archive.iterdir():
                if item.is_dir():
                    item.rename(archive / item.name)
            write_json(archive / "pushes.json", retained + latest_pushes + fourth_pushes)
            collector.timed.extend(read_json(fourth_archive / "timed.json"))
            write_json(archive / "timed.json", collector.timed)
            fourth_before = window(fourth_dir, archive)
            self.assertEqual(("pass", 20, 5),
                             tuple(fourth_before[field] for field in ("verdict", "count", "over_300")))

            fifth_dir = activation_window(archive, "post-WP32")
            fifth_start = fourth_start + 2 * ROUTINE_AGE
            fifth_first = make_complete(fifth_dir, activated=fifth_start, seed="fifth ", over=1)
            fifth_archive = fifth_dir / "archive"
            fifth_pushes = read_json(fifth_archive / "pushes.json")
            prior = fourth_pushes[-1]
            fifth_pushes[0].update(previous=prior["commit"], previous_key=prior["checkout_key"])
            for item in fifth_archive.iterdir():
                if item.is_dir():
                    item.rename(archive / item.name)
            write_json(archive / "pushes.json", retained + latest_pushes + fourth_pushes + fifth_pushes)
            collector.timed.extend(read_json(fifth_archive / "timed.json"))
            write_json(archive / "timed.json", collector.timed)
            fifth_before = window(fifth_dir, archive)
            self.assertEqual(("pass", 20, 1),
                             tuple(fifth_before[field] for field in ("verdict", "count", "over_300")))

            outside = archive / ("f" * 32)
            outside.mkdir()
            write_json(outside / "record.json", {"id": outside.name, "state": "incomplete",
                                                "started_s": ROUTINE_AGE // 2})
            later = fifth_pushes[-1]["pushed_s"] + ROUTINE_AGE + 86400
            collector.poll(later)
            self.assertEqual(list(WINDOWS), list(read_json(archive / "windows.json")["windows"]))
            self.assertFalse(outside.exists())
            self.assertEqual(old_before, window(old_dir, archive))
            self.assertEqual(new_before, window(new_dir, archive))
            self.assertEqual(latest_before, window(latest_dir, archive))
            self.assertTrue((archive / first.name / "stdout.gz").is_file())
            self.assertTrue((archive / latest_first.name / "stdout.gz").is_file())
            self.assertEqual(fourth_before, window(fourth_dir, archive))
            self.assertTrue((archive / fourth_first.name / "stdout.gz").is_file())
            self.assertEqual(fifth_before, window(fifth_dir, archive))
            self.assertTrue((archive / fifth_first.name / "stdout.gz").is_file())
            # A collector restart after expiry preserves the original marker, bindings and streams.
            restarted = Collector(common, archive)
            restarted.poll(later + 86400)
            self.assertEqual(fifth_before, window(fifth_dir, archive))
            self.assertTrue((archive / fifth_first.name / "stdout.gz").is_file())
            if destination := os.environ.get("WP26_RETENTION_EVIDENCE"):
                output = Path(destination)
                output.mkdir(parents=True, exist_ok=True)
                shutil.copytree(archive, output / "archive", dirs_exist_ok=True)
                for directory, result in ((old_dir, old_before), (new_dir, new_before),
                                          (latest_dir, latest_before), (fourth_dir, fourth_before)):
                    window_output = output / directory.name
                    window_output.mkdir(exist_ok=True)
                    shutil.copy2(directory / "activation.json", window_output)
                    write_json(window_output / "audit.json", result)

    def test_wp26_activation_is_first_enabling_push_not_inner_commit(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            fixture_git(root, "init", "-q")
            fixture_commit(root, "ORCHESTRATE.md", f"- **Test command:** {COMMAND}\n")
            base = fixture_commit(root, "scripts/merge_verify.py", "MERGE_BUILD_OVERLAP = False\n")
            fixture_git(root, "update-ref", "--create-reflog", "-m", "update by push", MAIN, base)
            common = root / ".git"
            archive = archive_path(common)
            path = activation_window(archive, "post-WP26") / "activation.json"
            discover_overlap_activation(common, archive)
            self.assertFalse(path.exists())
            enabling = fixture_commit(root, "scripts/merge_verify.py", "MERGE_BUILD_OVERLAP = True\n")
            batched_tip = fixture_commit(root, "crates/example/src/lib.rs", "// batch tail\n")
            fixture_git(root, "update-ref", "-m", "update by push", MAIN, batched_tip)
            later = fixture_commit(root, "docs/plans/STATUS.md", "just a plan update\n")
            fixture_git(root, "update-ref", "-m", "update by push", MAIN, later)
            discover_overlap_activation(common, archive)
            marker = read_json(path)
            self.assertEqual(batched_tip, marker["commit"])
            self.assertNotEqual(enabling, marker["commit"])
            self.assertEqual(COMMAND, marker["command"])
            stamp = next(line for line in (common / "logs" / MAIN).read_text().splitlines()
                         if line.split()[1] == batched_tip)
            self.assertEqual(int(stamp.partition("\t")[0].rsplit(" ", 2)[-2]), marker["pushed_s"])
            discover_overlap_activation(common, archive)
            self.assertEqual(marker, read_json(path))

    def test_wp32_activation_pins_enabling_push_for_both_defaults_and_survives_restart(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            fixture_git(root, "init", "-q")
            fixture_commit(
                root,
                "ORCHESTRATE.md",
                f"- **Test command:** {COMMAND}\n- **Test command lock:** gpu.alone  *(temp)*\n",
            )
            fixture_commit(root, "dev", "  export THRUM_REQUIRE_GPU=1\n")
            base = fixture_commit(root, "tools/xtask/src/main.rs", "const CPU_ONLY_CHECK_DEFAULT: bool = false;\n")
            fixture_git(root, "update-ref", "--create-reflog", "-m", "update by push", MAIN, base)
            common = root / ".git"
            archive = archive_path(common)
            path = activation_window(archive, "post-WP32") / "activation.json"
            discover_gpu_free_activation(common, archive)
            self.assertFalse(path.exists())
            # Switching only one entry point does not open the post-WP32 window.
            half = fixture_commit(root, "dev", "  export THRUM_FORBID_GPU=1\n")
            fixture_git(root, "update-ref", "-m", "update by push", MAIN, half)
            discover_gpu_free_activation(common, archive)
            self.assertFalse(path.exists())
            # Switching both code defaults while Test command lock: gpu.alone remains active
            # must NOT open the post-WP32 window.
            locked = fixture_commit(root, "tools/xtask/src/main.rs", "const CPU_ONLY_CHECK_DEFAULT: bool = true;\n")
            fixture_git(root, "update-ref", "-m", "update by push", MAIN, locked)
            discover_gpu_free_activation(common, archive)
            self.assertFalse(path.exists())
            # Clearing Test command lock inside a batch pins the batch push tip.
            enabling = fixture_commit(root, "ORCHESTRATE.md", f"- **Test command:** {COMMAND}\n")
            batched_tip = fixture_commit(root, "crates/example/src/lib.rs", "// batch tail\n")
            fixture_git(root, "update-ref", "-m", "update by push", MAIN, batched_tip)
            later = fixture_commit(root, "docs/plans/STATUS.md", "just a plan update\n")
            fixture_git(root, "update-ref", "-m", "update by push", MAIN, later)
            discover_gpu_free_activation(common, archive)
            marker = read_json(path)
            self.assertEqual(batched_tip, marker["commit"])
            self.assertNotEqual(enabling, marker["commit"])
            self.assertNotEqual(locked, marker["commit"])
            self.assertEqual(COMMAND, marker["command"])
            stamp = next(line for line in (common / "logs" / MAIN).read_text().splitlines()
                         if line.split()[1] == batched_tip)
            self.assertEqual(int(stamp.partition("\t")[0].rsplit(" ", 2)[-2]), marker["pushed_s"])
            # A later restart / re-discovery retains the original marker unchanged.
            discover_gpu_free_activation(common, archive)
            self.assertEqual(marker, read_json(path))

    def test_wp26_merges_overlap_timestamps_without_serializing_phases(self):
        record = summarize(
            "merge build overlap: first-early 110 180\n"
            "merge build overlap: first-early-first-case 112.5\n"
            "merge build overlap: workspace-build 105 170\n"
            "merge build overlap: first-remaining 180 250\n"
            "merge build overlap: workspace-verdict-and-retries 250 270\n",
            "Nextest run ID abc\nSummary [ 70.0s] 101 tests run",
        )
        self.assertEqual(65, record["test_build_seconds"])
        self.assertEqual([110, 180], record["overlap_intervals_s"]["first-early"])
        self.assertEqual(112.5, record["overlap_first_cases_s"]["first-early"])
        self.assertEqual([250, 270], record["overlap_intervals_s"]["workspace-verdict-and-retries"])

    def test_expiry_preserves_final_push_binding_and_queue_time(self):
        with tempfile.TemporaryDirectory() as scratch:
            common = Path(scratch)
            archive = archive_path(common)
            directory = activation_window(archive, "post-WP22")
            make_complete(directory, final_memo=True)
            (directory / "archive").rename(archive)
            push = read_json(archive / "pushes.json")[-2]
            stamp = push["pushed_s"]
            lock = {"lock": "merge", "asked_s": stamp - 0.8, "got_s": stamp - 0.5,
                    "released_s": stamp + 1.3}
            merge = {"ok": True, "done_s": stamp + 2}
            outside_lock = {"lock": "merge", "asked_s": stamp + 5, "got_s": stamp + 6,
                            "released_s": stamp + 7}
            write_json(archive / "locks.json", [lock, outside_lock])
            write_json(archive / "merges.json", [merge, {"ok": True, "done_s": stamp + 5}])
            before = window(directory, archive)
            last = before["pushes"][-1]
            self.assertEqual(("pass", LIMIT), (before["verdict"], before["count"]))
            self.assertEqual("retained memo spanning verification", last["binding"])
            self.assertEqual(0.3, last["merge_queue_seconds"])
            self.assertEqual(lock, last["merge_lock"])
            self.assertEqual([merge], last["merges"])

            Collector(common, archive).poll(stamp + ROUTINE_AGE + 86400)
            self.assertEqual([lock], read_json(archive / "locks.json"))
            self.assertEqual([merge], read_json(archive / "merges.json"))
            self.assertEqual(before, window(directory, archive))

    def test_collector_keeps_git_ranges_that_explain_non_candidates(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            archive = root / "archive"
            archive.mkdir()

            def git(*args):
                return fixture_git(root, *args)

            def commit(path, contents):
                return fixture_commit(root, path, contents)

            git("init", "-q")
            settings = f"- **Test command:** {COMMAND}\n"
            base = commit("ORCHESTRATE.md", settings)
            git("update-ref", "--create-reflog", "-m", "fetch", MAIN, base)
            (root / "docs/plans").mkdir(parents=True)
            start = commit("docs/plans/STATUS.md", "activate")
            git("update-ref", "-m", "update by push", MAIN, start)
            fetched = commit("docs/plans/STATUS.md", "after fetch")
            git("update-ref", "-m", "fetch", MAIN, fetched)
            administrative = commit("ORCHESTRATE.md", settings + "- **Shared resources:** gpu: 2\n")
            planner = commit("docs/plans/STATUS.md", "after settings")
            git("update-ref", "-m", "update by push", MAIN, planner)
            collect_pushes(root / ".git", archive, [(0, float("inf"))])
            activation, push = read_json(archive / "pushes.json")
            write_json(root / "activation.json", {"commit": start, "pushed_s": activation["pushed_s"],
                                                  "command": COMMAND})
            result = window(root, archive)
            self.assertEqual([], result["gaps"])
            self.assertEqual("untimed settings-only push", result["pushes"][0]["disposition"])
            self.assertEqual([fetched], push["preceding_range"]["commits"])
            self.assertIn("+after fetch", push["preceding_range"]["diff"])
            self.assertEqual([administrative, planner], push["settings_range"]["commits"])
            self.assertEqual(dict.fromkeys((fetched, administrative, planner), COMMAND),
                             push["settings_range"]["command_by_commit"])
            self.assertIn("+- **Shared resources:** gpu: 2", push["settings_range"]["diff"])
            write_json(archive / "pushes.json", [activation, dict(push, settings_range=None)])
            self.assertEqual(result, window(root, archive, common=root / ".git"))
            collect_pushes(root / ".git", archive, [(0, float("inf"))], refresh_settings=True)
            self.assertEqual(result, window(root, archive))

            gaps = []
            readmes = ("tests/fixtures/game-ui/status-wide/README.md", "tools/xtask/README.md")
            for path in readmes:
                gaps.append(commit(path, "a build input, not a settings change"))
                git("update-ref", "-m", "update by push", MAIN, gaps[-1])
            commit("ORCHESTRATE.md", settings + "- **Shared resources:** gpu: 1\n")
            gaps.append(commit("crates/example/src/lib.rs", "// Rust input"))
            git("update-ref", "-m", "update by push", MAIN, gaps[-1])
            gaps.append(commit("ORCHESTRATE.md", "- **Test command:** ./dev check-all\n"))
            git("update-ref", "-m", "update by push", MAIN, gaps[-1])
            collect_pushes(root / ".git", archive, [(0, float("inf"))])
            raw_pushes = read_json(archive / "pushes.json")
            gap_ranges = []
            expected_paths = [[path] for path in readmes] + [
                ["ORCHESTRATE.md", "crates/example/src/lib.rs"], ["ORCHESTRATE.md"],
            ]
            for push, paths, count in zip(raw_pushes[2:], expected_paths, (1, 1, 2, 1), strict=True):
                old, new = push["previous"], push["commit"]
                changed = git("diff", "--name-only", "--no-renames", old, new).splitlines()
                commits = git("rev-list", "--reverse", f"{old}..{new}").splitlines()
                with self.subTest(paths=paths):
                    self.assertEqual(paths, changed)
                    self.assertEqual(count, len(commits))
                    self.assertIsNone(push.get("settings_range"))
                gap_ranges.append({"previous": old, "commit": new, "paths": changed, "commits": commits})
            fixture = root / "later"
            make_complete(fixture, activated=raw_pushes[-1]["pushed_s"] + 20)
            following = read_json(fixture / "archive/pushes.json")[2:]
            following[0].update(previous=raw_pushes[-1]["commit"], previous_key=raw_pushes[-1]["checkout_key"])
            for item in (fixture / "archive").iterdir():
                if item.is_dir() or item.name == "timed.json":
                    item.rename(archive / item.name)
            write_json(archive / "pushes.json", raw_pushes + following)
            result = window(root, archive)
            self.assertEqual(gaps, [row["commit"] for row in result["gaps"]])
            self.assertEqual("gap: configured check command differs from activation", result["gaps"][-1]["reason"])
            self.assertEqual(LIMIT - len(gaps), result["count"])
            if destination := os.environ.get("WP25_RETENTION_EVIDENCE"):
                output = Path(destination)
                output.mkdir(parents=True, exist_ok=True)
                write_json(output / "git-ranges.json", result | {"gap_ranges": gap_ranges})

    def test_settings_push_requires_unchanged_command_throughout_the_range(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            common = root / ".git"
            archive = archive_path(common)
            directory = activation_window(archive, "post-WP25")
            directory.mkdir(parents=True)
            archive.mkdir()
            fixture_git(root, "init", "-q")

            def settings(contents):
                return fixture_commit(root, "ORCHESTRATE.md", contents)

            def push(tip):
                fixture_git(root, "update-ref", "-m", "update by push", MAIN, tip)

            original = f"- **Test command:** {COMMAND}\n- **Builders:** 1\n"
            unchanged_command = f"- **Test command:** {COMMAND}\n- **Builders:** 2\n"
            changed_command = "- **Test command:** ./dev check-all\n"
            base = settings(original)
            fixture_git(root, "update-ref", "--create-reflog", "-m", "fetch", MAIN, base)
            start = fixture_commit(root, "docs/plans/STATUS.md", "activation\n")
            push(start)
            edit = settings(changed_command)
            unequal = settings(unchanged_command)
            push(unequal)
            # Orchestrate uses the first bullet even if it uses a different Markdown bullet or capitalization.
            override = settings("* **test command:** ./dev check-all\n" + unchanged_command)
            equal = settings(unchanged_command)
            push(equal)
            ordinary_edit = settings(original)
            allowed = settings(unchanged_command)
            push(allowed)

            collect_pushes(common, archive, [(0, float("inf"))])
            activation, unequal_row, equal_row, allowed_row = read_json(archive / "pushes.json")
            self.assertEqual((start, unequal, equal, allowed), tuple(row["commit"] for row in
                                                                    (activation, unequal_row, equal_row, allowed_row)))
            self.assertNotEqual(unequal_row["previous_key"], unequal_row["checkout_key"])
            for row in (equal_row, allowed_row):
                self.assertEqual(row["previous_key"], row["checkout_key"])
            self.assertIsNone(unequal_row["settings_range"])
            self.assertIsNone(equal_row["equal_tree_range"]["exclusion"])
            positive = allowed_row["equal_tree_range"]
            self.assertEqual(SETTINGS_EXCLUSION, positive["exclusion"])
            self.assertEqual(dict.fromkeys((equal, ordinary_edit, allowed), COMMAND), positive["command_by_commit"])
            self.assertIn("+- **Builders:** 1", positive["diff"])
            self.assertIn("+- **Builders:** 2", positive["diff"])
            write_json(directory / "activation.json", {"commit": start, "pushed_s": activation["pushed_s"],
                                                       "command": COMMAND})

            later = root / "later"
            make_complete(later, activated=allowed_row["pushed_s"] + 20)
            following = read_json(later / "archive/pushes.json")[2:]
            following[0].update(previous=allowed, previous_key=allowed_row["checkout_key"])
            for entry in (later / "archive").iterdir():
                if entry.is_dir() or entry.name == "timed.json":
                    entry.rename(archive / entry.name)
            pushes = [activation, unequal_row, equal_row, allowed_row, *following]
            write_json(archive / "pushes.json", pushes)
            expected = window(directory, archive)
            self.assertEqual([unequal, equal], [gap["commit"] for gap in expected["gaps"]])
            self.assertEqual("untimed settings-only push", expected["pushes"][2]["disposition"])
            self.assertEqual(("incomplete", LIMIT - 2), (expected["verdict"], expected["count"]))
            self.assertEqual(following[LIMIT - 3]["commit"], expected["pushes"][-1]["commit"])

            # Recreate the endpoint-only proofs written by the previous collector.
            def endpoint_proof(old, commits, *, equal_tree):
                new = commits[-1]
                args = (("log", "--reverse", "--format=%H", "-p", f"{old}..{new}") if equal_tree
                        else ("diff", old, new))
                return {"from": old, "through": new, "commits": commits, "paths": ["ORCHESTRATE.md"],
                        "diff": fixture_git(root, *args), "exclusion": SETTINGS_EXCLUSION,
                        "previous_command": COMMAND, "command": COMMAND}

            legacy = [activation,
                      dict(unequal_row, settings_range=endpoint_proof(start, [edit, unequal], equal_tree=False)),
                      dict(equal_row, equal_tree_range=endpoint_proof(unequal, [override, equal], equal_tree=True)),
                      dict(allowed_row, equal_tree_range=endpoint_proof(equal, [ordinary_edit, allowed],
                                                                       equal_tree=True)), *following]
            write_json(archive / "pushes.json", legacy)
            offline = window(directory, archive)
            self.assertEqual([unequal, equal, allowed], [gap["commit"] for gap in offline["gaps"]])
            recovered = window(directory, archive, common=common)
            self.assertEqual(expected["gaps"], recovered["gaps"])
            self.assertEqual(expected["count"], recovered["count"])
            self.assertEqual(positive, recovered["pushes"][2]["settings_range"])

            collector = Collector(common, archive)
            collector.poll(allowed_row["pushed_s"] + 10)
            self.assertEqual(expected, window(directory, archive))
            collector.poll(following[-1]["pushed_s"] + ROUTINE_AGE + 86400)
            self.assertEqual(expected, window(directory, archive))
            if destination := os.environ.get("WP25_RETENTION_EVIDENCE"):
                output = Path(destination)
                output.mkdir(parents=True, exist_ok=True)
                write_json(output / "restored-command-pushes.json", {
                    "legacy": legacy[1:4], "legacy_offline_gaps": offline["gaps"], "after_expiry": expected,
                })

    def test_equal_non_plan_endpoints_do_not_excuse_a_settings_edit_during_fetch(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            common = root / ".git"
            archive = root / "archive"
            archive.mkdir()
            fixture_git(root, "init", "-q")
            settings = f"- **Test command:** {COMMAND}\n"
            base = fixture_commit(root, "ORCHESTRATE.md", settings)
            fixture_git(root, "update-ref", "--create-reflog", "-m", "fetch", MAIN, base)
            start = fixture_commit(root, "docs/plans/STATUS.md", "activation")
            fixture_git(root, "update-ref", "-m", "update by push", MAIN, start)
            edited = fixture_commit(root, "ORCHESTRATE.md", settings + "- **Shared resources:** gpu: 2\n")
            restored = fixture_commit(root, "ORCHESTRATE.md", settings)
            fixture_git(root, "update-ref", "-m", "fetch", MAIN, restored)
            ending = fixture_commit(root, "docs/plans/STATUS.md", "after the fetch")
            fixture_git(root, "update-ref", "-m", "update by push", MAIN, ending)

            keys = [checkout_key(common, tip) for tip in (start, edited, restored)]
            self.assertEqual(keys[0], keys[2])
            self.assertNotEqual(keys[0], keys[1])
            collect_pushes(common, archive, [(0, float("inf"))])
            activation, push = read_json(archive / "pushes.json")
            self.assertEqual(ending, push["commit"])
            self.assertEqual(restored, push["previous"])
            proof = push["preceding_range"]
            self.assertEqual([edited, restored], proof["commits"])
            self.assertEqual(["ORCHESTRATE.md"], proof["paths"])
            self.assertIsNone(proof["exclusion"])
            write_json(root / "activation.json", {"commit": start, "pushed_s": activation["pushed_s"],
                                                  "command": COMMAND})
            audited = window(root, archive)
            self.assertEqual([{"commit": ending, "reason": "retained push order is discontinuous"}],
                             audited["gaps"])
            if destination := os.environ.get("WP25_RETENTION_EVIDENCE"):
                output = Path(destination)
                output.mkdir(parents=True, exist_ok=True)
                write_json(output / "restored-fetch.json", {"endpoint_and_edit_keys": keys, "proof": proof,
                                                           "audit": audited})

    def test_equal_key_push_requires_plan_only_history_after_expiry(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            common = root / ".git"
            archive = archive_path(common)
            directory = activation_window(archive, "post-WP25")
            directory.mkdir(parents=True)
            archive.mkdir()
            fixture_git(root, "init", "-q")

            def push(tip):
                fixture_git(root, "update-ref", "-m", "update by push", MAIN, tip)

            settings = f"- **Test command:** {COMMAND}\n"
            fixture_commit(root, "ORCHESTRATE.md", settings)
            input_path = "tools/xtask/README.md"
            plan_path = "docs/plans/STATUS.md"
            base = fixture_commit(root, input_path, "shared build input\n")
            fixture_git(root, "update-ref", "--create-reflog", "-m", "fetch", MAIN, base)
            start = fixture_commit(root, plan_path, "activation\n")
            push(start)
            plan = fixture_commit(root, plan_path, "only a plan\n")
            push(plan)
            edited = fixture_commit(root, input_path, "edited build input\n")
            restored = fixture_commit(root, input_path, "shared build input\n")
            batch = fixture_commit(root, plan_path, "plan bundled with restored input\n")
            push(batch)
            collect_pushes(common, archive, [(0, float("inf"))])
            activation, plan_push, batch_push = read_json(archive / "pushes.json")
            self.assertEqual((start, plan, batch), tuple(row["commit"] for row in
                                                       (activation, plan_push, batch_push)))
            for row in (plan_push, batch_push):
                self.assertEqual(row["checkout_key"], row["previous_key"])
            self.assertEqual([plan_path], plan_push["equal_tree_range"]["paths"])
            proof = batch_push["equal_tree_range"]
            self.assertEqual([plan_path, input_path], proof["paths"])
            self.assertEqual([edited, restored, batch], proof["commits"])
            self.assertEqual(2, proof["diff"].count(input_path))
            self.assertIsNone(proof["exclusion"])
            write_json(directory / "activation.json", {"commit": start, "pushed_s": activation["pushed_s"],
                                                       "command": COMMAND})

            later = root / "later"
            first = make_complete(later, activated=batch_push["pushed_s"] + 20)
            following = read_json(later / "archive/pushes.json")[2:]
            following[0].update(previous=batch, previous_key=batch_push["checkout_key"])
            for entry in (later / "archive").iterdir():
                if entry.is_dir() or entry.name == "timed.json":
                    entry.rename(archive / entry.name)
            pushes = [activation, plan_push, batch_push, *following]
            old_archive = [{key: value for key, value in row.items() if key != "equal_tree_range"}
                           for row in pushes]
            write_json(archive / "pushes.json", old_archive)
            recovered = window(directory, archive, common=common)
            self.assertEqual("plan-only push", recovered["pushes"][0]["disposition"])
            self.assertEqual([batch], [gap["commit"] for gap in recovered["gaps"]])
            self.assertEqual(("incomplete", LIMIT - 1), (recovered["verdict"], recovered["count"]))
            self.assertEqual(following[LIMIT - 2]["commit"], recovered["pushes"][-1]["commit"])
            self.assertEqual([plan, batch], [gap["commit"] for gap in window(directory, archive)["gaps"]])

            collector = Collector(common, archive)
            collector.poll(batch_push["pushed_s"] + 10)
            self.assertEqual(recovered, window(directory, archive))
            expired = archive / ("f" * 32)
            expired.mkdir()
            write_json(expired / "record.json", {"id": expired.name, "state": "incomplete",
                                                "started_s": activation["pushed_s"] - 2 * ROUTINE_AGE})
            collector.poll(following[-1]["pushed_s"] + ROUTINE_AGE + 86400)
            self.assertFalse(expired.exists())
            self.assertTrue((archive / first.name / "stdout.gz").is_file())
            self.assertEqual(recovered, window(directory, archive))
            if destination := os.environ.get("WP25_RETENTION_EVIDENCE"):
                output = Path(destination)
                output.mkdir(parents=True, exist_ok=True)
                write_json(output / "restored-build-input-push.json", recovered)

    def test_reflog_update_keeps_expired_routine_pushes_out_of_the_archive(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            common = root / ".git"
            archive = archive_path(common)
            windows = [activation_window(archive, name) for name in ("post-WP21", "post-WP22")]
            day = 86400
            now = 40 * day
            combined = {"pushes.json": [], "timed.json": []}
            for directory, days_ago in zip(windows, (35, 33), strict=True):
                make_complete(directory, activated=now - days_ago * day, seed=directory.name)
                fixture = directory / "archive"
                archive.mkdir(exist_ok=True)
                pushes = read_json(fixture / "pushes.json")[:-1]
                if combined["pushes.json"]:
                    prior = combined["pushes.json"][-1]
                    pushes[0].update(previous=prior["commit"], previous_key=prior["checkout_key"])
                combined["pushes.json"].extend(pushes)
                combined["timed.json"].extend(read_json(fixture / "timed.json"))
                for item in fixture.iterdir():
                    if item.is_dir():
                        item.rename(archive / item.name)

            def git(*args, stamp=now):
                return subprocess.check_output(
                    ["git", "-c", "user.name=Merge Test", "-c", "user.email=merge@example.invalid", *args],
                    cwd=root, env={**os.environ, "GIT_COMMITTER_DATE": f"@{stamp} +0000"},
                    text=True,
                ).strip()

            def push(title, stamp):
                git("commit", "--allow-empty", "-qm", title)
                tip = git("rev-parse", "HEAD")
                git("update-ref", "-m", "update by push", MAIN, tip, stamp=stamp)
                return tip

            git("init", "-q")
            (root / "ORCHESTRATE.md").write_text(f"- **Test command:** {COMMAND}\n")
            git("add", "ORCHESTRATE.md")
            git("commit", "-qm", "last protected push")
            tip = git("rev-parse", "HEAD")
            final = combined["pushes.json"][-1]
            final["commit"] = tip
            stamp = final["pushed_s"]
            for name, rows in combined.items():
                write_json(archive / name, rows)
            git("update-ref", "--create-reflog", "-m", "fetch", MAIN, tip, stamp=stamp)
            original = [window(directory, archive) for directory in windows]
            self.assertEqual([("pass", LIMIT)] * 2, [(a["verdict"], a["count"]) for a in original])

            def routine():
                return [row["commit"] for row in read_json(archive / "pushes.json") if row["pushed_s"] > stamp]

            collector = Collector(common, archive)
            expired = push("routine push after both windows", stamp + 100)
            collector.poll(stamp + 110)
            self.assertEqual([expired], routine())
            recent = push("recent routine push", now - 60)
            collector.poll(now - 59)
            self.assertEqual([recent], routine())
            newest = push("next routine push", now)
            collector.poll(now + 1)
            self.assertEqual([recent, newest], routine())
            following = push("another routine push in the same second", now)
            Collector(common, archive).poll(now + 2)
            self.assertEqual([recent, newest, following], routine())
            push_history = archive / "pushes.json"
            write_json(push_history, [row for row in read_json(push_history) if row["commit"] != newest])
            Collector(common, archive).poll(now + 3)
            self.assertEqual([recent, newest, following], routine())
            self.assertEqual(original, [window(directory, archive) for directory in windows])

    def test_activation_start_uses_rounded_ledger_and_exact_launcher_bounds(self):
        with tempfile.TemporaryDirectory() as scratch:
            window_dir = Path(scratch)
            first = make_complete(window_dir, over=6)
            archive = window_dir / "archive"
            pushes = read_json(archive / "pushes.json")
            start = pushes[0]["pushed_s"]
            pushes[0]["reflog_write_s"] = start + 0.49
            write_json(archive / "pushes.json", pushes)
            for command_start, launcher_start, verdict, count, over in (
                (0.47, 0.48, "pass", 20, 5),
                (0.47, 0.53, "incomplete", 19, 5),
                (0.57, 0.58, "miss", 20, 6),
            ):
                with self.subTest(launcher=launcher_start):
                    retime_first_run(archive, first, start + command_start, start + launcher_start)
                    result = window(window_dir, archive)
                    self.assertEqual((verdict, count, over), (result["verdict"], result["count"], result["over_300"]))
                    if verdict == "incomplete":
                        self.assertNotIn("seconds", result["pushes"][1])

    def test_four_day_readout_metrics_overdue_gpu_verdict_and_missing_records(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            window_dir = root / "post-WP32"
            archive = root / "archive"
            main_checks = root / "main-checks"
            gpu_runs = main_checks / "gpu-tests" / "runs"
            window_dir.mkdir()
            archive.mkdir()
            gpu_runs.mkdir(parents=True)

            activated = 1_800_000_000
            write_json(window_dir / "activation.json", {
                "commit": digest("wp32-enable"),
                "pushed_s": activated,
                "command": COMMAND,
            })

            def add_archived_run(index, started_s, seconds, exit_code, *, stdout_text, stderr_text="", lock=None):
                key = digest(f"tree-{index}")
                invocation = digest(f"inv-{index}")[:32]
                ending = started_s + seconds
                stem = f"{key[:24]}-{digest(COMMAND)[:16]}-42-{int(ending * 10 ** 9)}"
                row = {
                    "command": COMMAND, "started_s": started_s, "seconds": seconds,
                    "exit": exit_code, "lock": lock, "role": "build",
                    "stdout": f"/rotated/checks/{stem}.stdout",
                    "stderr": f"/rotated/checks/{stem}.stderr",
                }
                out_dir = archive / invocation
                out_dir.mkdir()
                for field, value in (("stdout", stdout_text), ("stderr", stderr_text)):
                    with gzip.open(out_dir / f"{field}.gz", "wt") as stream:
                        stream.write(value)
                write_json(out_dir / "record.json", {
                    "id": invocation, "state": "complete", "command": COMMAND,
                    "candidate": digest(f"cand-{index}"), "base": digest("base"),
                    "checkout_key": key, "started_s": started_s + 0.01,
                    "ended_s": ending - 0.1, "exit": exit_code, "host": "arm64",
                    "load_samples": [],
                    "streams": {"stdout": digest(stdout_text), "stderr": digest(stderr_text)},
                })
                write_json(out_dir / "ledger.json", {"id": invocation, "row": row})
                return row

            timed = [
                # Run 1: clean CPU-only pass (0 GPU attempts)
                add_archived_run(
                    1, activated + 100, 200.0, 0,
                    stdout_text="selected: the test binaries of 2 packages\nGPU tests: 0.0 s (0%)\n",
                ),
                # Run 2: failed check with timeout + GPU cases detected
                add_archived_run(
                    2, activated + 500, 400.0, 1,
                    stdout_text="test stopped at 10 s side by side: water-scene::river_gpu x\nGPU tests: 12.5 s (80%)\n",
                ),
                # Run 3: failed check with CPU-only GPU attempt sentinel
                add_archived_run(
                    3, activated + 900, 300.0, 1,
                    stdout_text="selected: the whole workspace\n",
                    stderr_text="panicked: thrum-cpu-only-gpu-attempt: gpu() called\n",
                ),
                # Run 4: unbound timed row (missing archive record must be visible)
                {
                    "command": COMMAND, "started_s": activated + 1200, "seconds": 250.0,
                    "exit": 0, "lock": None, "role": "build",
                    "stdout": "/rotated/checks/missing-archive-row.stdout",
                    "stderr": "/rotated/checks/missing-archive-row.stderr",
                },
            ]
            # 3 merge attempts: 2 accepted, 1 rejected (distinct from 2 check failures!)
            merges = [
                {"asked_s": activated + 50, "done_s": activated + 350, "ok": True, "conflicts": False, "main_broken": False},
                {"asked_s": activated + 400, "done_s": activated + 1000, "ok": False, "conflicts": False, "main_broken": False},
                {"asked_s": activated + 1000, "done_s": activated + 2200, "ok": True, "conflicts": False, "main_broken": False},
            ]
            locks = [
                {"lock": "merge", "asked_s": activated + 50, "got_s": activated + 60, "released_s": activated + 350},
                {"lock": "merge", "asked_s": activated + 400, "got_s": activated + 420, "released_s": activated + 1000},
            ]
            write_json(archive / "timed.json", timed)
            write_json(archive / "merges.json", merges)
            write_json(archive / "locks.json", locks)

            # Scheduled GPU verdict: passed at activated + 1000, then failed at activated + 5000
            write_json(gpu_runs / "1-pass.json", {
                "check": "gpu-tests", "kind": "tip", "commit": digest("good"),
                "result": "pass", "started_s": activated + 800, "finished_s": activated + 1000,
            })
            write_json(gpu_runs / "2-fail.json", {
                "check": "gpu-tests", "kind": "tip", "commit": digest("bad"),
                "result": "fail", "started_s": activated + 4800, "finished_s": activated + 5000,
            })

            # 1) Still collecting (1 day after activation): incomplete, GPU verdict overdue (>7200s)
            mid_now = activated + 86400
            mid = four_day_readout(archive, window_dir=window_dir, now_s=mid_now, main_checks_dir=main_checks)
            self.assertEqual(mid["status"], "incomplete")
            self.assertFalse(mid["complete"])
            self.assertEqual(mid["remaining_seconds"], 3 * 86400.0)
            self.assertEqual(mid["anchor"]["kind"], "activation")
            self.assertEqual(mid["anchor"]["pushed_s"], activated)
            # Check failures (2/4) distinguished from merge rejections (1/3)
            self.assertEqual((mid["check_runs"]["total"], mid["check_runs"]["failed"]), (4, 2))
            self.assertEqual(mid["check_runs"]["timeout_failed"], 1)
            self.assertEqual(mid["check_runs"]["median_duration_s"], 275.0)
            self.assertEqual((mid["merge_attempts"]["total"], mid["merge_attempts"]["rejected"]), (3, 1))
            self.assertEqual(mid["queue_wait_s"]["median_s"], 600.0)
            self.assertEqual(mid["queue_wait_s"]["count"], 3)
            # GPU attempts in merge: run 2 (gpu_cases) + run 3 (cpu_only_gpu_attempt) = 2/4
            self.assertEqual(mid["gpu_attempts_in_merge"]["total_runs"], 2)
            self.assertEqual(mid["gpu_attempts_in_merge"]["denominator_runs"], 4)
            self.assertEqual(mid["gpu_attempts_in_merge"]["runs_with_gpu_cases"], 1)
            self.assertEqual(mid["gpu_attempts_in_merge"]["runs_with_cpu_only_gpu_attempt_error"], 1)
            # Missing archive record is visible
            self.assertEqual(mid["missing_records"]["missing_archive_runs"], 1)
            self.assertEqual(mid["missing_records"]["missing_sources"], [])
            # Overdue GPU verdict: latest pass was at activated+1000, age = 85400s > 7200s
            self.assertTrue(mid["scheduled_gpu_verdicts"]["overdue"])
            self.assertEqual(mid["scheduled_gpu_verdicts"]["age_seconds"], 85400.0)
            self.assertEqual(mid["scheduled_gpu_verdicts"]["latest_run"]["result"], "fail")
            self.assertEqual(mid["baseline_dec07"], BASELINE_DEC07)

            # 2) Fresh GPU verdict at activated + 4d - 1800s -> complete and not overdue
            end_s = activated + FOUR_DAY_SECONDS
            write_json(gpu_runs / "3-pass.json", {
                "check": "gpu-tests", "kind": "tip", "commit": digest("good2"),
                "result": "pass", "started_s": end_s - 2000, "finished_s": end_s - 1800,
            })
            done = four_day_readout(archive, window_dir=window_dir, now_s=end_s + 10, main_checks_dir=main_checks)
            self.assertEqual(done["status"], "complete")
            self.assertTrue(done["complete"])
            self.assertEqual(done["remaining_seconds"], 0.0)
            self.assertFalse(done["scheduled_gpu_verdicts"]["overdue"])
            self.assertEqual(done["scheduled_gpu_verdicts"]["age_seconds"], 1800.0)

            # 3) Missing main-checks source is visible
            missing = four_day_readout(archive, window_dir=window_dir, now_s=end_s, main_checks_dir=root / "absent")
            self.assertIn("main-checks/gpu-tests/runs", missing["missing_records"]["missing_sources"])
            self.assertTrue(missing["scheduled_gpu_verdicts"]["overdue"])


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--fixtures":
        make_fixtures(Path(sys.argv[2]))
    else:
        unittest.main()
