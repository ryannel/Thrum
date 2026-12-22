"""Local scheduler drill and partition proof for hourly `gpu-tests` (GATE-TIME WP29), the
own bound of each main-branch line: `gpu-tests` and `workspace-tests` (GATE-TIME WP40), and the
GPU slot the device commands take themselves, with no lock on their lines (GATE-TIME WP41)."""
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
import shape_rules  # noqa: E402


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


def slot_wait(command):
    """The seconds a line's command lets its GPU slot requests wait (GATE-TIME WP41)."""
    value = command.split("THRUM_GPU_SLOT_WAIT_SECS=", 1)[1].split()[0]
    return float(value)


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
        # The cadence is the lead's to tune for load (ORCHESTRATE.md), within each line's own bound
        # (GATE-TIME WP40): the device suite no further apart than two hours, the owner's detection
        # budget for a GPU-only regression, and the complementary CPU partition every four hours.
        self.assertGreater(gpu["every_s"], 0.0)
        self.assertLessEqual(gpu["every_s"], 7200.0)
        # GATE-TIME WP41: the line takes no lock and asks the command to take its own GPU slot,
        # only around its device pass, with a wait the timeout leaves room for.
        self.assertEqual(gpu["locks"], [])
        self.assertGreaterEqual(gpu["timeout_s"], 1800.0)
        self.assertIn("THRUM_GPU_SLOT=take THRUM_GPU_SLOT_WAIT_SECS=", gpu["command"])
        self.assertIn("./dev gpu-tests --workspace", gpu["command"])
        self.assertIn("exit 75", gpu["command"])
        self.assertLess(slot_wait(gpu["command"]), gpu["timeout_s"])

        self.assertIn("long-tests", checks)
        long = checks["long-tests"]
        self.assertEqual(long["locks"], [])
        self.assertIn("THRUM_GPU_SLOT=take THRUM_GPU_SLOT_WAIT_SECS=", long["command"])
        self.assertIn("./dev long-tests", long["command"])
        self.assertLess(slot_wait(long["command"]), long["timeout_s"])

        self.assertGreater(cpu["every_s"], 0.0)
        self.assertLessEqual(cpu["every_s"], 14400.0)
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

            child_shim = Path(__file__).with_name("child_fixture_exec.sh").resolve()

            def commit(subject, files):
                for rel, content in files.items():
                    path = repo / rel
                    path.parent.mkdir(parents=True, exist_ok=True)
                    if rel == "dev":
                        if not path.is_symlink():
                            path.unlink(missing_ok=True)
                            path.symlink_to(child_shim)
                        (repo / "dev.body").write_text(content)
                    else:
                        path.write_text(content)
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
                f"- **Main-branch check gpu-tests:** `{gpu_cmd}`; every 1h; timeout 45m",
                "- **Main-branch check workspace-tests:** `./dev check-all`; every 1h; timeout 60m",
                "",
            ])
            mock_dev = """#!/usr/bin/env bash
set -euo pipefail
if [[ "${1:-}" == "gpu-tests" && "${2:-}" == "--workspace" ]]; then
  if [[ "${THRUM_GPU_SLOT:-}" != "take" ]]; then
    echo "gpu-tests: the settings line did not ask for its own GPU slot" >&2
    exit 1
  fi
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
                "tools/xtask/src/gpu_slot.rs": "const SLOT_ENV: &str = \"THRUM_GPU_SLOT\";\n",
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


class InventoryMergesTest(unittest.TestCase):
    """Two branches that each add a line to the device inventory combine with no conflict (GATE-TIME WP36)."""

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name).resolve()
        # The repository's own attributes, so the merge rule under test is the committed one.
        self.write(".gitattributes", (ROOT / ".gitattributes").read_text())
        self.write("crates/engine/Cargo.toml", '[package]\nname = "engine"\nversion = "0.1.0"\n')
        self.write("crates/engine/src/lib.rs", "")
        self.write(".config/long-tests.txt", "")
        self.write(device_tests.PATHS, "# none\n")
        self.write_tests("it", ["publication", "parse_layout", "retired"])
        self.write(device_tests.INVENTORY, "".join([
            "# Nextest binary ID\tFully qualified case\tRequirement\tConfigurations\tRust source anchor\n",
            self.line("it", "publication", "device"),
            self.line("it", "parse_layout", "cpu"),
            self.line("it", "retired", "cpu"),
        ]))
        self.git("init", "-q", "-b", "main")
        self.commit("base")

    def write(self, path, text):
        destination = self.root / path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(text)

    def write_tests(self, binary, names):
        self.write(f"crates/engine/tests/{binary}.rs", "".join(f"#[test]\nfn {name}() {{}}\n" for name in names))

    @staticmethod
    def line(binary, case, requirement):
        return f"engine::{binary}\t{case}\t{requirement}\tworkspace\tcrates/engine/tests/{binary}.rs\n"

    def git(self, *args, check=True):
        # Neither the user's nor the system's configuration (hooks, signing, merge tools) applies.
        env = {**os.environ, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
               "GIT_AUTHOR_NAME": "fixture", "GIT_AUTHOR_EMAIL": "fixture@example.invalid",
               "GIT_COMMITTER_NAME": "fixture", "GIT_COMMITTER_EMAIL": "fixture@example.invalid"}
        return subprocess.run(["git", "-C", str(self.root), *args], capture_output=True, text=True,
                              check=check, env=env)

    def commit(self, message):
        self.git("add", "-A")
        self.git("commit", "-q", "-m", message)

    def branch(self, name, tests=None, lines=(), remove=None):
        """A branch from main that adds the test file `tests` = (binary, names), appends `lines` to
        the inventory, and with `remove` = (binary, kept names, line) retires a case and its line."""
        self.git("checkout", "-q", "-b", name, "main")
        if tests:
            self.write_tests(*tests)
        inventory = self.root / device_tests.INVENTORY
        text = inventory.read_text()
        if remove:
            binary, kept, line = remove
            self.write_tests(binary, kept)
            text = text.replace(line, "")
        inventory.write_text(text + "".join(lines))
        self.commit(name)
        self.git("checkout", "-q", "main")

    def combine(self, how, onto, other):
        """Combine `other` with `onto` by merge or rebase on a scratch branch; return any failure's output."""
        self.git("checkout", "-q", "-B", "combined", onto if how == "merge" else other)
        if how == "merge":
            result = self.git("merge", "-q", "--no-edit", other, check=False)
        else:
            result = self.git("rebase", "-q", onto, check=False)
        if result.returncode:
            self.git("merge", "--abort", check=False)
            self.git("rebase", "--abort", check=False)
            return result.stdout + result.stderr
        return None

    def inventory(self):
        return (self.root / device_tests.INVENTORY).read_text()

    def refusals(self):
        """The inventory guard's refusals for the checkout, as the repository guards report them."""
        sites = shape_rules.inventory(self.root)[1]
        return [why for _, _, rule, why in sites["refused"] if rule == device_tests.RULE]

    def two_branches(self):
        device = self.line("draw", "draws_frame", "device")
        cpu = self.line("pack", "packs_rows", "cpu")
        self.branch("device", ("draw", ["draws_frame"]), [device])
        self.branch("cpu", ("pack", ["packs_rows"]), [cpu])
        return device, cpu

    def test_inventory_merges_device_and_cpu_branches_by_merge_and_rebase_in_either_order(self):
        device, cpu = self.two_branches()
        for how in ("merge", "rebase"):
            for onto, other in (("device", "cpu"), ("cpu", "device")):
                with self.subTest(how=how, onto=onto):
                    self.assertIsNone(self.combine(how, onto, other))
                    self.assertEqual(self.git("status", "--porcelain").stdout, "")
                    inventory = self.inventory()
                    self.assertEqual(inventory.count(device), 1)
                    self.assertEqual(inventory.count(cpu), 1)
                    self.assertNotIn("<<<<<<<", inventory)
                    self.assertEqual(self.refusals(), [])
                    self.git("checkout", "-q", "main")

    def test_inventory_merges_conflict_under_gits_default_merge(self):
        # The control: the same two branches conflict in the inventory without the union rule.
        self.write(".gitattributes", "")
        self.commit("no attributes")
        self.two_branches()
        for how in ("merge", "rebase"):
            with self.subTest(how=how):
                conflict = self.combine(how, "device", "cpu")
                self.assertIsNotNone(conflict)
                self.assertIn(device_tests.INVENTORY, conflict)
                self.git("checkout", "-q", "main")

    def test_inventory_merges_still_refuse_a_stale_line_and_a_missing_line(self):
        # One branch retires a case and its line; the other appends a line beside it. The union keeps
        # the retired line, and the guard refuses the combined file for it.
        retired = self.line("it", "retired", "cpu")
        self.branch("retire", remove=("it", ["publication", "parse_layout"], retired))
        self.branch("cpu", ("pack", ["packs_rows"]), [self.line("pack", "packs_rows", "cpu")])
        self.assertIsNone(self.combine("merge", "retire", "cpu"))
        self.assertIn(retired, self.inventory())
        refusals = self.refusals()
        self.assertTrue(any("stale test anchor" in why and why.endswith(" retired: crates/engine/tests/it.rs")
                            for why in refusals), refusals)
        self.git("checkout", "-q", "main")

        # A combined file that lacks the line of a case that exists is refused too.
        self.branch("unlisted", ("extra", ["unlisted_case"]))
        self.branch("device", ("draw", ["draws_frame"]), [self.line("draw", "draws_frame", "device")])
        self.assertIsNone(self.combine("merge", "unlisted", "device"))
        refusals = self.refusals()
        self.assertTrue(any("missing classification for unlisted_case" in why for why in refusals), refusals)


if __name__ == "__main__":
    unittest.main()
