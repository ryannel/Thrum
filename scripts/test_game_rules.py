#!/usr/bin/env python3
"""Exercise the portable rule-source check with games outside this checkout."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

import shape_rules


from sdk_release_name import sdk_package_name

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ('[package]\nname = "external-game"\nversion = "0.1.0"\nedition = "2024"\n'
            '[features]\nswitch = []\n')
THRUM = (f'thrum = {{ package = {json.dumps(sdk_package_name())}, '
         f'path = {json.dumps(str(ROOT / "crates/thrum"))}, default-features = false }}\n')
SCORE = "pub fn score() {}\n"
DECLARATION = ".add(thrum::rules_module!(crate::rules))"
BODY = """
use thrum::Rules;
pub fn game() -> thrum::Game {
    thrum::Game::new("Checked").scene(|scene: &mut thrum::Scene| scene.rules(rules::score))
}
#[test] fn starts() { assert!(game().test().and_then(|mut game| game.step()).is_ok()); }
""".replace('.scene(', DECLARATION + '.scene(')


class ExternalRules(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        scratch = tempfile.TemporaryDirectory(prefix="thrum-external-rules-")
        cls.addClassCleanup(scratch.cleanup)
        cls.scratch = Path(scratch.name)
        rustc = Path(subprocess.check_output(
            ["rustup", "which", "--toolchain", "stable", "rustc"], text=True).strip())
        # Keep Cargo's intermediate artifacts within this checkout. Final
        # binaries and rustdoc JSON belong to this run's scratch games.
        build = cls.scratch / "intermediates"
        if os.name == "posix":
            import fcntl

            build = ROOT / "target/game-rules-tests"
            build.mkdir(parents=True, exist_ok=True)
            lease = (build / "suite.lock").open("a")
            cls.addClassCleanup(lease.close)
            # Cargo's lock covers individual builds. Two suites reusing the
            # same package names must also take turns writing their fixtures.
            fcntl.flock(lease, fcntl.LOCK_EX)
        cls.environment = dict(os.environ,
                               PATH=os.pathsep.join([str(rustc.parent), os.environ["PATH"]]),
                               CARGO_TARGET_DIR=str(cls.scratch / "build"),
                               CARGO_BUILD_BUILD_DIR=str(build),
                               CARGO_INCREMENTAL="0")
        cls.environment.setdefault("RUSTC_WRAPPER", "")

    def setUp(self):
        self.game = self.scratch / self._testMethodName
        self.source = self.game / "src"
        self.source.mkdir(parents=True)
        self.root = self.source / "lib.rs"
        self.rules = self.source / "rules.rs"
        self.manifest = self.game / "Cargo.toml"
        shutil.copyfile(ROOT / "Cargo.lock", self.game / "Cargo.lock")
        self.manifest.write_text("[workspace]\n" + MANIFEST + "[dependencies]\n" + THRUM)
        self.root.write_text("mod rules;\n" + BODY)
        self.rules.write_text(SCORE)

    def check_source(self, *diagnostics):
        result = subprocess.run(
            self.source_check_command(),
            text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=self.environment,
        )
        if diagnostics:
            self.assertNotEqual(result.returncode, 0, result.stdout)
            for diagnostic in diagnostics:
                self.assertIn(diagnostic, result.stdout)
        else:
            self.assertEqual(result.returncode, 0, result.stdout)

    def source_check_command(self):
        return [sys.executable, str(ROOT / "scripts/game_rules.py"), str(self.game)]

    def test_a_slow_declaration_probe(self):
        # Overlap the real delay with the other cases. The check also emits
        # a checked-game-rules package, so keep both Cargo directories separate.
        build = Path(self.environment["CARGO_BUILD_BUILD_DIR"]) / "slow-probe"
        environment = dict(self.environment, CARGO_BUILD_BUILD_DIR=str(build),
                           CARGO_TARGET_DIR=str(self.scratch / "slow-build"))
        self.manifest.write_text(self.manifest.read_text().replace(
            'name = "external-game"', 'name = "slow-declaration-game"'))
        self.root.write_text(self.root.read_text().replace(
            'thrum::Game::new("Checked")',
            'std::thread::sleep(std::time::Duration::from_secs(11));\n'
            '    thrum::Game::new("Checked")'))
        with (self.game / "check.log").open("w") as output:
            process = subprocess.Popen(self.source_check_command(), env=environment,
                                       stdout=output, stderr=subprocess.STDOUT)
        self.addClassCleanup(self.finish_slow_declaration_probe, process)

    def finish_slow_declaration_probe(self, process):
        code = process.wait()
        self.assertEqual(code, 0, (self.game / "check.log").read_text())

    def step(self, *diagnostics):
        result = subprocess.run(
            ["rustup", "run", "stable", "cargo", "test", "--offline", "--quiet"],
            cwd=self.game, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=self.environment,
        )
        if diagnostics:
            self.assertNotEqual(result.returncode, 0, result.stdout)
            for diagnostic in diagnostics:
                self.assertIn(diagnostic, result.stdout)
        else:
            self.assertEqual(result.returncode, 0, result.stdout)
            self.assertIn("1 passed", result.stdout)

    def check_startup_routes(self, declaration, inside):
        routes = {
            "rule": ("scene.rules(outside);", "outside"),
            "control": ("scene.players().control(outside);", "outside"),
            "scene.players().spawn": ("scene.players().spawn(spawn);", "spawn"),
            "on_enter": ("scene.on_enter(outside);", "outside"),
            "condition": (f"scene.rules({inside}.when(condition));", "condition"),
            "lasts": ("scene.phases(Stage::Play); scene.phase(Stage::Play).lasts(length);", "length"),
            "pointer": (f"let functions: [fn(); 1] = [{inside}]; scene.rules(functions[0]);", "fn()"),
        }
        checks = []
        for route, (registration, name) in routes.items():
            code = "T0207" if route == "pointer" else "T0208"
            next_step = "Register the function by name" if route == "pointer" else "Define the function in"
            module = "crate::rules" if inside == "rules::score" else "combat"
            function = name if route == "pointer" else f"external_game::{name}"
            expected = [code, "rule" if route == "pointer" else route, function, next_step, module]
            checks.append("""
    {
        let error = match Game::new("Checked")DECLARATION.scene(|scene: &mut Scene| {
            REGISTRATION
        }).test() {
            Err(error) => error.to_string(),
            Ok(_) => panic!("checked startup should refuse ROUTE"),
        };
        for part in EXPECTED { assert!(error.contains(part), "ROUTE: {error}"); }
    }
""".replace("DECLARATION", declaration).replace("REGISTRATION", registration)
                .replace("ROUTE", route).replace("EXPECTED", json.dumps(expected)))
        header = ("mod rules;\n" if inside == "rules::score" else "") + """
use thrum::prelude::*;
#[derive(Phase)] enum Stage { Play }
fn outside() {}
fn spawn() -> impl Spawn { () }
fn condition() -> bool { true }
fn length() -> Seconds { seconds(1) }
#[test] fn starts() {
"""
        self.root.write_text(header + "".join(checks) + "}\n")
        self.step()

    def test_save_conversion_must_be_in_the_rules_module(self):
        conversion = 'impl From<Old> for New { fn from(old: Old) -> Self { Self(old.0) } }'
        portable = SCORE + '''
#[derive(thrum::Save)] pub struct Old(pub u32);
#[derive(thrum::Save)] #[save(version = 2, from = Old)] pub struct New(pub u32);
'''
        self.rules.write_text(portable + conversion)
        self.check_source()

        self.rules.write_text(portable)
        with self.root.open('a') as source:
            source.write('\nuse rules::{Old, New};\n' + conversion)
        self.check_source('error[E0277]', 'From<rules::Old>', 'from = Old')

    def test_external_rules_and_refusals(self):
        self.assertEqual(shape_rules.external_boundary(self.game, ROOT), [])
        self.check_source()
        self.step()
        self.check_startup_routes(DECLARATION, "rules::score")
        self.root.write_text("mod rules;\n" + BODY.replace("crate::rules", "crate::missing_rules"))
        result = subprocess.run(
            ["rustup", "run", "stable", "cargo", "check", "--offline", "--quiet"],
            cwd=self.game, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=self.environment,
        )
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertIn("missing_rules", result.stdout)
        self.root.write_text("mod rules;\n" + BODY)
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

    def test_declaration_belongs_to_the_returned_game(self):
        sketch = BODY.replace(DECLARATION, "").replace(
            "scene.rules(rules::score)", "scene.rules((rules::score, outside))")
        helper = (BODY.partition("#[test]")[0].replace("use thrum::Rules;", "")
                  .replace("pub fn game()", "fn test_game()"))
        fixture = "mod rules;\nfn outside() {}\n" + sketch
        self.root.write_text(fixture + "#[cfg(test)]\n" + helper)
        self.check_source("outside", ".add(rules_module!(crate::rules))")
        self.step()
        # Even a normally compiled Game with the declaration gives no credit
        # when game() discards it and returns a different Game.
        unused = sketch.replace("    thrum::Game::new", "    let _ = test_game();\n    thrum::Game::new")
        self.root.write_text("mod rules;\nfn outside() {}\n" + unused + helper)
        self.check_source("outside", ".add(rules_module!(crate::rules))")
        self.root.write_text("mod rules;\nfn outside() {}\n" + BODY)
        self.check_source()
        self.step()

    def test_compiler_finds_expanded_root_name(self):
        for listed in ("(rules::score, score)", "score"):
            with self.subTest(listed=listed):
                self.root.write_text(
                    "mod rules;\nfn rules() -> thrum::Game {\n"
                    "    fn score() {}\n"
                    f'    thrum::Game::new("Checked"){DECLARATION}.scene(|scene: &mut thrum::Scene| {{\n'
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
        self.source_free_inline(True)
        self.source_free_inline(False)
        self.root.write_text("mod rules { pub fn score() { let _ = 2.0_f32 * 1.5; } }\n" + BODY)
        self.check_source("src/lib.rs:1", "floating-point arithmetic")
        sketch = BODY.replace(DECLARATION, "")
        self.root.write_text(SCORE + sketch.replace("rules::score", "score"))
        self.check_source("score", "mod rules { .. }", ".add(rules_module!(crate::rules))")
        self.step()
        self.root.write_text("mod rules { " + SCORE + "}\n" + sketch)
        self.check_source("rules::score", ".add(rules_module!(crate::rules))")
        self.root.write_text("mod rules { " + SCORE + "}\nfn outside() {}\n"
                             + sketch.replace("rules::score", "(rules::score, outside)"))
        self.step()

    def test_inline_rules_in_a_binary_target(self):
        self.root.unlink()
        self.rules.unlink()
        self.manifest.write_text(self.manifest.read_text().replace(
            '[features]', 'description = "Round-based arena"\n[features]'))
        (self.game / "build.rs").write_text('''fn main() {
    println!("cargo::rustc-env=ARENA_TITLE=checked via Cargo");
    let output = std::env::var_os("OUT_DIR").unwrap();
    std::fs::write(std::path::PathBuf::from(output).join("arena.txt"), "arena").unwrap();
}
''')
        main = self.source / "main.rs"
        description = '''{
    assert_eq!(env!("CARGO_PKG_DESCRIPTION"), "Round-based arena");
    assert_eq!(include_str!(concat!(env!("OUT_DIR"), "/arena.txt")), "arena");
    env!("ARENA_TITLE")
}'''
        body = BODY.replace('use thrum::Rules;\n', '').replace('"Checked"', description)
        source = ('mod rules { ' + SCORE + '}\n' + body
                  + '\nfn main() { game().test().unwrap().step().unwrap(); }\n')
        main.write_text(source.replace(DECLARATION, ""))
        self.check_source("rules::score", ".add(rules_module!(crate::rules))")
        main.write_text(source)
        self.check_source()
        self.step()
        subprocess.run(["cargo", "run", "--locked", "--offline", "--quiet"],
                       cwd=self.game, env=self.environment, check=True)

    def source_free_inline(self, checked):
        declared = DECLARATION if checked else ""
        self.root.write_text(
            "mod rules { " + SCORE + "}\nfn outside() {}\n"
            'pub fn game() -> thrum::Game { thrum::Game::new("inline")'
            + declared + '.scene(|scene: &mut thrum::Scene| scene.rules(outside)) }\n'
        )
        (self.source / "main.rs").write_text(
            'fn main() { match external_game::game().test() {'
            ' Ok(mut game) => { game.step().unwrap(); println!("sketch stepped"); }'
            ' Err(error) => println!("{error}"), } }'
        )
        command = ["rustup", "run", "stable", "cargo", "build", "--offline", "--release", "--quiet"]
        result = subprocess.run(command, cwd=self.game, text=True, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, env=self.environment)
        self.assertEqual(result.returncode, 0, result.stdout)
        moved = self.source.with_name("detached-src")
        self.source.rename(moved)
        try:
            binary = Path(self.environment["CARGO_TARGET_DIR"]) / "release" / "external-game"
            output = subprocess.check_output([binary], cwd=self.game, text=True)
        finally:
            moved.rename(self.source)
            (self.source / "main.rs").unlink()
        if checked:
            for word in ("T0208", "outside", "crate::rules", "Define the function"):
                self.assertIn(word, output)
        else:
            self.assertEqual(output, "sketch stepped\n")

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

    def marked_package(self, game_manifest=MANIFEST):
        manifest = ('[workspace]\nmembers = ["arena-rules"]\n' + game_manifest
                    + '[dependencies]\ncombat = { package = "arena-rules", path = "arena-rules" }\n'
                    + THRUM)
        self.manifest.write_text(manifest)
        self.rules.unlink()
        package = self.game / "arena-rules"
        (package / "src").mkdir(parents=True)
        (package / "Cargo.toml").write_text(
            '[package]\nname = "arena-rules"\nversion = "0.1.0"\nedition = "2024"\n'
            '[package.metadata.thrum]\nrules = true\n[dependencies]\n' + THRUM
        )
        rules = package / "src/lib.rs"
        rules.write_text(SCORE)
        return manifest, rules

    def test_marked_package(self):
        _, rules = self.marked_package()
        separate = BODY.replace("crate::rules", "combat").replace("rules::score", "combat::score")
        self.root.write_text(separate.replace(".add(thrum::rules_module!(combat))", ""))
        self.check_source("combat::score", ".add(rules_module!(combat))")
        self.root.write_text(separate)
        self.assertEqual(shape_rules.external_boundary(self.game, ROOT), [])
        self.check_source()
        self.step()
        self.check_startup_routes(".add(thrum::rules_module!(combat))", "combat::score")
        self.root.write_text("mod rules { pub fn score() { let _ = 0.5_f32 * 0.5; } }\n" + BODY)
        self.check_source("crate::rules", "disagrees", "combat")
        self.root.write_text(separate + "pub fn helper() {}\n")
        cases = [
            ("pub fn score() { let _ = 0.5_f32 * 0.5; }\n", "floating-point arithmetic"),
            ('pub fn score() { let _ = std::fs::read("data"); }\n', "file access is outside the tick"),
            ("pub fn score() { crate::helper(); }\n", "cannot find function `helper`"),
            ('#[cfg(feature = "switch")] const N: u16 = 0;\n' + SCORE, "conditional compilation"),
            ('pub fn score() { let _ = cfg!(feature = "switch"); }\n', "conditional compilation"),
        ]
        for code, diagnostic in cases:
            with self.subTest(diagnostic=diagnostic):
                rules.write_text(code)
                self.check_source("arena-rules/src/lib.rs:1", diagnostic)

    def test_marked_package_refuses_colliding_game_library(self):
        manifest, _ = self.marked_package(MANIFEST.replace('"external-game"', '"arena_rules"'))
        separate = BODY.replace("crate::rules", "combat").replace("rules::score", "score")
        self.root.write_text(SCORE + separate)
        collision = ("rules library target `arena_rules` in package `arena-rules`",
                     "target `arena_rules` in package `arena_rules`", "distinct `[lib] name`")
        self.check_source(*collision)
        self.step(*collision)

        self.manifest.write_text(manifest + '\n[lib]\nname = "arena_game"\n')
        self.root.write_text(separate.replace("scene.rules(score)", "scene.rules(combat::score)"))
        self.check_source()
        self.step()


if __name__ == "__main__":
    unittest.main()
