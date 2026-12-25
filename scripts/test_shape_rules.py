"""Violating and corrected fixtures for every shape rule."""
import contextlib
import io
import json
from pathlib import Path
import tempfile
import subprocess
import unittest

import shape_matchers
import shape_rules as shapes


class Fixture(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name).resolve()
        self.write("crates/engine/Cargo.toml", '[package]\nname = "engine"\nversion = "0.1.0"\n[lib]\ntest = false\ndoctest = false\n')
        self.write("crates/engine/src/lib.rs", "")

    def write(self, path, text):
        destination = self.root / path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(text)

    def sites(self, rule):
        return shapes.inventory(self.root)[1][rule]

    def pair(self, rule, bad, good, path="crates/engine/src/lib.rs"):
        self.write(path, bad)
        errors = self.found(rule, path)
        self.assertTrue(errors, (rule, bad))
        self.assertIn(f"{path}:1: {rule}:", "\n".join(errors))
        self.assertIn("patterns.md#", "\n".join(errors))
        self.write(path, good)
        self.assertEqual(self.found(rule, path), [])

    def found(self, rule, path):
        """What `./dev quick` says of one rule in one file whose baseline allows no site."""
        self.write(shapes.BASELINE, '{"rules": {}}')
        return [error for error in shapes.check_files(self.root, [path]) if f": {rule}: " in error]

    def test_device_rows_name_tests_that_exist_in_builds_that_exist(self):
        self.write("crates/engine/tests/it.rs", """#[test]
fn publication() { open_device(); }
#[cfg_attr(feature = "trace", test)]
fn measure() { open_device(); }
#[test]
#[ignore = "long: drift"]
fn soak() { open_device(); }
pub fn open_device() {}
""")
        self.write(".config/long-tests.txt", "engine features=trace it\nengine it release\n")
        good = "engine::it\tpublication\tworkspace, feature:engine:trace\nengine::it\tmeasure\tfeature:engine:trace\n"
        good += "engine::it\tsoak\tignored:workspace, long:engine:it:release\n"
        self.write(shapes.device_tests.INVENTORY, good)
        self.assertEqual(self.sites("refused"), [])
        for row, why in (("engine::it\topen_device\tworkspace", "is no longer a test: run"),
                         ("engine::pool_gpu\tpublication\tworkspace", "engine::pool_gpu is no longer a test target: run"),
                         ("engine::it\tpublication\tworkspace", "is listed twice"),
                         ("engine\tpublication\tignored:workspace", "disagrees with the test, which is not ignored"),
                         ("engine\tsoak\tworkspace", "disagrees with the test, which is ignored"),
                         ("engine\tmeasure\tfeature:engine:gone", "no build is named feature:engine:gone"),
                         ("engine::it\tparse\tcpu\tworkspace\ttests/it.rs", "a CPU test needs no row")):
            with self.subTest(row=row):
                self.write(shapes.device_tests.INVENTORY, good + row + "\n")
                refused = self.sites("refused")
                self.assertEqual([(path, line) for path, line, *_ in refused], [(shapes.device_tests.INVENTORY, 4)])
                self.assertIn(why, refused[0][3])

    def test_a_script_neither_wakes_the_display_nor_holds_it_awake(self):
        self.pair("display-wake", 'run(["/usr/bin/caffeinate", "-u", "-t", "3"])\n', 'run(["node", "page.mjs"])\n',
                  "scripts/drive.py")
        self.pair("display-wake", '/usr/bin/caffeinate -d sh page.sh\n', '# No caffeinate -d here.\nsh page.sh\n',
                  "scripts/drive.sh")
        self.write(shapes.LEASES, 'run(["/usr/bin/caffeinate", "-d"])\n')
        self.assertEqual(self.found("display-wake", shapes.LEASES), [])

    def test_a_shader_brackets_a_shift_beside_another_operator(self):
        path = "crates/engine/src/probe.wgsl"
        self.pair("shader-brackets", "let a = kind | steps.x << 2u;\n", "let a = kind | (steps.x << 2u); // b | c << 2u\n", path)
        self.pair("shader-brackets", "let a = f(b + c << 2u);\n", "let a = f((b + c) << 2u, d[(e >> 1u) & 1u] | g);\n", path)
        self.pair("shader-brackets", "let a = b & c | d;\n", "let a = b < 1u && (c & 1u) == 0u && d * e + f > 2u;\n", path)
        self.pair("shader-brackets", "let a = b<<c + d;\n", "let a = -b<<2u == c>>d;\n", path)
        self.pair("shader-brackets", "if b & c == 0u { return; }\n", "a |= b + c; a <<= 1e-3 * f(&b, -c);\n", path)
        self.pair("shader-brackets", "if a || b > 0.0 && c {\n", "if a || (b > 0.0 && c) || d { x = e && f; }\n", path)
        self.pair("shader-brackets", "let a = b < c | d;\n", "fn f(a: ptr<function, vec3<u32>>) -> u32 { return (*a).x & 1u; }\n", path)

    def test_a_deleted_test_file_names_its_rows_in_a_quick_run(self):
        self.write("crates/engine/tests/pool_gpu.rs", "#[test]\nfn draws() {}\n")
        self.write("crates/engine/tests/it.rs", "#[test]\nfn draws() {}\n")
        self.write(shapes.device_tests.INVENTORY, "engine::pool_gpu\tdraws\tworkspace\n")
        moved = "crates/engine/tests/pool_gpu.rs"
        self.assertEqual(self.found("device-tests", moved), [])
        (self.root / moved).unlink()
        self.assertIn(f"{shapes.device_tests.INVENTORY}:1: device-tests: engine::pool_gpu draws: engine::pool_gpu is no longer",
                      "\n".join(self.found("device-tests", moved)))
        self.assertEqual(self.found("device-tests", "docs/words.md"), [])

    def test_the_command_a_failing_test_prints_adds_its_row(self):
        before = "engine::it\tparse\tworkspace\n"
        row = ["engine::it", "gpu::draws", "feature:engine:trace,other/trace"]
        after = shapes.device_tests.added(before, row)
        self.assertEqual([line for line in after.splitlines() if not line.startswith("#")],
                         ["\t".join(row), "engine::it\tparse\tworkspace"])
        self.assertEqual(shapes.device_tests.added(after, row), after)
        for wrong in (row[:2], [*row[:2], ""], ["engine::it", "gpu draws", "workspace"]):
            with self.assertRaises(ValueError):
                shapes.device_tests.added(before, wrong)

    def test_tidy_drops_the_rows_of_cpu_tests(self):
        older = ("engine::it\tparse\tcpu\tworkspace\tcrates/engine/tests/it.rs\n"
                 "engine::it\tpublication\tdevice\tworkspace\tcrates/engine/tests/it.rs\n"
                 "engine::it\tcapture\tdevice\ttarget:script/cost.py\tcrates/engine/tests/it.rs\n"
                 "engine\topen\tworkspace\n"
                 "engine::it\tpublication\tfeature:engine:trace\n")
        rows = [line for line in shapes.device_tests.tidied(older).splitlines() if not line.startswith("#")]
        self.assertEqual(rows, ["engine\topen\tworkspace", "engine::it\tpublication\tworkspace, feature:engine:trace"])

    def test_a_device_row_follows_its_tests_mark(self):
        builds = {"workspace", "feature:engine:trace", "long:engine:it:release"}
        both = ["workspace", "ignored:workspace", "ignored:feature:engine:trace", "long:engine:it:release", "gone"]
        now = lambda marks: shapes.device_tests.agreeing(both, marks, builds)
        self.assertEqual(now({False}), ["workspace", "feature:engine:trace"])
        self.assertEqual(now({True}), ["ignored:workspace", "ignored:feature:engine:trace", "long:engine:it:release"])

    def test_string_errors(self):
        self.pair("string-errors", "pub async fn load() -> Result<\n Vec<(u8, u8)>, String\n> { todo!() }",
                  "pub async fn load() -> Result<Vec<(u8, u8)>, LoadError> { todo!() }")
        self.pair("string-errors", "pub fn load() -> Result<(u8, fn() -> u8), String,> { todo!() }",
                  "pub fn load() -> Result<(u8, fn() -> u8), LoadError,> { todo!() }")
        self.pair("string-errors", "pub fn load(x: [u8; 4]) -> Result<[u8; 4], String> { todo!() }",
                  "pub fn load(x: [u8; 4]) -> Result<[u8; 4], LoadError> { todo!() }")
        self.pair("string-errors", "pub fn load() -> Result<Array<{1 > 0}>, String> { todo!() }",
                  "pub fn load() -> Result<Array<{1 > 0}>, LoadError> { todo!() }")
        self.pair("string-errors", "pub fn load() -> ::std::result::Result<(), ::std::string::String> { todo!() }",
                  "pub fn load() -> ::std::result::Result<(), LoadError> { todo!() }")
        self.pair("string-errors", "extern crate alloc; pub fn load() -> ::core::result::Result<(), alloc::string::String> { todo!() }",
                  "extern crate alloc; pub fn load() -> ::core::result::Result<(), LoadError> { todo!() }")
        self.write("crates/engine/src/lib.rs", 'pub(crate) fn local() -> Result<(), String> { todo!() }\n// pub fn fake() -> Result<(), String> {}\nconst DOC: &str = r#"pub fn fake() -> Result<(), String> {}"#;')
        self.assertEqual(self.sites("string-errors"), [])
        self.write("crates/engine/src/lib.rs", 'pub fn local<F>(f: F) where F: Fn() -> Result<(), String> { f(); }')
        self.assertEqual(self.sites("string-errors"), [])
        self.write("crates/engine/src/lib.rs", 'pub fn run(game: impl FnOnce() -> Result<(), String>) { game(); }')
        self.assertEqual(self.sites("string-errors"), [])

    def test_string_errors_on_public_traits(self):
        self.pair("string-errors", "pub trait Scene { fn frame(&self) -> Result<(), String>; }",
                  "pub trait Scene { fn frame(&self) -> Result<(), FrameError>; }")
        self.pair("string-errors",
                  "pub trait Scene<P> { fn frame(&self, page: P) -> Result<(), String> { todo!() } }",
                  "pub trait Scene<P> { fn frame(&self, page: P) -> Result<(), FrameError> { todo!() } }")
        self.write("crates/engine/src/lib.rs", """
            pub(crate) trait Private { fn frame() -> Result<(), String>; }
            pub trait Scene { fn frame() { fn helper() -> Result<(), String> { todo!() } } }
        """)
        self.assertEqual(self.sites("string-errors"), [])

    def test_include_reach_and_path_attribute(self):
        for macro in ("include", "include_str", "include_bytes"):
            with self.subTest(macro=macro):
                self.pair("package-reach", f'const X: &str = {macro}!("../../other/private.rs");',
                          f'const X: &str = {macro}!("local.rs");')
        self.pair("package-reach", '#[path = "../../other/private.rs"] mod other;', 'mod other;')
        self.pair("path-attribute", '#[path = "local.rs"] mod local;', 'mod local;')
        self.pair("path-attribute", '#[path = r#"local.rs"#] mod local;', 'mod local;')
        self.pair("package-reach", '#[path = r#"../../other/private.rs"#] mod other;', 'mod other;')
        self.pair("path-attribute", 'mod support { include!("local.rs"); }', 'mod support;',
                  "crates/engine/tests/render.rs")

    def test_a_game_outside_reaches_the_engine_and_nothing_else_of_this_checkout(self):
        engine = Path(__file__).resolve().parents[1]
        manifest = f'[package]\nname = "arena"\nversion = "0.1.0"\n[dependencies]\nthrum = {{ path = "{engine}/crates/thrum" }}\n'
        self.write("arena/Cargo.toml", manifest)
        game = self.root / "arena"
        self.assertEqual(shapes.external_boundary(game, engine), [])
        for name, folder in (("crowd-2d", engine / "examples/crowd-2d"), ("outside", self.root / "outside")):
            self.write("arena/Cargo.toml", f'{manifest}{name} = {{ path = "{folder}" }}\n')
            error, = shapes.external_boundary(game, engine)
            self.assertIn("package-reach", error)
            self.assertIn(name, error)

    def test_game_names(self):
        self.write('.config/architecture.toml', '''
[boundaries]
game_manifest = "examples/example-game/Cargo.toml"
''')
        self.write('examples/example-game/Cargo.toml', '''
[package]
name = "example-game"
[lib]
name = "game_api"
''')
        self.write('examples/example-game/src/controls.rs', '''
model.slider("garden.water", "Water", 0.0..=1.0);
model.text("garden.label", "Label", "");
// model.toggle("garden.unused", "Unused", false);
''')
        for name in ("example-game", "game_api", '"garden.water"', "`garden.label`"):
            with self.subTest(name=name):
                self.pair("game-names", f'// {name}\n',
                          '// other_game_api, "garden.water_level", "garden.unused"\ngarden.water = 1.0;\n')

    def test_manifest_reach_all_kinds(self):
        for table in ("dependencies", "dev-dependencies", "build-dependencies", 'target.\'cfg(unix)\'.dev-dependencies'):
            self.write("crates/engine/Cargo.toml", '[package]\nname="engine"\n[' + table + ']\nrenamed = { package="game", path="../../examples/game" }\n')
            self.assertTrue(self.sites("package-reach"), table)
            self.write("crates/engine/Cargo.toml", '[package]\nname="engine"\n[' + table + ']\nrenamed = { package="fixture", path="../fixture" }\n')
            self.assertEqual(self.sites("package-reach"), [])
        self.write("Cargo.toml", '[workspace.dependencies]\ngame={path="examples/game"}\n')
        self.write("crates/engine/Cargo.toml", '[package]\nname="engine"\n[dev-dependencies]\ngame.workspace=true\n')
        self.assertTrue(self.sites("package-reach"))

    def test_library_env(self):
        for call in ("var", "var_os", "vars"):
            argument = '"SETTING"' if call != "vars" else ''
            self.pair("library-env", f'fn settings() {{ std :: env :: {call}({argument}); }}',
                      'fn settings(value: Settings) {}')
        bad = 'fn settings() { std::env::var("SETTING"); }'
        self.pair("library-env", 'fn settings() { std::env::var::<&str>("SETTING"); }',
                  'fn settings(value: Settings) {}')
        for role, exempt in (("support", True), ("fixtures", False), ("other", False)):
            self.write(".config/architecture.toml", f'[packages.engine]\nmanifest="crates/engine/Cargo.toml"\ntest_role="{role}"\n')
            self.write("crates/engine/src/lib.rs", bad)
            self.assertEqual(not self.sites("library-env"), exempt)
        self.write("crates/engine/src/lib.rs", '#[cfg(test)] mod tests { fn config() { std::env::var("TEST"); } }')
        self.assertEqual(self.sites("library-env"), [])
        self.write("crates/engine/src/bin/cli.rs", bad)
        self.assertEqual(self.sites("library-env"), [])
        self.write("crates/engine/tests/config.rs", bad)
        self.assertEqual(self.sites("library-env"), [])
        self.write("crates/engine/build.rs", bad)
        self.assertEqual(self.sites("library-env"), [])

    def test_test_crate_edges(self):
        self.write(".config/architecture.toml", '''
[boundaries]
proving_ground="ground"
[packages.support]
manifest="crates/support/Cargo.toml"
test_role="support"
[packages.fixtures]
manifest="crates/fixtures/Cargo.toml"
test_role="fixtures"
''')
        for consumer in ("engine", "ground", "game"):
            for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
                for name in ("support", "fixtures"):
                    for inherited in (False, True):
                        for target in (False, True):
                            with self.subTest(consumer=consumer, kind=kind, name=name, inherited=inherited, target=target):
                                self.write("Cargo.toml", f'[workspace.dependencies]\nrenamed={{package="{name}",path="crates/{name}"}}\n')
                                table = f"target.'cfg(unix)'.{kind}" if target else kind
                                dep = '{workspace=true}' if inherited else f'{{package="{name}",path="../{name}"}}'
                                self.write("crates/engine/Cargo.toml", f'[package]\nname="{consumer}"\n[{table}]\nrenamed={dep}\n')
                                allowed = kind == "dev-dependencies" or (name == "fixtures" and kind == "dependencies" and consumer == "ground")
                                self.assertEqual(bool(self.sites("test-crate-edges")), not allowed)

    def test_device_request(self):
        for call in ("request_adapter", "request_device"):
            self.pair("device-request", f'fn device() {{ instance . {call}(&options); }}',
                      'fn device() { recipe::request(profile); }')
            self.pair("device-request", f'fn device() {{ wgpu::Instance::{call}(&instance, &options); }}',
                      'fn device() { recipe::request(profile); }')
        self.write("crates/thrum-render/src/capabilities/recipe.rs", 'fn device() { instance.request_device(&options); }')
        self.assertEqual(self.sites("device-request"), [])

    def test_whole_file_gate(self):
        self.pair("whole-file-gpu-gate", '#![cfg(target_os = "macos")]\n#[test] fn cpu() {}',
                  '#[cfg(target_os = "macos")]\n#[test] fn gpu() {}\n#[test] fn cpu() {}',
                  "crates/engine/tests/render.rs")
        self.pair("whole-file-gpu-gate", '#[cfg(all(test, target_os = "macos"))]\npub(super) mod tests;',
                  '#[cfg(test)]\npub(super) mod tests;')
        self.pair("whole-file-gpu-gate", '#[cfg(windows)]\n#[cfg(test)]\nmod tests;',
                  '#[cfg(test)]\nmod tests;')
        self.write("crates/engine/tests/render/metal.rs", '#[test] fn gpu() {}')
        self.pair("whole-file-gpu-gate", '#[cfg(target_os = "macos")]\nmod metal;',
                  'mod metal;', "crates/engine/tests/render.rs")
        self.pair("whole-file-gpu-gate", '#[cfg(target_os = "macos")] mod metal { #[test] fn gpu() {} }',
                  '#[cfg(target_os = "macos")] mod helpers { fn prepare() {} }\n#[test] fn gpu() {}',
                  "crates/engine/tests/render.rs")

    def test_os_condition_on_a_product_module_with_tests(self):
        # The condition sits on a product module whose declared subtree holds a CPU test.
        self.write("crates/engine/src/watch.rs", "#[cfg(test)]\nmod tests;")
        self.write("crates/engine/src/watch/tests.rs", "#[test] fn cpu() {}")
        self.pair("whole-file-gpu-gate", '#[cfg(target_os = "macos")]\nmod watch;',
                  '#[cfg(any(test, target_os = "macos"))]\nmod watch;')
        self.pair("whole-file-gpu-gate", '#[cfg(any(target_os = "macos", all(test, unix)))]\nmod watch;',
                  '#[cfg(any(target_os = "macos", all(test, not(target_arch = "wasm32"))))]\nmod watch;')
        self.write("crates/engine/src/shell.rs", "mod inner;")
        self.write("crates/engine/src/shell/inner.rs", "#[tokio::test] async fn cpu() {}")
        self.pair("whole-file-gpu-gate", '#[cfg(target_vendor = "apple")]\npub mod shell;',
                  '// platform-only tests: they drive the AppKit shell\n#[cfg(target_vendor = "apple")]\npub mod shell;')
        self.write("crates/engine/src/lib.rs", '//platform-only tests:\n#[cfg(windows)]\nmod shell;')
        self.assertTrue(self.sites("whole-file-gpu-gate"))
        self.pair("whole-file-gpu-gate", '#![cfg(unix)]\n#[cfg(test)]\nmod tests;', "#[cfg(test)]\nmod tests;",
                  "crates/engine/src/watch.rs")
        # A helper module is not its parent's neighbour of the same name.
        self.write("crates/engine/src/lib.rs", "mod solids;\n#[cfg(test)]\nmod draw_tests;")
        self.write("crates/engine/src/solids.rs", "#[test] fn cpu() {}")
        self.write("crates/engine/src/draw_tests.rs", '#[cfg(target_os = "macos")]\nmod solids;')
        self.write("crates/engine/src/draw_tests/solids.rs", "pub fn check() {}")
        self.assertEqual(self.sites("whole-file-gpu-gate"), [])
        # A Cargo target that only shares a directory is not part of the module.
        self.write("crates/engine/tests/support.rs", "pub fn device() {}")
        self.write("crates/engine/tests/support/field_gpu.rs", "#[test] fn gpu() {}")
        self.write("crates/engine/src/lib.rs", "")
        self.write("crates/engine/tests/clouds.rs", '#[cfg(target_os = "macos")]\npub mod support;')
        self.assertEqual(self.sites("whole-file-gpu-gate"), [])

    def test_history_names_all_surfaces(self):
        self.write("crates/engine/tests/g2s_runtime.rs", "")
        self.assertIn(("crates/engine/tests/g2s_runtime.rs", 1), self.sites("history-names"))
        (self.root / "crates/engine/tests/g2s_runtime.rs").unlink()
        self.pair("history-names", 'fn config() { std::env::var("THRUM_G' + '5_CAPTURE_DIR"); }',
                  'fn config() { std::env::var("THRUM_CAPTURE_DIR"); }')
        for field in ('[[bench]]\nname="g3c_culling"', '[package]\ndescription="A G5 viewer"'):
            self.write("crates/engine/Cargo.toml", '[package]\nname="engine"\n' + field if field.startswith("[[") else field + '\nname="engine"\n')
            self.assertTrue(self.sites("history-names"))
        for bad in ("[package]\nname='engine'\ndescription='A G5 viewer'\n",
                    '[package]\nname="engine"\ndescription="""\nA G5 viewer\n"""\n',
                    "[package]\nname='engine'\n[[test]]\nname='g2_state'\n"):
            self.write("crates/engine/Cargo.toml", bad)
            self.assertTrue(self.sites("history-names"))
        self.write("crates/engine/Cargo.toml", '[package]\nname="engine"\ndescription="An asset viewer"\n[[bench]]\nname="culling"\n')
        self.write("crates/engine/src/lib.rs", 'fn rgba8(vec3: u8) {}')
        self.write("crates/engine/tests/rgba8_vec3.rs", "")
        self.assertEqual(self.sites("history-names"), [])

    def test_a_stale_allowance_and_a_nested_archive(self):
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(shapes.check(self.root, tighten=True), [])
        baseline = json.loads((self.root / shapes.BASELINE).read_text())
        baseline["rules"]["string-errors"]["files"]["crates/engine/src/lib.rs"] = 1
        shapes.save_baseline(self.root / shapes.BASELINE, baseline)
        self.assertTrue(shapes.check(self.root))
        # An archive nested inside a checkout has no history of its own. Git's
        # parent discovery must not inventory the outer checkout or ratchet it.
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        self.write("archive/crates/engine/Cargo.toml", '[package]\nname="engine"\n[lib]\ntest=false\ndoctest=false\n')
        self.write("archive/crates/engine/src/lib.rs", 'pub fn fail() -> Result<(), String> { todo!() }')
        archive = self.root / "archive"
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            self.assertEqual(shapes.check(archive, tighten=True), [])
        self.assertIn("no Git history; tree counts only", output.getvalue())
        self.assertEqual(shapes.inventory(archive)[0]["rules"]["string-errors"]["files"],
                         {"crates/engine/src/lib.rs": 1})

    def counted(self, rule):
        return sorted({path for path, _ in self.sites(rule)})

    def test_script_caller_refuses_a_script_nothing_names(self):
        self.write("scripts/orphan_tool.py", "print('orphan')\n")
        self.assertEqual(self.sites("script-caller"), [("scripts/orphan_tool.py", 1)])
        # Each caller the design names keeps it out of the count.
        callers = {
            "dev": "python3 scripts/orphan_tool.py\n",
            "tools/xtask/src/main.rs": 'python(&["scripts/orphan_tool.py"])?;',
            ".github/workflows/ci.yml": "run: python3 scripts/orphan_tool.py\n",
            "crates/engine/tests/route.rs": 'const TOOL: &str = "../../scripts/orphan_tool.py";',
            "ORCHESTRATE.md": "- **Main-branch check tool:** `python3 scripts/orphan_tool.py`; every 1h\n",
            "docs/TOOLS.md": "Run `python3 scripts/orphan_tool.py` to rebuild the table.\n",
        }
        for caller, text in callers.items():
            with self.subTest(caller=caller):
                self.write(caller, text)
                self.assertEqual(self.counted("script-caller"), [])
                (self.root / caller).unlink()
        # A design's prose is not a caller.
        self.write("docs/plans/OTHER/DESIGN.md", "Ran `python3 scripts/orphan_tool.py`.\n")
        self.assertEqual(self.counted("script-caller"), ["scripts/orphan_tool.py"])

    def test_script_caller_follows_scripts_and_suites(self):
        self.write("dev", "python3 scripts/kept_entry.py\n")
        self.write("scripts/kept_entry.py", "import kept_helper\nfrom kept_pkg.inner import thing\n")
        self.write("scripts/kept_helper.py", "subprocess.run(['node', 'scripts/kept_page.mjs'])\n")
        self.write("scripts/kept_page.mjs", "")
        self.write("scripts/kept_pkg/inner.py", "")
        self.write("scripts/test_kept_entry.py", "import kept_entry\n")
        # A suite counts with its script; one named for no script is not counted.
        self.write("scripts/stray_tool.py", "import stray_helper\n")
        self.write("scripts/stray_helper.py", "")
        self.write("scripts/test_stray_tool.py", "import stray_tool\n")
        self.write("scripts/test_shared_fixtures.py", "")
        self.assertEqual(self.counted("script-caller"),
                         ["scripts/stray_helper.py", "scripts/stray_tool.py", "scripts/test_stray_tool.py"])
        # ./dev check runs every suite directly under scripts/, so a suite named for no script
        # keeps what it imports; one in a subfolder does not.
        self.write("scripts/suite_helper.py", "")
        self.write("scripts/test_suite_only.py", "import suite_helper\n")
        self.write("scripts/nested/nested_helper.py", "")
        self.write("scripts/nested/test_nested_only.py", "import nested_helper\n")
        self.assertEqual(self.counted("script-caller"),
                         ["scripts/nested/nested_helper.py", "scripts/stray_helper.py",
                          "scripts/stray_tool.py", "scripts/test_stray_tool.py"])
        for path in ("scripts/suite_helper.py", "scripts/test_suite_only.py",
                     "scripts/nested/nested_helper.py", "scripts/nested/test_nested_only.py"):
            (self.root / path).unlink()
        # Removing the last caller orphans the chain behind it.
        self.write("dev", "")
        self.assertEqual(len(self.counted("script-caller")), 8)

    def bench_manifest(self):
        self.write("crates/engine/Cargo.toml", '[package]\nname="engine"\n[[bench]]\nname="frame"\nharness=false\n'
                   '[[bench]]\nname="valley_culling"\nharness=false\n')

    def test_bench_runner(self):
        self.bench_manifest()
        self.assertEqual(self.sites("bench-runner"),
                         [("crates/engine/Cargo.toml", 4), ("crates/engine/Cargo.toml", 7)])
        # A plain word counts as a name only beside the word bench; a compound name anywhere.
        self.write("scripts/frame_report.py", "frame = 1\nprint('valley_culling done')\n")
        self.assertEqual(self.sites("bench-runner"), [("crates/engine/Cargo.toml", 4)])
        self.write("scripts/frame_report.py", "run(['cargo', 'bench',\n     '--bench', 'frame'])\n")
        self.assertEqual(self.sites("bench-runner"), [("crates/engine/Cargo.toml", 7)])
        for runner in ("dev", "tools/xtask/src/main.rs", ".github/workflows/ci.yml", "docs/TIMING.md"):
            with self.subTest(runner=runner):
                self.write(runner, "cargo bench -p engine --bench valley_culling\n")
                self.assertEqual(self.sites("bench-runner"), [])
                (self.root / runner).unlink()
        self.write("docs/plans/OTHER/DESIGN.md", "cargo bench -p engine --bench valley_culling\n")
        self.assertEqual(self.sites("bench-runner"), [("crates/engine/Cargo.toml", 7)])

    def test_shader_text_edit(self):
        bad = 'const SHADER: &str = include_str!("lit.wgsl");\nfn variant() -> String { SHADER.replace("LIGHTS", "4") }'
        good = 'const SHADER: &str = include_str!("lit.wgsl");\nfn variant() -> String { format!("const LIGHTS = 4u;\\n{SHADER}") }'
        self.write("crates/engine/src/lit.rs", bad)
        errors = self.found("shader-text-edit", "crates/engine/src/lit.rs")
        self.assertIn("crates/engine/src/lit.rs:2: shader-text-edit: make the variant a separate entry point", "\n".join(errors))
        self.write("crates/engine/src/lit.rs", good)
        self.assertEqual(self.sites("shader-text-edit"), [])
        self.write("crates/engine/src/lit.rs", "// WGSL\nfn edit(s: &str) -> String { s.replacen(\n 'a', \"b\", 1) }")
        self.assertEqual(len(self.sites("shader-text-edit")), 1)
        # Coarse but bounded: test files, test modules, strings and files without WGSL are left out.
        self.write("crates/engine/src/lit.rs", "fn edit(s: &str) -> String { s.replace('a', \"b\") }")
        self.write("crates/engine/tests/lit.rs", bad)
        self.write("crates/engine/src/doc.rs", 'const WGSL: &str = "x.replace(a)";\n#[cfg(test)]\nmod tests { fn t(s: &str) { s.replace("a", "b"); } }')
        self.assertEqual(self.sites("shader-text-edit"), [])

    def test_layering_ratchets_runtime_imports_and_paths(self):
        path = "crates/thrum-render/src/runtime.rs"
        baseline = "use crate::synthetic::Existing;\n"
        self.write(path, baseline)
        self.committed()
        self.passes("layering")

        for added in ("use crate::synthetic::New;", "fn frame() { crate::synthetic::draw(); }"):
            with self.subTest(added=added):
                self.write(path, baseline + added)
                self.assertIn(f"{path}:2: layering:", self.refused("layering"))
                self.assertTrue(shapes.check(self.root, tighten=True))

        self.write(path, baseline + "#[cfg(test)] mod test_only { use crate::synthetic::Fixture; }")
        self.passes("layering")
        self.write(path, "")
        self.committed()
        self.passes("layering")
        self.write(path, baseline)
        self.assertIn(f"{path}:1: layering:", self.refused("layering"))

    def test_layering_counts_scoped_use_trees_and_paths(self):
        source = """use crate::{
    synthetic::{First, Second},
    atmosphere as sky,
    unrelated as synthetic,
};
fn frame() { super::synthetic::draw(); crate::atmosphere::prepare(); }
// crate::synthetic::comment
const LABEL: &str = "crate::synthetic::literal";
"""
        render = "crates/thrum-render/src/"
        expected = []
        for relative, lines in (
            ("graph.rs", [2, 3, 6, 6]),
            ("present/surface.rs", [2, 6]),
            ("runtime/frame.rs", [2, 6]),
            ("timing/query.rs", [2, 3, 6, 6]),
            ("contribution/graph.rs", []),
            ("runtime_helpers.rs", []),
            ("runtime/example_tests.rs", []),
            ("runtime/tests/helper.rs", []),
        ):
            self.write(render + relative, source)
            expected.extend((render + relative, line) for line in lines)
        self.assertCountEqual(self.sites("layering"), expected)

    def test_layering_ignores_test_only_modules_and_files(self):
        render = "crates/thrum-render/src/"
        self.write(render + "runtime.rs", """#[cfg(all(target_os = "macos", test))]
mod fixtures;
mod sandbox;
#[cfg(test)]
pub(crate) mod local {
    #[cfg(test)]
    mod sandbox;
    use crate::synthetic::Fixture;
}
#[cfg(any(test, feature = "drawing"))]
mod drawing { use crate::synthetic::Draw; }
""")
        reference = "use crate::synthetic::Fixture;"
        self.write(render + "runtime/fixtures.rs", reference)
        self.write(render + "runtime/fixtures/data.rs", reference)
        self.write(render + "runtime/sandbox.rs", reference)
        self.write(render + "runtime/standalone.rs", "#![cfg(test)]\n" + reference)
        self.assertCountEqual(self.sites("layering"), [
            (render + "runtime.rs", 11),
            (render + "runtime/sandbox.rs", 1),
        ])

    KIT = '[packages.support]\nmanifest="crates/support/Cargo.toml"\ntest_role="support"\n'

    def frozen(self, rule, bad, more, path):
        """One more site than the committed count fails the check, which names the kit and the patterns."""
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        self.write(path, bad)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(shapes.check(self.root, tighten=True), [])
        git = ["git", "-C", str(self.root), "-c", "user.name=t", "-c", "user.email=t@t"]
        subprocess.run([*git, "add", "-A"], check=True)
        subprocess.run([*git, "commit", "-qm", "baseline"], check=True)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(shapes.check(self.root, rule), [])
        self.write(path, bad + "\n" + more)
        with contextlib.redirect_stdout(io.StringIO()):
            errors = "\n".join(shapes.check(self.root, rule))
            refused = shapes.check(self.root, tighten=True)
        self.assertIn(f"{path}:", errors)
        self.assertIn(f"{rule}: ", errors)
        self.assertIn("thrum_test_support::", errors)
        self.assertIn("patterns.md#tests", errors)
        self.assertTrue(refused, "tighten cannot grant the new site")

    READBACK = 'fn read(b: &wgpu::Buffer) { b.slice(..).map_async(wgpu::MapMode::Read, |_| {}); }'

    def test_test_readback(self):
        good = 'fn read() -> Vec<u8> { thrum_test_support::readback::buffer(&device, &queue, &source, ..) }'
        self.pair("test-readback", self.READBACK, good, "crates/engine/tests/gpu.rs")
        self.pair("test-readback", 'fn read() { encoder.map_buffer_on_submit(\n        &staging,\n        MapMode::Read,\n        ..,\n        |_| {},\n    );\n}',
                  'fn read() { let bytes = readback.wait(&device, queue.submit([encoder.finish()])); }',
                  "crates/engine/src/visibility/tests.rs")
        # Writing, comments and strings are not a readback.
        self.write("crates/engine/tests/gpu.rs", 'fn write(b: &wgpu::Buffer) { b.map_async(wgpu::MapMode::Write, .., |_| {}); }\n'
                   '// b.map_async(wgpu::MapMode::Read, .., |_| {});\nconst S: &str = "x.map_async(MapMode::Read, ..)";')
        self.assertEqual(self.sites("test-readback"), [])
        # The same code outside a test file, and in the kit itself, is not counted.
        self.write("crates/engine/tests/gpu.rs", "")
        self.write(".config/architecture.toml", self.KIT)
        for path in ("crates/engine/src/readback.rs", "crates/support/src/readback.rs",
                     "crates/support/src/readback/tests.rs", "crates/support/tests/readback.rs"):
            self.write(path, self.READBACK)
        self.assertEqual(self.sites("test-readback"), [])
        self.write("crates/support/src/readback.rs", "")
        self.write(".config/architecture.toml", "")
        self.assertEqual(len(self.sites("test-readback")), 2)

    def test_test_readback_exempts_a_named_function_only(self):
        from unittest import mock
        import shape_matchers
        code = ('fn retire(b: &wgpu::Buffer) {\n    let f = |x| { x };\n'
                '    b.map_async(wgpu::MapMode::Read, .., |_| {});\n}\n'
                'fn read(b: &wgpu::Buffer) { b.map_async(wgpu::MapMode::Read, .., |_| {}); }\n')
        self.write("crates/engine/tests/gpu.rs", code)
        self.assertEqual(len(self.sites("test-readback")), 2)
        exempt = {("crates/engine/tests/gpu.rs", "retire"): "maps a range inside the host's retirement loop"}
        with mock.patch.dict(shape_matchers.TEST_READBACK_EXEMPT, exempt):
            self.assertEqual(len(self.sites("test-readback")), 1)
        other = {("crates/engine/tests/other.rs", "retire"): "another file"}
        with mock.patch.dict(shape_matchers.TEST_READBACK_EXEMPT, other):
            self.assertEqual(len(self.sites("test-readback")), 2)

    def test_test_readback_is_frozen(self):
        self.frozen("test-readback", self.READBACK,
                    'fn again(b: &wgpu::Buffer) { b.map_async(wgpu::MapMode::Read, .., |_| {}); }',
                    "crates/engine/tests/gpu.rs")

    DEADLINE = 'fn settle() { loop { assert!(Instant::now() < deadline, "never settled"); } }'

    def test_test_deadline(self):
        good = 'fn settle() { thrum_test_support::wait::until("settled", LIMIT, || done().then_some(())); }'
        self.pair("test-deadline", self.DEADLINE, good, "crates/engine/tests/clock.rs")
        self.pair("test-deadline", 'fn settle() { assert!(\n        std::time::Instant::now() <= deadline\n    );\n}', good,
                  "crates/engine/src/sim/tests.rs")
        # A timing bound on elapsed time, a comment and a string are not a hand-written deadline wait.
        self.write("crates/engine/tests/clock.rs", 'fn bound() { assert!(start.elapsed() < LIMIT); }\n'
                   '// assert!(Instant::now() < deadline);\nconst S: &str = "assert!(Instant::now() < deadline)";')
        self.assertEqual(self.sites("test-deadline"), [])
        self.write("crates/engine/tests/clock.rs", "")
        self.write(".config/architecture.toml", self.KIT)
        for path in ("crates/engine/src/clock.rs", "crates/support/src/wait.rs", "crates/support/src/tests.rs"):
            self.write(path, self.DEADLINE)
        self.assertEqual(self.sites("test-deadline"), [])

    def test_test_deadline_is_frozen(self):
        self.frozen("test-deadline", self.DEADLINE,
                    'fn again() { assert!(Instant::now() < deadline); }', "crates/engine/tests/clock.rs")


    # The counts that keep tests quick.

    def committed(self):
        """Record the counts as they stand and commit them, as a landing does."""
        if not (self.root / ".git").exists():
            subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(shapes.check(self.root, tighten=True), [])
        git = ["git", "-C", str(self.root), "-c", "user.name=t", "-c", "user.email=t@t"]
        subprocess.run([*git, "add", "-A"], check=True)
        subprocess.run([*git, "commit", "-qm", "landing"], check=True)

    def refused(self, rule):
        with contextlib.redirect_stdout(io.StringIO()):
            errors = shapes.check(self.root, rule)
            whole = shapes.check(self.root)
        self.assertTrue(errors, rule)
        self.assertTrue(whole, rule)
        return "\n".join(errors)

    def passes(self, rule):
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(shapes.check(self.root, rule), [])

    NEXTEST = """[profile.default]
slow-timeout = { period = "10s", terminate-after = 1 }

[[profile.default.overrides]]
filter = 'package(engine) & binary(=gpu)'
test-group = 'gpu'

[[profile.default.overrides]]
filter = \'\'\'
    (binary_id(=engine::scene) & test(=settles))
  | (binary_id(=engine::scene) & test(=module::drifts))
\'\'\'
slow-timeout = { period = "10s" }
"""

    def test_limit_exempt_counts_names_and_only_falls(self):
        self.write(".config/nextest.toml", self.NEXTEST)
        self.assertEqual(self.sites("limit-exempt"), [(".config/nextest.toml", 10), (".config/nextest.toml", 11)])
        self.committed()
        self.passes("limit-exempt")
        # A name added fails, with the remedy and the pattern entry that names the rule.
        self.write(".config/nextest.toml", self.NEXTEST.replace(
            "test(=module::drifts))\n", "test(=module::drifts))\n  | (binary_id(=engine::scene) & test(=slow))\n"))
        errors = self.refused("limit-exempt")
        self.assertIn(".config/nextest.toml:12: limit-exempt: ", errors)
        self.assertIn("make the test fast", errors)
        self.assertIn("patterns.md#the-smallest-world", errors)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertTrue(shapes.check(self.root, tighten=True), "tighten cannot grant the new name")
        # A name removed is recorded, after which the count stands lower.
        self.write(".config/nextest.toml", self.NEXTEST.replace("  | (binary_id(=engine::scene) & test(=module::drifts))\n", ""))
        self.committed()
        self.write(".config/nextest.toml", self.NEXTEST)
        self.assertIn("exceeds historical low 1", self.refused("limit-exempt"))

    def test_limit_exempt_refuses_a_wide_override_and_a_later_default(self):
        self.write(".config/nextest.toml", self.NEXTEST)
        self.committed()
        for wide in ("binary_id(=engine::scene)", "package(engine)",
                     "(binary_id(=engine::scene) & test(settles))",
                     "(binary_id(=engine::scene) & test(=settles)) | binary(=gpu)"):
            self.write(".config/nextest.toml", self.NEXTEST + f"\n[[profile.default.overrides]]\nfilter = '{wide}'\n"
                       "slow-timeout = { period = \"10s\" }\n")
            errors = self.refused("limit-exempt")
            self.assertIn(".config/nextest.toml:15: limit-exempt: an override that changes the limit", errors)
            self.assertIn("patterns.md#the-smallest-world", errors)
        # An override that changes no limit is not counted, whatever it names.
        self.write(".config/nextest.toml", self.NEXTEST + "\n[[profile.default.overrides]]\nfilter = 'package(x)'\n"
                   "threads-required = 4\n")
        self.passes("limit-exempt")
        for default in ('{ period = "10s", terminate-after = 4 }', '{ period = "31s", terminate-after = 1 }',
                        '{ period = "10s", terminate-after = 6 }', '{ period = "10s" }', '"10s"',
                        '{ period = "2m", terminate-after = 1 }'):
            self.write(".config/nextest.toml", self.NEXTEST.replace(
                'slow-timeout = { period = "10s", terminate-after = 1 }', f"slow-timeout = {default}"))
            errors = self.refused("limit-exempt")
            self.assertIn(".config/nextest.toml:2: limit-exempt: the default limit on one test is missing, later", errors)
        self.write(".config/nextest.toml", self.NEXTEST.replace('"10s", terminate-after = 1', '"15s", terminate-after = 2'))
        self.passes("limit-exempt")
        # A deleted default is cargo-nextest's own, which stops no test.
        self.write(".config/nextest.toml", self.NEXTEST.replace(
            'slow-timeout = { period = "10s", terminate-after = 1 }\n', ""))
        self.assertIn(".config/nextest.toml:1: limit-exempt: the default limit on one test is missing",
                      self.refused("limit-exempt"))
        # A default written as a sub-table is read, and refused at its own header.
        table = '[profile.default.slow-timeout]\nperiod = "15s"\nterminate-after = {after}\n'
        config = self.NEXTEST.replace('slow-timeout = { period = "10s", terminate-after = 1 }\n', "")
        self.write(".config/nextest.toml", config + "\n" + table.format(after=4))
        self.assertIn(".config/nextest.toml:14: limit-exempt: the default limit", self.refused("limit-exempt"))
        self.write(".config/nextest.toml", config + "\n" + table.format(after=2))
        self.passes("limit-exempt")

    def test_test_binary_refuses_a_second_target_without_a_reason(self):
        self.write("crates/engine/tests/it.rs", "mod scene_more;\n")
        self.write("crates/engine/tests/scene.rs", "#[test]\nfn settles() {}\n")
        self.write("crates/engine/tests/flow/main.rs", "mod helper;\n")
        self.write("crates/engine/tests/flow/helper.rs", "")
        self.write("crates/engine/tests/support/mod.rs", "")
        self.write("crates/listed/Cargo.toml", '[package]\nname = "listed"\nautotests = false\n\n'
                   '# Apart: too short a reason\n[[test]]\nname = "kept"\npath = "tests/support/kept.rs"\n\n'
                   '[[test]]\nname = "probe"\nrequired-features = ["probe"]\n\n'
                   '# Apart: a wasm32 program the browser runner loads whole,\n# as a page.\n'
                   '[[test]]\npath = "tests/page.rs"\nname = "page"\n')
        self.write("crates/listed/tests/support/kept.rs", "")
        self.write("crates/listed/tests/ignored.rs", "")
        # A helper module, `it`, a file under autotests = false and a target with its reason are not counted.
        self.assertEqual(sorted(self.sites("test-binary")),
                         [("crates/engine/tests/flow/main.rs", 1), ("crates/engine/tests/scene.rs", 1),
                          ("crates/listed/Cargo.toml", 7), ("crates/listed/Cargo.toml", 11)])
        self.committed()
        self.passes("test-binary")
        self.write("crates/engine/tests/drift.rs", "#[test]\nfn drifts() {}\n")
        errors = self.refused("test-binary")
        self.assertIn("crates/engine/tests/drift.rs:1: test-binary: 1 above historical file count 0", errors)
        self.assertIn("`mod <file>;` in tests/it.rs", errors)
        self.assertIn("`# Apart: ", errors)
        self.assertIn("patterns.md#an-existing-test-binary", errors)

    def test_the_test_flags_say_what_a_target_holds(self):
        def manifest(lib, bin):
            self.write("crates/sums/Cargo.toml", f'[package]\nname = "sums"\n[lib]\n{lib}\n'
                       f'[[bin]]\nname = "sum"\npath = "src/main.rs"\n{bin}')
        off, no_doc = "test = false\n", "doctest = false\n"
        self.write("crates/sums/src/lib.rs", "// #[test] in a comment\n/// ```text\n/// 1 + 1\n/// ```\nmod add;\n")
        self.write("crates/sums/src/main.rs", "fn main() {}\n")
        self.write("crates/sums/src/add.rs", "")
        manifest(off + no_doc, off)
        self.committed()
        self.passes("test-flags")
        manifest("", "")
        errors = self.refused("test-flags")
        self.assertIn("crates/sums/src/lib.rs holds no unit test", errors)
        self.assertIn("crates/sums/src/lib.rs holds no doc example", errors)
        self.assertIn("crates/sums/src/main.rs holds no unit test", errors)
        # What a module of the library holds is the library's, and does not run while the flag is off.
        self.write("crates/sums/src/add.rs", "/// ```\n/// sums::add();\n/// ```\npub fn add() {}\n#[test]\nfn adds() {}\n")
        manifest("", off)
        self.passes("test-flags")
        manifest(off + no_doc, off)
        errors = self.refused("test-flags")
        self.assertIn("`test = false` keeps from running", errors)
        self.assertIn("`doctest = false` keeps from running", errors)

    def test_an_example_that_names_its_own_crate_is_compiled_alone(self):
        def example(fence, line):
            self.write("tools/sums/src/rules.rs", f"/// ```{fence}\n/// {line}\n/// ```\npub fn rules() {{}}\n")
        example("", "let module = declared(\"crate::rules\");")
        self.committed()
        self.passes("doc-example")
        example("standalone_crate", "add(rules_module!(crate::rules));")
        self.passes("doc-example")
        example("text", "add(rules_module!(crate::rules));")
        self.passes("doc-example")
        example("no_run", "add(rules_module!(crate::rules));")
        errors = self.refused("doc-example")
        self.assertIn("tools/sums/src/rules.rs:2: doc-example: ", errors)
        self.assertIn("patterns.md#a-doc-example", errors)

    def test_a_refusal_does_not_hide_another_rules_errors(self):
        self.write(".config/nextest.toml", self.NEXTEST)
        self.committed()
        self.write(".config/nextest.toml", self.NEXTEST.replace("terminate-after = 1", "terminate-after = 9"))
        self.write("crates/engine/src/lib.rs", "pub fn load() -> Result<(), String> { todo!() }")
        with contextlib.redirect_stdout(io.StringIO()):
            errors = "\n".join(shapes.check(self.root))
        self.assertIn("limit-exempt: the default limit", errors)
        self.assertIn("string-errors", errors)

    def test_the_pattern_entries_exist_and_name_their_rules(self):
        sections, name = {}, None
        for line in (Path(shapes.ROOT) / shapes.PATTERNS).read_text().splitlines():
            if line.startswith("## "):
                name = line[3:].lower().replace(" ", "-")
            elif line.startswith("<a id="):
                name = line.split('"')[1]
            sections[name] = sections.get(name, "") + line
        for rule, (_, section, _) in shapes.RULES.items():
            self.assertIn(f"`{rule}`", sections.get(section, ""), rule)


if __name__ == "__main__":
    unittest.main()
