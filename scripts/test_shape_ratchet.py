"""Real scratch Git history: no remote, branch name or review-base parameter."""
import contextlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import shape_rules as shapes


class Ratchet(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name) / "repo"
        self.root.mkdir()
        self.git("init", "-q")
        self.git("config", "user.email", "fixture@example.invalid")
        self.git("config", "user.name", "Shape fixture")
        self.write("crates/engine/Cargo.toml", '[package]\nname="engine"\n')
        self.write("crates/engine/src/lib.rs", 'pub fn first() -> Result<(), String> { todo!() }')
        self.assertEqual(self.tighten(), [])
        self.commit()

    def git(self, *args):
        return subprocess.check_output(["git", "-C", str(self.root), *args], text=True, stderr=subprocess.STDOUT)

    def write(self, relative, text):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def commit(self):
        self.git("add", ".")
        self.git("commit", "-qm", "fixture")

    def tighten(self):
        with contextlib.redirect_stdout(io.StringIO()):
            return shapes.check(self.root, tighten=True)

    def check(self, root=None):
        with contextlib.redirect_stdout(io.StringIO()):
            return shapes.check(root or self.root)

    def inflate(self):
        self.write("crates/engine/src/new.rs", '// new source\npub fn second() -> Result<(), String> { todo!() }')
        current = shapes.inventory(self.root)[0]
        shapes.save_baseline(self.root / shapes.BASELINE, current)

    def test_uncommitted_committed_second_worktree_and_recovery(self):
        self.write("crates/engine/src/new.rs", 'pub fn second() -> Result<(), String> { todo!() }')
        self.assertTrue(self.check())
        self.assertTrue(self.tighten())
        self.inflate()
        self.assertIn("crates/engine/src/new.rs:2: string-errors:", "\n".join(self.check()))
        self.commit()
        self.assertTrue(self.check())
        other = Path(self.directory.name) / "other"
        self.git("worktree", "add", "--detach", str(other), "HEAD")
        self.assertTrue(self.check(other))
        (self.root / "crates/engine/src/new.rs").unlink()
        self.assertEqual(self.tighten(), [])
        self.assertEqual(self.check(), [])
        self.commit()
        # A committed reduction establishes a strictly lower mark.
        self.write("crates/engine/src/lib.rs", "")
        self.assertEqual(self.tighten(), [])
        self.commit()
        self.inflate()
        self.assertTrue(self.check())

    def test_deleting_then_restoring_a_baseline_keeps_earlier_lows(self):
        (self.root / shapes.BASELINE).unlink()
        self.commit()
        self.inflate()
        self.commit()
        self.assertIn("exceeds historical low", "\n".join(self.check()))

    def test_move_and_split_carry_allowance(self):
        self.write("crates/engine/src/first.rs", (self.root / "crates/engine/src/lib.rs").read_text())
        self.write("crates/engine/src/lib.rs", "mod first;")
        self.assertEqual(self.tighten(), [])
        self.commit()
        self.assertEqual(self.check(), [])
        (self.root / "crates/engine/src/first.rs").rename(self.root / "crates/engine/src/moved.rs")
        self.assertEqual(self.tighten(), [])
        self.commit()
        self.assertEqual(self.check(), [])

    def test_moved_base_requires_first_registration_at_new_counts(self):
        # Main has no rule yet; the builder registers it on a private branch.
        (self.root / shapes.BASELINE).unlink()
        self.git("add", "-u")
        self.git("commit", "--amend", "--no-edit", "-q")
        self.git("branch", "-M", "main")
        self.git("checkout", "-qb", "builder")
        self.assertEqual(self.tighten(), [])
        self.commit()
        self.git("checkout", "main")
        self.write("crates/engine/src/new.rs", 'pub fn second() -> Result<(), String> { todo!() }')
        self.commit()
        self.git("checkout", "builder")
        self.git("rebase", "main")
        self.assertTrue(self.check())
        self.assertTrue(self.tighten())
        # Remake only unpublished builder history. Every replacement commit's
        # baseline equals its tree; no commit raises an already registered mark.
        self.git("reset", "--soft", "main")
        self.assertEqual(self.tighten(), [])
        self.commit()
        self.assertEqual(self.check(), [])
        revisions = self.git("rev-list", "main..HEAD").splitlines()
        self.assertEqual(len(revisions), 1)
        recorded = json.loads(self.git("show", f"{revisions[0]}:{shapes.BASELINE}"))
        self.assertEqual(recorded, shapes.inventory(self.root)[0])
        self.assertEqual(sum(recorded["rules"]["string-errors"]["files"].values()), 2)

    def _device_cases(self, *cases):
        self.write("crates/engine/tests/it.rs", "\n".join(
            f"#[test]\nfn {name}() {{ {body} }}" for name, body, _ in cases
        ))
        self.write(shapes.device_tests.INVENTORY, "\n".join(
            f"engine::it\t{name}\t{requirement}\tworkspace\tcrates/engine/tests/it.rs"
            for name, _, requirement in cases
        ))
        self.write(shapes.device_tests.PATHS, "# no script or doc device paths\n")

    def _register_device_cases(self):
        # The repository had no device rule before the inventory was registered.
        baseline_path = self.root / shapes.BASELINE
        previously = json.loads(baseline_path.read_text())
        del previously["rules"]["device-tests"]
        shapes.save_baseline(baseline_path, previously)
        self.git("add", ".")
        self.git("commit", "--amend", "--no-edit", "-q")
        gpu = ("publication", "open_device();", "device")
        cpu = ("parse_layout", "parse();", "cpu")
        self._device_cases(gpu, cpu)
        self.assertEqual(self.tighten(), [])
        self.commit()
        return gpu, cpu

    def test_device_count_refuses_an_increase_in_a_mixed_target(self):
        gpu, cpu = self._register_device_cases()
        added = ("new_publication", "open_device();", "device")
        self._device_cases(gpu, cpu, added)
        self.assertIn("device-tests: total 2 exceeds historical low 1", "\n".join(self.tighten()))

    def test_device_count_stays_the_same_when_a_case_is_renamed(self):
        gpu, cpu = self._register_device_cases()
        renamed = ("submitted_publication", gpu[1], gpu[2])
        self._device_cases(renamed, cpu)
        self.assertEqual(self.tighten(), [])
        self.commit()
        self.assertEqual(self.check(), [])
        self.assertEqual(shapes.inventory(self.root)[0]["rules"]["device-tests"]["files"],
                         {"crates/engine/tests/it.rs": 1})

    def test_device_count_records_the_lower_ceiling_after_cpu_conversion(self):
        gpu, cpu = self._register_device_cases()
        self._device_cases((gpu[0], "compare_cpu_publications();", "cpu"), cpu)
        self.assertEqual(self.tighten(), [])
        self.commit()
        self.assertEqual(self.check(), [])
        self.assertEqual(shapes.inventory(self.root)[0]["rules"]["device-tests"]["files"], {})
        self._device_cases(gpu, cpu)
        self.assertIn("device-tests: total 1 exceeds historical low 0", "\n".join(self.tighten()))

    def test_device_count_refuses_a_baseline_edit_above_the_historical_low(self):
        gpu, cpu = self._register_device_cases()
        original = shapes.inventory(self.root)[0]
        self._device_cases((gpu[0], "compare_cpu_publications();", "cpu"), cpu)
        self.assertEqual(self.tighten(), [])
        self.commit()

        # Only the baseline is inflated, and even a version edit does not reset this rule.
        original["rules"]["device-tests"]["version"] += 1
        shapes.save_baseline(self.root / shapes.BASELINE, original)
        self.assertIn("device-tests: total 1 exceeds historical low 0", "\n".join(self.check()))
        self.commit()
        self.assertIn("device-tests: total 1 exceeds historical low 0", "\n".join(self.check()))

    def test_new_rule_and_version_start_history(self):
        baseline = json.loads((self.root / shapes.BASELINE).read_text())
        del baseline["rules"]["path-attribute"]
        shapes.save_baseline(self.root / shapes.BASELINE, baseline)
        self.commit()
        current = shapes.inventory(self.root)[0]
        # A previously absent rule name starts at its registration count.
        current["rules"]["new-rule"] = {"version": 1, "files": {"fixture.rs": 5}}
        self.assertEqual(shapes.history_errors(self.root, current)[0], [])
        current["rules"]["string-errors"] = {"version": shapes.RULES["string-errors"][0] + 1, "files": {"fixture.rs": 9}}
        self.assertEqual(shapes.history_errors(self.root, current)[0], [])
        # Merely changing the baseline version cannot bypass the live matcher.
        shapes.save_baseline(self.root / shapes.BASELINE, current)
        self.assertTrue(self.check())

    def test_new_registration_and_matcher_version_pass_tree_check(self):
        baseline = json.loads((self.root / shapes.BASELINE).read_text())
        # Make a history in which this rule has not yet been registered.
        del baseline["rules"]["path-attribute"]
        shapes.save_baseline(self.root / shapes.BASELINE, baseline)
        self.git("add", ".")
        self.git("commit", "--amend", "--no-edit", "-q")
        self.write("crates/engine/src/lib.rs", '#[path="local.rs"] mod local;')
        self.assertEqual(self.tighten(), [])
        self.commit()
        self.assertEqual(self.check(), [])
        self.inflate()
        version, section, remedy = shapes.RULES["string-errors"]
        with patch.dict(shapes.RULES, {"string-errors": (version + 1, section, remedy)}):
            self.assertEqual(self.tighten(), [])
            self.commit()
            self.assertEqual(self.check(), [])

    # A case cut (GATE-TIME WP50.3): one long device case replaced by several, recorded in the cut list.
    CUT_ROW = "engine::it\tpublication\tGATE-TIME/WP50.1\t{}"
    LONG = "ignored:workspace, long:engine:it:release"

    def _long_cases(self, *cases, cut=(), item=None, extra=()):
        """Long device cases of `engine::it`, plus `extra` (name, requirement, variants), and cut rows."""
        self.write("crates/engine/tests/it.rs", "\n".join(
            [f'#[test]\n#[ignore = "long: frames"]\nfn {name}() {{ open_device(); }}' for name in cases]
            + [f"#[test]\nfn {name}() {{ open_device(); }}" for name, _, _ in extra]))
        self.write(shapes.device_tests.INVENTORY, "\n".join(
            [f"engine::it\t{name}\tdevice\t{self.LONG}\tcrates/engine/tests/it.rs" for name in cases]
            + [f"engine::it\t{name}\t{requirement}\t{variants}\tcrates/engine/tests/it.rs"
               for name, requirement, variants in extra]))
        self.write(shapes.device_tests.PATHS, "# no script or doc device paths\n")
        self.write(".config/long-tests.txt", "engine it release\n")
        ask = {"id": "WP50.1", "statement": "s", "ask": "Do the cases prove what the cut case proved?"}
        self.write("docs/plans/GATE-TIME/DONE.json", json.dumps(
            {"work_packages": [{"id": "WP50", "status": "in_progress", "items": [item or ask]}]}))
        cuts = shapes.device_tests.CUTS
        if cut:
            self.write(cuts, "# fixture cut list\n" + "".join(row + "\n" for row in cut))
        elif (self.root / cuts).exists():
            (self.root / cuts).unlink()

    def _register_long_case(self):
        baseline_path = self.root / shapes.BASELINE
        previously = json.loads(baseline_path.read_text())
        # Neither the device rule nor the main-tier list was registered before.
        del previously["rules"]["device-tests"], previously["rules"]["main-tier"]
        shapes.save_baseline(baseline_path, previously)
        self.git("add", ".")
        self.git("commit", "--amend", "--no-edit", "-q")
        self._long_cases("publication")
        self.assertEqual(self.tighten(), [])
        self.commit()
        # The landing that cuts a main-tier case raises the `main-tier` rule's version.
        version, section, remedy = shapes.RULES["main-tier"]
        raised = patch.dict(shapes.RULES, {"main-tier": (version + 1, section, remedy)})
        raised.start()
        self.addCleanup(raised.stop)

    def _cut(self, *cases):
        return [self.CUT_ROW.format(case) for case in cases]

    def _device_total(self):
        return sum(shapes.inventory(self.root)[0]["rules"]["device-tests"]["files"].values())

    def _refusal(self, why):
        refused = "\n".join(self.check())
        self.assertIn(why, refused)
        self.assertIn(shapes.device_tests.CUTS, refused)

    def test_case_cut_recorded_counts_as_the_case_it_replaced(self):
        self._register_long_case()
        parts = ("publication_ticks_1_to_10", "publication_ticks_11_to_20", "publication_ticks_21_to_30")
        self._long_cases(*parts, cut=self._cut(*parts))
        self.assertEqual(self._device_total(), 1)
        self.assertEqual(self.tighten(), [])
        self.commit()
        self.assertEqual(self.check(), [])
        self.assertEqual(self._device_total(), 1)

    def test_case_cut_unrecorded_counts_each_case_and_is_refused(self):
        self._register_long_case()
        parts = ("publication_ticks_1_to_10", "publication_ticks_11_to_20", "publication_ticks_21_to_30")
        self._long_cases(*parts)
        self.assertEqual(self._device_total(), 3)
        self.assertIn("device-tests: total 3 exceeds historical low 1", "\n".join(self.tighten()))

    def test_case_cut_beside_a_new_unrecorded_device_case_is_refused(self):
        self._register_long_case()
        parts = ("publication_ticks_1_to_15", "publication_ticks_16_to_30")
        self._long_cases(*parts, cut=self._cut(*parts), extra=[("new_publication", "device", "workspace")])
        self.assertIn("device-tests: total 2 exceeds historical low 1", "\n".join(self.tighten()))

    def test_case_cut_refuses_a_case_that_is_not_a_registered_device_case(self):
        self._register_long_case()
        parts = ("publication_ticks_1_to_15", "publication_ticks_16_to_30")
        self._long_cases(*parts, cut=self._cut(*parts, "publication_ticks_31_to_40"))
        self._refusal("publication_ticks_31_to_40 is not a registered device case of engine::it")
        # A CPU case is registered but is not a device case either.
        self._long_cases(*parts, cut=self._cut(*parts, "parse_layout"),
                         extra=[("parse_layout", "cpu", "workspace")])
        self._refusal("parse_layout is not a registered device case of engine::it")

    def test_case_cut_refuses_a_case_that_is_not_a_main_tier_long_test(self):
        self._register_long_case()
        parts = ("publication_ticks_1_to_15", "publication_ticks_16_to_30")
        self._long_cases(*parts, cut=self._cut(*parts, "publication_on_merge"),
                         extra=[("publication_on_merge", "device", "workspace")])
        self._refusal("publication_on_merge is not a long test of a main-tier binary")

    def test_case_cut_refuses_fewer_than_two_cases(self):
        self._register_long_case()
        self._long_cases("publication_ticks_1_to_30", cut=self._cut("publication_ticks_1_to_30"))
        self._refusal("lists fewer than two cases")

    def test_case_cut_refuses_a_cut_case_that_is_still_registered(self):
        self._register_long_case()
        parts = ("publication", "publication_ticks_16_to_30")
        self._long_cases(*parts, cut=self._cut(*parts))
        self._refusal("the cut case is still registered in engine::it")

    def test_case_cut_refuses_a_case_in_two_records(self):
        self._register_long_case()
        parts = ("publication_ticks_1_to_15", "publication_ticks_16_to_30", "replay_ticks_1_to_30")
        other = "engine::it\treplay\tGATE-TIME/WP50.1\t{}"
        self._long_cases(*parts, cut=self._cut(*parts[:2])
                         + [other.format(parts[2]), other.format(parts[1])])
        self._refusal("publication_ticks_16_to_30 is in another record too")

    def test_case_cut_refuses_an_item_missing_from_the_plans_or_without_an_ask(self):
        self._register_long_case()
        parts = ("publication_ticks_1_to_15", "publication_ticks_16_to_30")
        self._long_cases(*parts, cut=[f"engine::it\tpublication\tGATE-TIME/WP99.1\t{case}" for case in parts])
        self._refusal("item GATE-TIME/WP99.1 is in no done-when file under docs/plans")
        self._long_cases(*parts, cut=[f"engine::it\tpublication\tELSEWHERE/WP50.1\t{case}" for case in parts])
        self._refusal("item ELSEWHERE/WP50.1 is in no done-when file under docs/plans")
        self._long_cases(*parts, cut=self._cut(*parts),
                         item={"id": "WP50.1", "statement": "s", "check": "true"})
        self._refusal("item GATE-TIME/WP50.1 has no ask")


if __name__ == "__main__":
    unittest.main()
