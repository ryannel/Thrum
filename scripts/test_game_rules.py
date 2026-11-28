#!/usr/bin/env python3
"""Exercise the portable rule-source check with games outside this checkout."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import shape_rules


ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ('[package]\nname = "external-game"\nversion = "0.1.0"\nedition = "2024"\n'
            '[features]\nswitch = []\n')
THRUM = ("thrum = { path = " + json.dumps(str(ROOT / "crates/thrum")) + ", default-features = false }\n")
SCORE = "pub fn score() {}\n"
BODY = """
pub fn game() -> thrum::Game {
    thrum::Game::new("Checked").scene(|scene: &mut thrum::Scene| scene.rules(rules::score))
}
#[test] fn starts() { assert!(game().test().and_then(|mut game| game.step()).is_ok()); }
"""


class ExternalRules(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        scratch = tempfile.TemporaryDirectory(prefix="thrum-external-rules-")
        cls.addClassCleanup(scratch.cleanup)
        cls.scratch = Path(scratch.name)
        cls.environment = dict(os.environ, CARGO_TARGET_DIR=str(cls.scratch / "build"))

    def setUp(self):
        self.game = self.scratch / self._testMethodName
        self.source = self.game / "src"
        self.source.mkdir(parents=True)
        self.root = self.source / "lib.rs"
        self.rules = self.source / "rules.rs"
        self.manifest = self.game / "Cargo.toml"
        self.manifest.write_text("[workspace]\n" + MANIFEST + "[dependencies]\n" + THRUM)
        self.root.write_text("mod rules;\n" + BODY)
        self.rules.write_text(SCORE)

    def check_source(self, *diagnostics):
        result = subprocess.run(
            [sys.executable, str(ROOT / "scripts/game_rules.py"), str(self.game)],
            text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=self.environment,
        )
        if diagnostics:
            self.assertNotEqual(result.returncode, 0, result.stdout)
            for diagnostic in diagnostics:
                self.assertIn(diagnostic, result.stdout)
        else:
            self.assertEqual(result.returncode, 0, result.stdout)

    def step(self):
        result = subprocess.run(
            ["rustup", "run", "stable", "cargo", "test", "--offline", "--quiet"],
            cwd=self.game, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=self.environment,
        )
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn("1 passed", result.stdout)

    def test_external_rules_and_refusals(self):
        self.check_source()
        self.step()
        self.root.write_text(self.root.read_text() + "fn outside() {}\n")
        cases = [
            ("pub fn score() { let _ = 0.5_f32 * 0.5; }\n", "floating-point arithmetic"),
            ('pub fn score() { let _ = std::fs::read("data"); }\n', "file access is outside the tick"),
            ("pub fn score() { crate::outside(); }\n", "cannot find function `outside`"),
            ('#[cfg(feature = "switch")] const N: u16 = 0;\n' + SCORE, "conditional compilation"),
            ('pub fn score() { let _ = cfg!(feature = "switch"); }\n', "conditional compilation"),
        ]
        for code, diagnostic in cases:
            with self.subTest(diagnostic=diagnostic):
                self.rules.write_text(code)
                self.check_source("rules.rs:1", diagnostic)

    def test_compiler_finds_expanded_root_name(self):
        for listed in ("(rules::score, score)", "score"):
            with self.subTest(listed=listed):
                self.root.write_text(
                    "mod rules;\nfn rules() -> thrum::Game {\n"
                    "    fn score() {}\n"
                    '    thrum::Game::new("Checked").scene(|scene: &mut thrum::Scene| {\n'
                    f"        scene.rules({listed});\n"
                    "    })\n}\npub fn game() -> thrum::Game { rules() }\n"
                )
                self.check_source("src/lib.rs:2", "root item rules", "Give it another name.")
        self.root.write_text(
            "mod rules;\nmacro_rules! conflicting { () => { fn rules() { fn score() {} } }; }\n"
            "conflicting!();\n" + BODY.replace("scene.rules(rules::score)", "{}")
        )
        self.check_source("src/lib.rs:3", "root item rules", "Give it another name.")

    def test_inline_rules_and_sketch(self):
        self.root.write_text("mod rules { " + SCORE + "}\n" + BODY)
        self.check_source()
        self.step()
        self.root.write_text("mod rules { pub fn score() { let _ = 2.0_f32 * 1.5; } }\n" + BODY)
        self.check_source("src/lib.rs:1", "floating-point arithmetic")
        self.root.write_text(SCORE + BODY.replace("rules::score", "score"))
        self.check_source("score", "mod rules { .. }")
        self.step()

    def test_external_boundary_refuses_examples_and_paths_outside_game(self):
        baseline = self.manifest.read_text()
        self.assertEqual(shape_rules.external_boundary(self.game, ROOT), [])
        for name, target in (
            ("crowd-2d", ROOT / "examples/crowd-2d"),
            ("outside", self.game.parent / "outside-package"),
        ):
            with self.subTest(name=name):
                self.manifest.write_text(baseline + f'{name} = {{ path = {json.dumps(str(target))} }}\n')
                errors = shape_rules.external_boundary(self.game, ROOT)
                self.assertEqual(len(errors), 1)
                self.assertIn("package-reach", errors[0])
                self.assertIn(name, errors[0])

    def test_marked_package(self):
        self.manifest.write_text(
            '[workspace]\nmembers = ["arena-rules"]\n' + MANIFEST
            + '[dependencies]\narena-rules = { path = "arena-rules" }\n' + THRUM
        )
        package = self.game / "arena-rules"
        (package / "src").mkdir(parents=True)
        (package / "Cargo.toml").write_text(
            '[package]\nname = "arena-rules"\nversion = "0.1.0"\nedition = "2024"\n'
            '[package.metadata.thrum]\nrules = true\n[dependencies]\n' + THRUM
        )
        rules = package / "src/lib.rs"
        rules.write_text(SCORE)
        self.root.write_text(BODY.replace("rules::score", "arena_rules::score"))
        self.assertEqual(shape_rules.external_boundary(self.game, ROOT), [])
        self.check_source()
        self.step()
        rules.write_text('pub fn score() { let _ = std::fs::read("data"); }\n')
        self.check_source("arena-rules/src/lib.rs:1", "file access is outside the tick")


if __name__ == "__main__":
    unittest.main()
