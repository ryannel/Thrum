"""Local scheduler drill and partition proof for hourly `gpu-tests` (GATE-TIME WP29)."""
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import device_tests  # noqa: E402


def load_orchestrate():
    """Load the installed orchestrate script, matching test_exact_baselines.py."""
    path = os.environ.get("ORCHESTRATE_SCRIPT")
    if not path:
        def version(script):
            try:
                return tuple(int(part) for part in script.parents[4].name.split("."))
            except ValueError:
                return ()
        candidates = [
            script
            for host in ("claude", "codex")
            for script in (Path.home() / f".{host}/plugins/cache/ryannel-skills/orchestrate").glob(
                "*/skills/orchestration/lead/scripts/agent_loop.py"
            )
            if version(script) >= (3, 5, 0)
        ]
        path = str(max(candidates, key=version)) if candidates else None
    if not path or not Path(path).is_file():
        return None
    try:
        spec = importlib.util.spec_from_file_location("agent_loop", path)
        module = importlib.util.module_from_spec(spec)
        sys.modules[spec.name] = module
        spec.loader.exec_module(module)
        return module
    except PermissionError:
        return None


def git(cwd, *args):
    result = subprocess.run(
        ["git", "-C", str(cwd), *args],
        capture_output=True,
        text=True,
        check=True,
    )
    return result.stdout.strip()


class GpuTestsScheduleTest(unittest.TestCase):
    def test_inventory_partitions_hourly_gpu_and_cpu_cases(self):
        entries = device_tests.load(ROOT)
        ws_gpu = device_tests.select(entries, "workspace", device=True)
        ws_cpu = device_tests.select(entries, "workspace", device=False)
        dp_gpu = device_tests.select(entries, "draw-probe", device=True)
        dp_cpu = device_tests.select(entries, "draw-probe", device=False)

        self.assertGreater(len(ws_gpu), 0)
        self.assertGreater(len(ws_cpu), 0)
        self.assertTrue(ws_gpu.isdisjoint(ws_cpu))
        self.assertEqual(len(dp_gpu), 4)
        self.assertEqual(len(dp_cpu), 0)
        self.assertEqual({case for _, case in dp_gpu}, device_tests.draw_tests(ROOT))

    def test_orchestrate_md_declares_the_gpu_and_cpu_partition(self):
        text = (ROOT / "ORCHESTRATE.md").read_text()
        self.assertIn("**Main-branch check gpu-tests:**", text)
        self.assertIn("./dev gpu-tests --workspace", text)
        self.assertIn("**Main-branch check workspace-tests:**", text)
        self.assertIn("./dev check-all", text)

        loop = load_orchestrate()
        if loop is None:
            self.skipTest("ORCHESTRATE_SCRIPT is not readable in this environment")
        problems = []
        checks = loop.main_check_lines(text, problems)
        self.assertEqual(problems, [])
        self.assertIn("gpu-tests", checks)
        self.assertIn("workspace-tests", checks)

        gpu = checks["gpu-tests"]
        cpu = checks["workspace-tests"]
        # The cadence is the lead's to tune for load (ORCHESTRATE.md); the device suite and its
        # complementary CPU partition run on the same one, no longer apart than two hours.
        self.assertGreater(gpu["every_s"], 0.0)
        self.assertLessEqual(gpu["every_s"], 7200.0)
        self.assertEqual(gpu["locks"], ["gpu"])
        self.assertGreaterEqual(gpu["timeout_s"], 1800.0)
        self.assertIn("./dev gpu-tests --workspace", gpu["command"])
        self.assertIn("exit 75", gpu["command"])

        self.assertEqual(cpu["every_s"], gpu["every_s"])
        self.assertEqual(cpu["locks"], [])
        self.assertEqual(cpu["command"], "./dev check-all")

    def test_local_scheduler_drill_empty_history_pass_bisect_and_unavailable(self):
        loop = load_orchestrate()
        if loop is None:
            self.skipTest("ORCHESTRATE_SCRIPT is not readable in this environment")

        # Extract the exact registered command from this repository's ORCHESTRATE.md.
        problems = []
        real_checks = loop.main_check_lines((ROOT / "ORCHESTRATE.md").read_text(), problems)
        self.assertEqual(problems, [])
        gpu_cmd = real_checks["gpu-tests"]["command"]

        with tempfile.TemporaryDirectory(prefix="thrum-wp29-drill-") as temp:
            repo = Path(temp) / "repo"
            repo.mkdir()
            git(repo, "init", "-b", "main")
            git(repo, "config", "user.name", "WP29 Drill")
            git(repo, "config", "user.email", "wp29@example.invalid")

            def commit(subject, files):
                for rel, content in files.items():
                    path = repo / rel
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_text(content)
                    if rel == "dev":
                        path.chmod(0o755)
                git(repo, "add", "-A")
                git(repo, "commit", "-m", subject)
                return git(repo, "rev-parse", "HEAD")

            orchestrate_md = "\n".join([
                "# Orchestrate project settings: Drill",
                "- **Plans:** docs/plans",
                "- **Evidence:** .orchestrate/evidence",
                "- **Test command:** ./dev check",
                "- **Merge:** local",
                "- **Branch:** main",
                "- **Shared resources:** gpu: 2",
                f"- **Main-branch check gpu-tests:** `{gpu_cmd}`; every 1h; lock gpu; timeout 30m",
                "- **Main-branch check workspace-tests:** `./dev check-all`; every 1h; timeout 60m",
                "",
            ])
            mock_dev = """#!/usr/bin/env bash
set -euo pipefail
if [[ "${1:-}" == "gpu-tests" && "${2:-}" == "--workspace" ]]; then
  if [[ "${THRUM_GPU_AVAILABLE:-1}" == "0" ]]; then
    echo "gpu-tests: required GPU device unavailable; withholding pass" >&2
    exit 75
  fi
  state="$(cat state.txt)"
  echo "gpu-tests manifest: 1 workspace device cases, 0 draw-probe device cases (1 total)"
  if [[ "$state" == "pass" ]]; then
    echo "gpu-tests summary: 1 passed, 0 failed"
    exit 0
  fi
  echo "FAIL  thrum-render::it gpu_probe_case" >&2
  exit 1
fi
exit 0
"""
            # Commit 0: pre-enabling revision (no "gpu-tests" in tools/xtask/src/main.rs).
            c0_pre = commit("GATE-TIME WP28: pre-enabling baseline", {
                "ORCHESTRATE.md": orchestrate_md,
                "docs/plans/RENDER/DONE.json": json.dumps({"module": "RENDER", "work_packages": []}),
                "docs/plans/SEA/DONE.json": json.dumps({"module": "SEA", "work_packages": []}),
                "tools/xtask/src/main.rs": "fn main() {}\n",
                "dev": mock_dev,
                "state.txt": "pass\n",
            })

            prof = loop.profile(repo, read_tip=False)
            spec = prof["main_checks"]["gpu-tests"]
            folder = loop.main_check_dir(repo, "gpu-tests")

            # 1. Pre-enabling revision must exit 75 (unjudged), never fail.
            r0 = loop.main_check_runner(repo, prof, "gpu-tests", spec, force=True)
            self.assertEqual(r0["result"], "unjudged")
            self.assertEqual(r0["commit"], c0_pre)

            # 2. Enabling commit with a failing test and empty passing history.
            c1_fail = commit("GATE-TIME WP29: enable gpu-tests", {
                "tools/xtask/src/main.rs": 'fn main() { let _ = "gpu-tests"; }\n',
                "state.txt": "fail\n",
            })
            r1 = loop.main_check_runner(repo, prof, "gpu-tests", spec, force=True)
            self.assertEqual(r1["result"], "fail")
            self.assertEqual(r1["commit"], c1_fail)
            rows = loop.main_check_runs(folder, unjudged=True)
            fail_row = next(r for r in rows if r["commit"] == c1_fail and r["kind"] == "tip")
            self.assertEqual(len(fail_row["attempts"]), 2)
            self.assertIsNone(fail_row["last_pass"])
            self.assertEqual(fail_row["bisect"], "none")
            self.assertIn("no earlier pass", fail_row["bisect_why"])

            # 3. Repaired main establishes a complete passing ancestor.
            c2_pass = commit("GATE-TIME WP29: repair initial failure", {
                "state.txt": "pass\n",
            })
            r2 = loop.main_check_runner(repo, prof, "gpu-tests", spec, force=True)
            self.assertEqual(r2["result"], "pass")
            self.assertEqual(r2["commit"], c2_pass)
            cover_state, cover_row = loop.main_check_cover(repo, loop.main_check_runs(folder), c2_pass)
            self.assertEqual(cover_state, "pass")
            self.assertEqual(cover_row["commit"], c2_pass)

            # 4. Intervening good change, then persistent fault, then another commit -> bisect finds culprit & owner.
            _c3_good = commit("SEA WP1: intervening good change", {
                "sea.txt": "good\n",
            })
            c4_bad = commit("RENDER WP2: introduce persistent GPU fault", {
                "render.txt": "broken\n",
                "state.txt": "fail\n",
            })
            c5_tip = commit("SEA WP2: unrelated follow-up", {
                "sea.txt": "still good\n",
            })
            r5 = loop.main_check_runner(repo, prof, "gpu-tests", spec, force=True)
            self.assertEqual(r5["result"], "fail")
            self.assertEqual(r5["commit"], c5_tip)
            self.assertEqual(r5["culprit"]["commit"], c4_bad)
            self.assertEqual(r5["culprit"]["modules"], ["RENDER"])

            # 5. Fix on main establishes a fresh pass, then unavailable hardware preserves it and stays due.
            c6_fixed = commit("RENDER WP2: fix GPU fault", {
                "state.txt": "pass\n",
            })
            r6 = loop.main_check_runner(repo, prof, "gpu-tests", spec, force=True)
            self.assertEqual(r6["result"], "pass")
            self.assertEqual(r6["commit"], c6_fixed)

            c7_after = commit("SEA WP3: commit during unavailable GPU window", {
                "sea.txt": "after\n",
            })
            with patch.dict(os.environ, {"THRUM_GPU_AVAILABLE": "0"}):
                r7 = loop.main_check_runner(repo, prof, "gpu-tests", spec, force=True)
            self.assertEqual(r7["result"], "unjudged")
            self.assertEqual(r7["commit"], c7_after)

            # Last pass is preserved on c6_fixed, and c7_after receives no false pass.
            judged_rows = loop.main_check_runs(folder, unjudged=False)
            all_rows = loop.main_check_runs(folder, unjudged=True)
            self.assertEqual(loop.main_check_cover(repo, judged_rows, c6_fixed)[0], "pass")
            self.assertEqual(loop.main_check_cover(repo, judged_rows, c7_after), (None, None))
            # Unjudged run is visible in all_rows and becomes due again once every_s has elapsed.
            unjudged_row = next(r for r in all_rows if r["commit"] == c7_after)
            self.assertEqual(unjudged_row["result"], "unjudged")
            with patch.object(time, "time", return_value=unjudged_row["started_s"] + spec["every_s"] + 1.0):
                self.assertTrue(loop.main_check_due(spec, all_rows, None, c7_after))


if __name__ == "__main__":
    unittest.main()
