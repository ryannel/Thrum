"""Adversarial fixtures for checks that guard subsequent agent contributions."""
import copy
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest.mock import patch

import design_hashes
import ledger
import repo_check
import sdk_release_name
import sim2d_profile


class RuleProfile(unittest.TestCase):
    def test_headless_profile_is_a_fresh_declaration_check_without_a_play_receipt(self):
        import game_rules
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            info = {"target_directory": work}
            with (patch.object(game_rules, "metadata", return_value=info) as meta,
                  patch.object(game_rules, "checked_rules") as rules):
                module = unittest.mock.Mock()
                module.digest.return_value = "expected"
                rules.return_value = (module, "expected", None)
                with self.assertRaisesRegex(ValueError, "merge profile"):
                    game_rules.check(folder, headless=True, validate_startup=True, outcomes=[])
                self.assertEqual(game_rules.check(folder, outcomes=[], headless=True), "expected")
                self.assertEqual(meta.call_args.args[1], ("--no-default-features",))
                self.assertEqual(rules.call_args.args[-1], ("--no-default-features",))
                module.check_sources.assert_called_once()
                module.check_isolated.assert_called_once()
                rules.return_value = (module, "wrong", None)
                with self.assertRaisesRegex(ValueError, "compiled digest"):
                    game_rules.check(folder, outcomes=[], headless=True)
                self.assertFalse((folder / "checked-rules").exists())
                rules.return_value = (module, "expected", None)
                game_rules.check(folder, outcomes=[])
                self.assertEqual(meta.call_args.args[1], ())
                self.assertEqual(rules.call_args.args[-1], ())
                self.assertEqual((folder / "checked-rules/expected").read_text(), "expected\n")

    def test_refusal_probes_share_dependencies_but_each_compiles_its_own_library(self):
        names, builds = {}, set()

        def lint(path, target, profile, directory):
            name = tomllib.loads(path.read_text())["lib"]["name"]
            source = (path.parent / "src/lib.rs").read_text()
            self.assertEqual(names.setdefault(name, source), source)
            self.assertTrue(path.with_name("clippy.toml").is_file())
            builds.add(directory)
            if source == "refused" and target == "native" and profile == "dev":
                return 1, "expected refusal"
            return 0, "pass"

        with tempfile.TemporaryDirectory() as work, patch.object(sim2d_profile, "ROOT", Path(work)):
            fixture = Path(work) / ".config/sim2d-profile/fixtures.toml"
            fixture.parent.mkdir(parents=True)
            fixture.write_text('baseline = "allowed"\n[cases.bad]\nsource = "refused"\n'
                               'target = "native"\nprofile = "dev"\ndiagnostic = "expected refusal"\n')
            with patch.object(sim2d_profile, "clippy", side_effect=lint):
                self.assertEqual(12, len(sim2d_profile.controls()))
            self.assertEqual({"allowed", "refused"}, set(names.values()))
            self.assertEqual(1, len(builds))
            with patch.object(sim2d_profile, "clippy", return_value=(0, "pass")):
                with self.assertRaisesRegex(RuntimeError, "expected refusal"):
                    sim2d_profile.controls()
            self.assertEqual([], list((Path(work) / "tmp/sim2d").iterdir()))

    def test_only_ordinary_rules_share_clippy_across_all_targets_and_profiles(self):
        packages = {
            "base": {"manifest": "base/Cargo.toml", "profile_base": True},
            "first": {"manifest": "first/Cargo.toml", "rule_package": True},
            "game": {"manifest": "game/Cargo.toml", "rule_package": True, "rules_module": True},
            "last": {"manifest": "last/Cargo.toml", "rule_package": True},
        }
        matrix = [(target, mode) for target in sim2d_profile.TARGETS for mode in sim2d_profile.PROFILES]
        with (patch.object(sim2d_profile, "packages", return_value=packages),
              patch.object(sim2d_profile, "package_configuration_errors", return_value=[]) as validate,
              patch("game_rules.check") as game,
              patch.object(sim2d_profile, "clippy", return_value=(0, "pass")) as lint):
            rows = sim2d_profile.check()
            self.assertEqual(validate.call_count, len(packages))
            game.assert_called_once_with(sim2d_profile.ROOT / "game", outcomes=[], headless=False)
            self.assertEqual([c.kwargs["members"] for c in lint.call_args_list],
                             [()] * len(matrix) + [["first", "last"]] * len(matrix))
            self.assertCountEqual([(r["package"], r["target"], r["profile"]) for r in rows],
                                  [(name, *pair) for name in ("base", "first", "last") for pair in matrix])
            game.reset_mock()
            self.assertEqual(sim2d_profile.check(headless=True), rows)
            game.assert_called_once_with(sim2d_profile.ROOT / "game", outcomes=[], headless=True)
            lint.side_effect = [(0, "pass")] * len(matrix) + [(1, "bad member")]
            with self.assertRaisesRegex(RuntimeError, "first, last"):
                sim2d_profile.check()
            lint.reset_mock()
            validate.side_effect = [[], [], [], ["missing profile configuration"]]
            with self.assertRaisesRegex(RuntimeError, "last: missing profile configuration"):
                sim2d_profile.check()
            lint.assert_not_called()


class DevLauncher(unittest.TestCase):
    @unittest.skipUnless(shutil.which("bash"), "the Unix dev launcher requires Bash")
    def test_configured_wrapper_is_opt_in_and_explicit_wrapper_is_preserved(self):
        with tempfile.TemporaryDirectory() as directory:
            tools = Path(directory)
            rustup = tools / "rustup"
            rustup.symlink_to(Path(__file__).with_name("child_fixture_exec.sh").resolve())
            (tools / "rustup.body").write_text(
                f"#!{sys.executable}\n"
                "import json, os, sys\n"
                "if sys.argv[1:2] == ['which']:\n"
                f"    print({str(tools / 'rustc')!r})\n"
                "else:\n"
                "    print(json.dumps({'wrapper': os.environ.get('RUSTC_WRAPPER', 'configured-wrapper')}))\n"
            )
            for supplied in [None, "", "/explicit/compiler-wrapper"]:
                with self.subTest(supplied=supplied):
                    environment = dict(os.environ, PATH=str(tools) + os.pathsep + os.environ["PATH"])
                    environment.pop("RUSTC_WRAPPER", None)
                    if supplied is not None:
                        environment["RUSTC_WRAPPER"] = supplied
                    result = subprocess.run(
                        ["bash", str(repo_check.ROOT / "dev"), "help"],
                        env=environment, text=True, capture_output=True, check=True,
                    )
                    self.assertEqual(json.loads(result.stdout)["wrapper"], supplied or "")


class HeldOutTests(unittest.TestCase):
    def test_held_out_requires_one_open_owner_for_each_kind_of_exception(self):
        for line in ("p not-run it features=f {owner} # fails on startup",
                     "p it release # held-for-failure {owner} fails under load"):
            with self.subTest(line=line), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                plan = root / "docs/plans/MODULE-2"
                plan.mkdir(parents=True)

                def errors(owner):
                    return repo_check.check_held_out(root, line.format(owner=owner))

                for bad in ("", "owner=MODULE-2", "owner=../MODULE:WP2", "owner=MODULE-2:WP2 owner=M:WP1"):
                    self.assertIn("owner=<MODULE>:WP<n>", errors(bad)[0])
                valid = "owner=MODULE-2:WP2"
                self.assertIn("cannot verify", errors(valid)[0])
                (plan / "DONE.json").write_text(json.dumps({"work_packages": [{"id": "WP1"}]}))
                self.assertIn("missing", errors(valid)[0])
                item = {"id": "WP2", "status": "in_progress"}
                (plan / "DONE.json").write_text(json.dumps({"work_packages": [item]}))
                self.assertEqual(errors(valid), [])
                (plan / "RECORD.json").write_text(json.dumps({"work_packages": {"WP2": {"done": {"by": "review"}}}}))
                self.assertIn("is Done", errors(valid)[0])
                (plan / "RECORD.json").write_text("bad record")
                self.assertIn("cannot verify", errors(valid)[0])
                (plan / "RECORD.json").write_text("{}")
                item["status"] = "done"
                (plan / "DONE.json").write_text(json.dumps({"work_packages": [item]}))
                self.assertIn("is Done", errors(valid)[0])

    def test_held_out_leaves_a_duration_based_long_test_alone(self):
        with tempfile.TemporaryDirectory() as directory:
            text = "# example held-for-failure\np it debug # one hour soak\np features=one it\n"
            self.assertEqual(repo_check.check_held_out(Path(directory), text), [])


class PublishedManifests(unittest.TestCase):
    def test_outside_exact_version_requires_a_reason(self):
        declared = {"requirement": "=1.2.3"}
        exact = {"name": "outside", "req": "=1.2.3"}
        check = repo_check.published_external_error
        self.assertIn("must use a range", check("engine", exact, declared, {}, {"1.2.3"}))
        self.assertIsNone(check("engine", exact, declared, {"outside": "Backend ABI"}, {"1.2.3"}))
        self.assertIsNone(check("engine", dict(exact, req="^1.2.3"), declared, {}, {"1.2.3"}))
        self.assertIn("must resolve", check("engine", dict(exact, req="^1.2.3"), declared, {}, {"1.2.4"}))

    def test_mixed_engine_versions_and_missing_changelog_are_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "Cargo.toml").write_text('[workspace.package]\nversion = "0.1.0"\n')
            changelog = root / "CHANGELOG.md"
            changelog.write_text("## Unreleased\n")
            dep = {"name": "core", "req": "=0.2.0", "path": str(root / "core"), "kind": None}
            metadata = {"workspace_members": ["sdk", "core"], "packages": [
                {"id": "sdk", "name": "sdk", "dependencies": [dep]},
                {"id": "core", "name": "core", "dependencies": []},
            ]}
            policy = {"published_manifests": {"roots": ["sdk"], "changelog": changelog.name}}
            check = lambda: repo_check.check_published_manifests(root, metadata, policy)
            self.assertEqual(check(), [
                "published workspace version has no changelog entry: 0.1.0",
                "sdk: published engine dependency core must use =0.1.0",
            ])
            changelog.write_text("## 0.1.0\n")
            self.assertEqual(len(check()), 1)
            dep["req"] = "=0.1.0"
            self.assertEqual(check(), [])


    def test_wgpu_ranges_are_refused(self):
        for name in ("wgpu", "wgpu-core", "wgpu-hal"):
            with self.subTest(name=name):
                exact = {"name": name, "req": "=30.0.1"}
                declared = {"requirement": "=30.0.1"}
                reason = {name: "Metal release pin"}
                check = repo_check.published_external_error
                self.assertIsNone(check("engine", exact, declared, reason, {"30.0.1"}))
                self.assertIn("must keep exact pin", check(
                    "engine", dict(exact, req="^30.0.1"), declared, reason, {"30.0.1"}))

    def test_versioned_dev_edge_ships_but_path_only_does_not(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "Cargo.toml").write_text('[workspace.package]\nversion = "0.1.0"\n')
            (root / "CHANGELOG.md").write_text("## 0.1.0\n")
            manifest = root / "sdk/Cargo.toml"
            manifest.parent.mkdir()
            dep = {"name": "core", "rename": "internal", "req": "*",
                   "path": str(root / "core"), "kind": "dev"}
            metadata = {"workspace_members": ["sdk", "core"], "packages": [
                {"id": "sdk", "name": "sdk", "manifest_path": str(manifest), "dependencies": [dep]},
                {"id": "core", "name": "core", "dependencies": []},
            ]}
            # Both crates are already release roots. Only the dev requirement changes.
            policy = {"published_manifests": {"roots": ["sdk", "core"], "changelog": "CHANGELOG.md"}}
            for req, suffix, passes in (
                ("*", "", True), ("*", ', version = "*"', False),
                ("^0.1.0", ', version = "0.1.0"', False), ("=0.1.0", ', version = "=0.1.0"', True),
            ):
                with self.subTest(req=req, suffix=suffix):
                    dep["req"] = req
                    manifest.write_text("[target.'cfg(unix)'.dev-dependencies]\n"
                                        f'internal = {{ package = "core", path = "../core"{suffix} }}\n')
                    errors = repo_check.check_published_manifests(root, metadata, policy)
                    self.assertEqual(errors, [] if passes else [
                        "sdk: published engine dependency core must use =0.1.0"])

    def test_release_name_projection_tracks_manifest(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            manifest = root / sdk_release_name.MANIFEST
            manifest.parent.mkdir(parents=True)
            manifest.write_text('[package]\nname = "new-sdk"\n[lib]\nname = "thrum"\n')
            capsule = root / sdk_release_name.CAPSULE
            capsule.parent.mkdir(parents=True)
            capsule.write_text("old-sdk\n")
            projection = root / "example/Cargo.toml"
            projection.parent.mkdir()
            projection.write_text('thrum = { package = "old-sdk" }\nold-sdk-helper = "1"\n')
            with patch.object(sdk_release_name, "PROJECTIONS", ("example/Cargo.toml",)):
                sdk_release_name.synchronize(root)
                sdk_release_name.synchronize(root)
            self.assertEqual(capsule.read_text(), "new-sdk\n")
            self.assertEqual(projection.read_text(), 'thrum = { package = "new-sdk" }\nold-sdk-helper = "1"\n')
            self.assertIn('name = "thrum"', manifest.read_text())


class RepositoryChecks(unittest.TestCase):
    def test_markdown_walk_keeps_local_docs_but_excludes_nested_git_roots(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            (root / ".git").mkdir()
            local = root / ".claude" / "notes.md"
            local.parent.mkdir()
            local.write_text("[broken local link](missing.md)\n")
            for name, worktree in (("worktrees/g5", True), ("clone", False)):
                nested = root / ".claude" / name
                nested.mkdir(parents=True)
                if worktree:
                    (nested / ".git").write_text("gitdir: /some/main/.git/worktrees/g5\n")
                else:
                    (nested / ".git").mkdir()
                (nested / "README.md").write_text("[unfinished](missing.md)\n")
            files = repo_check.markdown_files(root)
            self.assertEqual(files, [local])
            errors, count = repo_check.check_links(root.resolve(), files)
            self.assertEqual(count, 1)
            self.assertEqual(len(errors), 1)

    def test_links_reject_missing_file_anchor_and_escape(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            page = root / "index.md"
            page.write_text('# Here\n[ok](#here)\n[no](missing.md)\n[bad](#absent)\n[out](../outside.md)\n```md\n[example](ignored.md)\n```\n')
            errors, count = repo_check.check_links(root, [page])
            self.assertEqual(count, 4)
            self.assertEqual(len(errors), 3)
            self.assertTrue(any("missing anchor" in e for e in errors))

    def test_rust_layout_rejects_test_items_in_production_and_bare_ignore(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            src = root / "crates/core/src/lib.rs"
            src.parent.mkdir(parents=True)
            src.write_text(
                "#[cfg(test)]\nmod tests;\n"
                "#[cfg(test)]\n#[path = \"x.rs\"]\npub(crate) mod observer {}\n"
                "#[cfg(test)]\nfn probe() {}\n"
                "#[test]\n#[ignore = \"device only\"]\nfn reasoned() {}\n"
                "#[test]\n#[ignore]\nfn bare() {}\n"
            )
            integration = root / "crates/core/tests/it.rs"
            integration.parent.mkdir()
            integration.write_text("#[cfg(test)]\nfn helper() {}\n")
            errors, notes = repo_check.check_rust_layout(root, repo_check.rust_files(root))
            self.assertEqual(len(errors), 2)
            self.assertEqual(notes, [])
            self.assertTrue(any("lib.rs:6" in e and "test module" in e for e in errors))
            self.assertTrue(any("lib.rs:12" in e and "needs a reason" in e for e in errors))

    def test_file_size_counts_code_only_and_separates_note_from_limit(self):
        note_at, limit = repo_check.FILE_LINES["production"]
        body = "fn f() {}\n"
        padding = "\n// comment\n" * limit
        inline_tests = "#[cfg(test)]\nmod tests {\n" + body * limit + "}\n"
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            src = root / "crates/core/src"
            src.mkdir(parents=True)
            (src / "small.rs").write_text(body * note_at + padding + inline_tests)
            (src / "noted.rs").write_text(body * (note_at + 1))
            (src / "large.rs").write_text(body * (limit + 1))
            (src / "tests.rs").write_text(body * (limit + 1))
            errors, notes = repo_check.check_rust_layout(root, repo_check.rust_files(root))
            self.assertEqual([e.split(":")[0] for e in errors], ["crates/core/src/large.rs"])
            self.assertEqual([n.split(":")[0] for n in notes], ["crates/core/src/noted.rs", "crates/core/src/tests.rs"])

    def test_explicit_and_duplicate_heading_anchors(self):
        self.assertEqual(repo_check.anchors('# One\n# One\n<a id="manual"></a>\n'), {'one', 'one-1', 'manual'})

    def test_dependency_policy_catches_renamed_target_build_edge(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            packages = []
            policy = {"packages": {}}
            for name in ("core", "tools"):
                path = root / name / "Cargo.toml"
                path.parent.mkdir()
                path.write_text('[package]\nversion.workspace=true\nedition.workspace=true\nrust-version.workspace=true\npublish.workspace=true\n[lints]\nworkspace=true\n')
                packages.append({"id": name, "name": name, "manifest_path": str(path), "dependencies": []})
                policy["packages"][name] = {"manifest": f"{name}/Cargo.toml", "allowed_workspace_dependencies": []}
            metadata = {"workspace_members": ["core", "tools"], "packages": packages}
            self.assertEqual(repo_check.check_packages(root, metadata, policy), [])
            packages[0]["dependencies"] = [{"name": "tools", "rename": "innocent_alias", "path": str(root / "tools"), "kind": "build", "target": 'cfg(windows)'}]
            self.assertIn("forbidden workspace dependency: core -> tools", repo_check.check_packages(root, metadata, policy))
            policy["packages"]["core"]["allowed_workspace_dependencies"] = ["tools"]
            self.assertEqual(repo_check.check_packages(root, metadata, policy), [])
            del policy["packages"]["tools"]
            self.assertTrue(any("registry mismatch" in e for e in repo_check.check_packages(root, metadata, policy)))

    def test_workspace_registry_refuses_game_declaration(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            path = root / "examples" / "showcase" / "Cargo.toml"
            path.parent.mkdir(parents=True)
            path.write_text('[package]\nversion.workspace=true\nedition.workspace=true\nrust-version.workspace=true\npublish.workspace=true\n[lints]\nworkspace=true\n')
            metadata = {"workspace_members": ["showcase"], "packages": [
                {"id": "showcase", "name": "showcase", "manifest_path": str(path), "dependencies": []}]}
            base_policy = {"packages": {"showcase": {"manifest": "examples/showcase/Cargo.toml",
                                                     "allowed_workspace_dependencies": []}}}
            self.assertEqual(repo_check.check_packages(root, metadata, base_policy), [])
            with_boundary = copy.deepcopy(base_policy)
            with_boundary["boundaries"] = {"external_game": "showcase", "game_manifest": "examples/showcase/Cargo.toml"}
            self.assertTrue(any("games live outside this workspace" in e
                                for e in repo_check.check_packages(root, metadata, with_boundary)))
            with_role = copy.deepcopy(base_policy)
            with_role["packages"]["showcase"]["role"] = "game"
            self.assertTrue(any("cannot declare itself a game" in e
                                for e in repo_check.check_packages(root, metadata, with_role)))
            with_flag = copy.deepcopy(base_policy)
            with_flag["packages"]["showcase"]["game"] = True
            self.assertTrue(any("cannot declare itself a game" in e
                                for e in repo_check.check_packages(root, metadata, with_flag)))

    def test_unregistered_manifest_is_rejected_without_a_folder_count_limit(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            registered = root / "crates" / "core" / "Cargo.toml"
            registered.parent.mkdir(parents=True)
            registered.write_text("[package]\nname='core'\n")
            metadata = {"workspace_members": ["core"], "packages": [
                {"id": "core", "name": "core", "manifest_path": str(registered)}]}
            self.assertEqual(repo_check.check_manifest_inventory(root, metadata), [])
            extra = root / "crates" / "new_module" / "Cargo.toml"
            extra.parent.mkdir()
            extra.write_text("[package]\nname='new_module'\n")
            self.assertEqual(repo_check.check_manifest_inventory(root, metadata),
                             ["unregistered package manifest: crates/new_module/Cargo.toml"])

    def test_long_test_must_sit_in_a_listed_binary_that_holds_only_long_tests(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            tests = root / "crates" / "core" / "tests"
            (tests / "support").mkdir(parents=True)
            soak = tests / "support" / "soak.rs"
            soak.write_text("mod fly;\n#[test]\nfn quick() {}\n")
            (tests / "support" / "fly.rs").write_text(
                "#[test]\n#[ignore = \"long: ./dev long-tests runs it\"]\nfn hour() {}\n")
            other = tests / "other.rs"
            other.write_text("#[test]\n#[ignore = \"needs a cooked store\"]\nfn cooked() {}\n")
            metadata = {"workspace_members": ["core"], "packages": [{
                "id": "core", "name": "core", "targets": [
                    {"kind": ["test"], "name": "soak", "src_path": str(soak)},
                    {"kind": ["test"], "name": "other", "src_path": str(other)}]}]}
            listed = "# comment\ncore soak release\n"
            check = repo_check.check_long_tests
            self.assertEqual(check(root, metadata, listed), [])
            unlisted = check(root, metadata, "")
            self.assertEqual(len(unlisted), 1)
            self.assertIn("crates/core/tests/support/fly.rs:2: long test hour", unlisted[0])
            self.assertIn(".config/long-tests.txt", unlisted[0])
            other.write_text("#[test]\n#[ignore = \"long: probe\"]\nfn probe() {}\n")
            self.assertTrue(any("long test probe" in e for e in check(root, metadata, listed)))
            soak.write_text("mod fly;\n#[test]\n#[ignore = \"measurement\"]\nfn timing() {}\n")
            other.write_text("")
            mixed = check(root, metadata, listed)
            self.assertEqual(len(mixed), 1)
            self.assertIn("ignored test timing is in core soak", mixed[0])
            malformed = check(root, metadata, "core soak fast\ncore gone debug\n")
            self.assertTrue(any(e.startswith(".config/long-tests.txt:1: expected `<package> <test binary> release|debug`") for e in malformed))
            self.assertIn(".config/long-tests.txt: core has no test binary gone", malformed)

    def test_test_file_no_target_compiles_fails_and_names_where_to_declare_it(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            tests = root / "crates" / "core" / "tests"
            (tests / "support").mkdir(parents=True)
            (tests / "lanes").mkdir()
            (tests / "fixtures").mkdir()
            it = tests / "it.rs"
            it.write_text("mod support;\nmod clock;\nmod nested {\n    mod deep;\n}\n")
            # A helper only a declared file reaches, and one only a helper's inline module reaches.
            (tests / "clock.rs").write_text("use crate::support;\nmod lanes {\n    mod lane;\n}\n#[test]\nfn ticks() {}\n")
            (tests / "clock").mkdir()
            (tests / "clock" / "lanes").mkdir()
            (tests / "clock" / "lanes" / "lane.rs").write_text("#[test]\nfn lane() {}\n")
            (tests / "support.rs").write_text("pub(crate) mod world;\n// mod commented_out;\n")
            (tests / "support" / "world.rs").write_text("pub(crate) fn world() {}\n")
            (tests / "nested").mkdir()
            (tests / "nested" / "deep.rs").write_text("#[test]\nfn deep() {}\n")
            # A bench whose files sit in `tests/` compiles them.
            (tests / "fixtures" / "bench.rs").write_text("fn main() {}\n")
            manifest = root / "crates" / "core" / "Cargo.toml"
            manifest.write_text("[package]\n")
            metadata = {"workspace_members": ["core"], "packages": [{
                "id": "core", "name": "core", "manifest_path": str(manifest), "targets": [
                    {"kind": ["lib"], "name": "core", "src_path": str(root / "crates/core/src/lib.rs")},
                    {"kind": ["test"], "name": "it", "src_path": str(it)},
                    {"kind": ["bench"], "name": "bench", "src_path": str(tests / "fixtures" / "bench.rs")}]}]}
            check = repo_check.check_test_files_compiled
            self.assertEqual(check(root, metadata), [])
            # A file left out of `it`, one only a comment names, and one in a folder nothing declares.
            (tests / "drift.rs").write_text("#[test]\nfn drifts() {}\n")
            (tests / "support" / "commented_out.rs").write_text("")
            (tests / "lanes" / "lane.rs").write_text("#[test]\nfn lane() {}\n")
            errors = check(root, metadata)
            self.assertEqual(len(errors), 3, errors)
            self.assertTrue(errors[0].startswith("crates/core/tests/drift.rs: no test target of core compiles this file"))
            self.assertIn("declare it as `mod drift;` in crates/core/tests/it.rs", errors[0])
            self.assertIn("as a [[test]] in crates/core/Cargo.toml", errors[0])
            self.assertTrue(errors[1].startswith("crates/core/tests/lanes/lane.rs: "))
            self.assertTrue(errors[2].startswith("crates/core/tests/support/commented_out.rs: "))
            # Declared in the package's `it` target, the file passes; so does one with a target of its own.
            it.write_text(it.read_text() + "mod drift;\n")
            (tests / "support" / "commented_out.rs").unlink()
            metadata["packages"][0]["targets"].append(
                {"kind": ["test"], "name": "lanes", "src_path": str(tests / "lanes" / "lane.rs")})
            self.assertEqual(check(root, metadata), [])

    def test_feature_gated_test_must_be_covered_by_the_main_tier_list(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            render, game = root / "crates" / "render", root / "examples" / "game"
            (render / "tests").mkdir(parents=True)
            (render / "src" / "tests").mkdir(parents=True)
            (game / "tests" / "stage").mkdir(parents=True)
            seam = render / "tests" / "seam.rs"
            seam.write_text("#![cfg(feature = \"counters\")]\n#[test]\nfn seam() {}\n")
            unit = render / "src" / "tests" / "device.rs"
            unit.write_text("#[cfg(all(test, feature = \"counters\"))]\nfn probe() {}\n")
            stage = game / "tests" / "stage" / "main.rs"
            stage.write_text("#[cfg(\n    feature = \"probe\",\n)]\nmod gated;\n")
            (game / "tests" / "stage" / "gated.rs").write_text("#[test]\nfn gated() {}\n")
            fault = game / "tests" / "fault.rs"
            fault.write_text("#[test]\nfn fault() {}\n")
            plain = game / "tests" / "plain.rs"
            plain.write_text("#[test]\nfn plain() { assert!(cfg!(test)); }\n")
            on = game / "tests" / "on.rs"
            on.write_text("#[cfg(feature = \"always\")]\n#[test]\nfn on() {}\n")

            def target(name, path, required=()):
                return {"kind": ["test"], "name": name, "src_path": str(path), "required-features": list(required)}

            metadata = {"workspace_members": ["render", "game"], "packages": [
                {"id": "render", "name": "render", "manifest_path": str(render / "Cargo.toml"),
                 "features": {"counters": []}, "dependencies": [],
                 "targets": [{"kind": ["lib"], "name": "render", "src_path": str(render / "src" / "lib.rs")},
                             target("seam", seam)]},
                {"id": "game", "name": "game", "manifest_path": str(game / "Cargo.toml"),
                 "features": {"probe": [], "always": [], "default": ["always"]}, "dependencies": [
                     {"name": "render", "features": [], "optional": False, "target": None}],
                 "targets": [target("stage", stage), target("fault", fault, ["render/fault"]),
                             target("plain", plain), target("on", on)]}]}
            check = repo_check.check_feature_tests
            listed = ("render features=counters\n"
                      "game features=probe stage\n"
                      "game features=render/fault fault\n")
            self.assertEqual(check(root, metadata, listed), [])
            # A new gated file in a package listed whole is covered with no edit to the list.
            (render / "tests" / "zz_probe_gpu.rs").write_text("#[cfg(feature = \"counters\")]\n#[test]\nfn z() {}\n")
            metadata["packages"][0]["targets"].append(target("zz_probe_gpu", render / "tests" / "zz_probe_gpu.rs"))
            self.assertEqual(check(root, metadata, listed), [])
            # A new gated file in a package listed by binary names the file, the feature and the list.
            newer = game / "tests" / "newer.rs"
            newer.write_text("#[test]\n#[cfg(feature = \"probe\")]\nfn newer() {}\n")
            metadata["packages"][1]["targets"].append(target("newer", newer))
            errors = check(root, metadata, listed)
            self.assertEqual(len(errors), 1)
            self.assertIn("examples/game/tests/newer.rs:2", errors[0])
            self.assertIn("feature probe", errors[0])
            self.assertIn(".config/long-tests.txt", errors[0])
            self.assertEqual(check(root, metadata, listed.replace("probe stage", "probe stage newer")), [])
            # A required feature the list lacks fails; so does every gated file once its line goes.
            metadata["packages"][1]["targets"][2]["required-features"] = ["probe"]
            errors = check(root, metadata, listed.replace("probe stage", "probe stage newer"))
            self.assertEqual(len(errors), 1)
            self.assertIn("[[test]] plain: requires feature probe", errors[0])
            # Cargo builds a target only with all its required features, so one line must give them all.
            metadata["packages"][1]["targets"][2]["required-features"] = ["probe", "render/fault"]
            split = listed.replace("probe stage", "probe stage newer plain").replace("fault fault", "fault fault plain")
            self.assertEqual(len(check(root, metadata, split)), 1)
            self.assertEqual(check(root, metadata, split + "game features=probe,render/fault plain\n"), [])
            metadata["packages"][1]["targets"][2]["required-features"] = []
            bare = check(root, metadata, "")
            self.assertEqual(sorted(e.split(":")[0] for e in bare), sorted([
                "crates/render/src/tests/device.rs", "crates/render/tests/seam.rs",
                "crates/render/tests/zz_probe_gpu.rs", "examples/game/Cargo.toml [[test]] fault",
                "examples/game/tests/newer.rs", "examples/game/tests/stage/main.rs"]))
            # A library test module is covered only by a whole entry.
            self.assertTrue(any("src/tests/device.rs" in e
                                for e in check(root, metadata, "render features=counters seam zz_probe_gpu\n")))
            # A binary listed as not run, with its owner and failure, is accounted for; without them it is not.
            not_run = listed.replace("probe stage", "probe stage newer").replace("game features=render/fault fault\n", "")
            self.assertEqual(check(root, metadata, not_run + "game not-run fault features=render/fault owner=X:WP1 # fails\n"), [])
            self.assertEqual(len(check(root, metadata, not_run + "game not-run fault features=render/fault owner=X:WP1\n")), 1)
            self.assertIn(".config/long-tests.txt:3: expected `<package> not-run",
                          repo_check.parse_main_tier_list(not_run + "game not-run fault features=render/fault\n")[2][0])
            # The list's own lines are checked against the workspace.
            wrong = check(root, metadata, listed + "game features=nothing stage\nnone features=x\ngame features=probe gone\n")
            self.assertIn(".config/long-tests.txt:4: game has no feature nothing", wrong)
            self.assertIn(".config/long-tests.txt:5: no workspace package none", wrong)
            self.assertIn(".config/long-tests.txt:6: game has no test binary gone", wrong)

    def test_feature_gated_library_test_code_must_be_covered(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            source = root / "examples" / "game" / "src"
            (source / "host").mkdir(parents=True)
            lib = source / "lib.rs"
            lib.write_text("mod host;\n#[cfg(test)]\nmod checks;\n#[cfg(feature = \"probe\")]\npub fn probe() {}\n")
            # Production code behind a feature, a brace in a string, and a gated test in the inline module.
            scene = source / "host" / "scene.rs"
            scene.write_text(
                "#[cfg(feature = \"probe\")]\npub fn live() { let _ = \"}\"; }\n"
                "#[cfg(test)]\nmod tests {\n    fn brace() -> &'static str { \"{\" }\n"
                "    #[cfg(all(feature = \"probe\", not(target_arch = \"wasm32\")))]\n    #[test]\n    fn gated() {}\n}\n"
                "#[cfg(feature = \"other\")]\npub fn after() {}\n")
            (source / "host.rs").write_text("pub mod scene;\n")
            checks = source / "checks.rs"
            checks.write_text("#[test]\nfn plain() {}\n")
            metadata = {"workspace_members": ["game"], "packages": [
                {"id": "game", "name": "game", "manifest_path": str(root / "examples" / "game" / "Cargo.toml"),
                 "features": {"probe": [], "other": [], "off": []}, "dependencies": [],
                 "targets": [{"kind": ["rlib", "cdylib"], "name": "game", "src_path": str(lib)}]}]}
            check = repo_check.check_feature_tests
            # Production cfgs (lib.rs, `live`, `after`) are not test code; the inline gated test is.
            errors = check(root, metadata, "")
            self.assertEqual(len(errors), 1)
            self.assertIn("examples/game/src/host/scene.rs:6", errors[0])
            self.assertIn("feature probe", errors[0])
            self.assertIn("`lib`", errors[0])
            self.assertEqual(check(root, metadata, "game features=probe lib\n"), [])
            self.assertEqual(check(root, metadata, "game features=probe\n"), [])
            # Another binary's line does not cover the library's tests.
            metadata["packages"][0]["targets"].append(
                {"kind": ["test"], "name": "other_bin", "src_path": str(root / "examples" / "game" / "tests" / "o.rs")})
            self.assertEqual(len(check(root, metadata, "game features=probe other_bin\n")), 1)
            # A `#[cfg(test)] mod checks;` file is test code whole, and so is a `#[test]` item's cfg.
            checks.write_text("#[cfg(feature = \"other\")]\n#[test]\nfn gated() {}\n")
            lib.write_text(lib.read_text() + "#[test]\n#[cfg(feature = \"off\")]\nfn top() {}\n")
            errors = check(root, metadata, "game features=probe lib\n")
            self.assertEqual(sorted(e.split(":")[0] for e in errors),
                             ["examples/game/src/checks.rs", "examples/game/src/lib.rs"])
            # A feature under `not(...)` only turns a test off, so it needs no line.
            checks.write_text("#[cfg(not(feature = \"other\"))]\n#[test]\nfn ungated() {}\n")
            lib.write_text(lib.read_text().replace("cfg(feature = \"off\")", "cfg(test)"))
            self.assertEqual(check(root, metadata, "game features=probe lib\n"), [])
            self.assertIn(".config/long-tests.txt:1: game has no test binary gone",
                          check(root, metadata, "game features=probe gone\n"))

    def test_shipping_runtime_closures_reject_target_specific_authoring_and_sqlite(self):
        mac = "aarch64-apple-darwin"
        ios = "aarch64-apple-ios"
        with patch.object(repo_check.subprocess, "run") as run:
            def cargo_tree(command, **_kwargs):
                package = command[command.index("--package") + 1]
                target = command[command.index("--target") + 1]
                self.assertEqual(command[command.index("--edges") + 1], "normal")
                packages = [package, *{
                    mac: ("thrum-cook", "hound", "lewton", "ogg", "rubato"),
                    ios: ("thrum-source", "rusqlite", "libsqlite3-sys"),
                }.get(target, ())]
                return repo_check.subprocess.CompletedProcess(
                    command, 0, stdout="".join(f"{name} v0.1.0\n" for name in packages)
                )

            run.side_effect = cargo_tree
            errors = repo_check.check_shipping_runtime_closures(Path("."), "1.99.1")
            self.assertEqual(run.call_count, 4)
        self.assertEqual(errors, [
            *(f"v1-game on {mac} includes authoring package: {name}"
              for name in ("hound", "lewton", "ogg", "rubato", "thrum-cook")),
            *(f"v1-game-ios on {ios} includes authoring package: {name}"
              for name in ("libsqlite3-sys", "rusqlite", "thrum-source")),
        ])

    def test_sdk_headless_closure_uses_only_skylarks_normal_dependencies_without_defaults(self):
        with patch.object(repo_check.subprocess, "run") as run:
            run.return_value = repo_check.subprocess.CompletedProcess(
                [], 0, stdout="skylark v0.1.0\nthrum v0.1.0\nthrum-sim2d v0.1.0\n"
            )
            check = repo_check.check_sdk_headless_closure
            self.assertEqual(check(Path("."), "stable"), [])
            command = run.call_args.args[0]
            self.assertEqual(command[command.index("--package") + 1], "skylark")
            self.assertEqual(command[command.index("--target") + 1], "all")
            self.assertEqual(command[command.index("--edges") + 1], "normal")
            self.assertIn("--no-default-features", command)

            run.return_value.stdout += "thrum-app v0.1.0\nthrum-network v0.1.0\nwgpu v30.0.1\n"
            self.assertEqual(check(Path("."), "stable"), [
                f"skylark with default features off includes headless-forbidden package: {name}"
                for name in ("thrum-app", "thrum-network", "wgpu")
            ])

    def test_unused_direct_dependency_requires_a_source_use_or_reasoned_macro_record(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            package_dir = root / "examples" / "v1-game"
            (package_dir / "src").mkdir(parents=True)
            manifest = package_dir / "Cargo.toml"
            manifest.write_text("[package]\nname='v1-game'\n")
            source = package_dir / "src" / "lib.rs"
            source.write_text("pub fn game() {}\n")
            metadata = {"workspace_members": ["game"], "packages": [{
                "id": "game", "name": "v1-game", "manifest_path": str(manifest),
                "dependencies": [{"name": "generated-runtime", "rename": None}],
            }]}
            policy = {"packages": {"v1-game": {}}}
            self.assertEqual(repo_check.check_unused_direct_dependencies(metadata, policy),
                             ["unused direct dependency: v1-game -> generated_runtime"])
            source.write_text("use generated_runtime::Bridge;\n")
            self.assertEqual(repo_check.check_unused_direct_dependencies(metadata, policy), [])
            source.write_text("pub fn game() {}\n")
            policy["packages"]["v1-game"]["implicit_dependencies"] = {
                "generated-runtime": "generated by the export macro"
            }
            self.assertEqual(repo_check.check_unused_direct_dependencies(metadata, policy), [])
            policy["packages"]["v1-game"]["implicit_dependencies"]["generated-runtime"] = ""
            self.assertIn("invalid implicit dependency record: v1-game -> generated-runtime",
                          repo_check.check_unused_direct_dependencies(metadata, policy))

    def test_external_dependency_requires_exact_version_and_review_record(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            manifest = root / "crates" / "core" / "Cargo.toml"
            manifest.parent.mkdir(parents=True)
            manifest.write_text('[package]\nversion.workspace=true\nedition.workspace=true\nrust-version.workspace=true\npublish.workspace=true\n[lints]\nworkspace=true\n')
            dependency = {"name": "hecs", "path": None,
                          "source": "registry+https://github.com/rust-lang/crates.io-index",
                          "req": "^0.11.2", "kind": None, "target": None}
            metadata = {"workspace_members": ["core"], "packages": [
                {"id": "core", "name": "core", "manifest_path": str(manifest),
                 "dependencies": [dependency]}]}
            policy = {"packages": {"core": {"manifest": "crates/core/Cargo.toml",
                                            "allowed_workspace_dependencies": []}},
                      "external_dependencies": {}}
            self.assertIn("unregistered external dependency: core -> hecs",
                          repo_check.check_packages(root, metadata, policy))
            policy["external_dependencies"]["hecs"] = {
                "requirement": "=0.11.2", "license": "MIT OR Apache-2.0",
                "purpose": "private component storage", "target_cost": "review Wasm and native builds"}
            self.assertIn("external dependency must use declared exact version: hecs",
                          repo_check.check_packages(root, metadata, policy))
            dependency["req"] = "=0.11.2"
            self.assertEqual(repo_check.check_packages(root, metadata, policy), [])

    def test_stale_digest_is_not_silently_refreshed(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            file = root / "docs/design/spec.md"
            file.parent.mkdir(parents=True)
            file.write_text("selected mechanism")
            digests = {"spec.md": design_hashes.digest(file)}
            (root / design_hashes.DIGESTS).write_text(design_hashes.render(digests))
            before = (root / design_hashes.DIGESTS).read_text()
            self.assertEqual(design_hashes.check_hashes(root), [])
            file.write_text("changed mechanism")
            errors = design_hashes.check_hashes(root)
            self.assertEqual(len(errors), 1)
            self.assertTrue(errors[0].startswith("stale current design digest: spec.md"), errors)
            self.assertEqual((root / design_hashes.DIGESTS).read_text(), before)


class LedgerShape(unittest.TestCase):
    """Each fault the compact maturity ledger's check refuses, on a ledger right but for that fault."""

    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)
        plans = self.root / "docs/plans/SKY"
        plans.mkdir(parents=True)
        packages = [{"id": "WP1", "status": "done", "items": []}, {"id": "WP2", "status": "parked", "items": []},
                    {"id": "WP3", "status": "not_started", "items": []}]
        (plans / "DONE.json").write_text(json.dumps({"module": "SKY", "work_packages": packages}))
        (plans / "RECORD.json").write_text(json.dumps({"work_packages": {"WP1": {"done": {"by": "review"}}}}))
        (self.root / "docs/sdk").mkdir()
        (self.root / "docs/sdk/llms.txt").write_text("- [Skies](skies.md): Light a sky.\n")
        (self.root / "crates/thrum-sky").mkdir(parents=True)
        (self.root / "crates/thrum-sky/Cargo.toml").write_text("")

    def tearDown(self):
        self.directory.cleanup()

    def ledger(self):
        return {
            "schema_version": 2, "reading": "One row for each capability.",
            "targets": ["mac-metal", "chrome-webgpu"], "state_vocabulary": copy.deepcopy(ledger.VOCABULARY),
            "responsibilities": [{"id": "E1", "name": "Environment", "design": "modules/ENVIRONMENT.md"}],
            "capabilities": [
                {"id": "clear_sky", "name": "A clear sky", "responsibility": "E1", "reach": "crate thrum-sky", "modules": ["SKY"],
                 "implementation": "partial", "correctness": "passed", "visuals": "inspected",
                 "device": {"mac-metal": "under_load"}, "rests_on": ["SKY:WP1"], "waits_on": ["SKY:WP3 measures it in Chrome"]},
                {"id": "night_sky", "name": "A night sky", "responsibility": "E1", "reach": "none", "modules": [],
                 "implementation": "not_started", "correctness": "not_run", "visuals": "not_reviewed",
                 "device": {}, "rests_on": []}],
            "techniques": [{"technique": "Analytic sky", "source": "https://example.org", "owner": "render",
                            "capability": "clear_sky"}],
        }

    def faults(self, value, text=None):
        return ledger.check(self.root, ledger.layout(value) if text is None else text)[0]

    def refused(self, value, *words, text=None):
        errors = self.faults(value, text)
        self.assertTrue(errors, "the fault was not refused")
        joined = "\n".join(errors)
        for word in words:
            self.assertIn(word, joined)
        return joined

    def test_ledger_right_but_for_nothing_passes(self):
        self.assertEqual(self.faults(self.ledger()), [])

    def test_ledger_refuses_top_level_key_outside_the_seven(self):
        value = self.ledger()
        value["history"] = ["landed"]
        self.refused(value, "top-level key history", "the ledger holds only")

    def test_ledger_refuses_key_of_the_old_shape_with_the_five_rules(self):
        value = self.ledger()
        value["water_in_play"] = {"scope": "a landing entry"}
        self.refused(value, "water_in_play", "five rules", "MATURITY.md")
        value = self.ledger()
        value["capabilities"][0]["status_record"] = "Done by review"
        self.refused(value, "clear_sky", "status_record", "five rules")

    def test_ledger_refuses_row_field_outside_the_twelve(self):
        value = self.ledger()
        value["capabilities"][0]["colour"] = "blue"
        self.refused(value, "maturity row clear_sky", "colour", "use only")

    def test_ledger_refuses_row_missing_a_required_field(self):
        value = self.ledger()
        del value["capabilities"][0]["visuals"]
        self.refused(value, "maturity row clear_sky", "visuals is missing")

    def test_ledger_keeps_a_true_reach_on_every_row(self):
        value = self.ledger()
        value["capabilities"][0]["reach"] = "sdk skies"
        self.assertEqual(self.faults(value), [])
        for reach, why in (("sdk clouds", "no chapter 'clouds'"), ("crate thrum-sky thrum-moon", "no crate thrum-moon"),
                           ("soon", "is not a reach"), ("sdk", "is not a reach"), ("none yet", "is not a reach")):
            value["capabilities"][0]["reach"] = reach
            self.refused(value, "maturity row clear_sky", why, "thrum describe")
        value = self.ledger()
        value["capabilities"][1]["reach"] = "crate thrum-sky"
        self.refused(value, "maturity row night_sky", "nothing is built, so its reach is none")
        del value["capabilities"][1]["reach"]
        self.refused(value, "maturity row night_sky", "reach is missing")

    def test_ledger_refuses_state_outside_the_vocabulary(self):
        value = self.ledger()
        value["capabilities"][0]["correctness"] = "mostly"
        self.refused(value, "maturity row clear_sky", "'mostly' is not a state", "passed")
        value = self.ledger()
        value["capabilities"][0]["device"]["mac-metal"] = "fast"
        self.refused(value, "maturity row clear_sky", "'fast'", "under_load")

    def test_ledger_refuses_device_target_outside_targets(self):
        value = self.ledger()
        value["capabilities"][0]["device"]["iphone"] = "function_only"
        self.refused(value, "maturity row clear_sky", "'iphone' is not in targets", "mac-metal")

    def test_ledger_refuses_row_over_800_characters(self):
        value = self.ledger()
        value["capabilities"][0]["note"] = "x" * 800
        self.refused(value, "maturity row clear_sky", "over 800", "shorten the note")

    def test_ledger_refuses_technique_over_400_characters(self):
        value = self.ledger()
        value["techniques"][0]["technique"] = "y" * 400
        self.refused(value, "over 400", "shorten it")

    def test_ledger_refuses_technique_naming_no_row(self):
        value = self.ledger()
        value["techniques"][0]["capability"] = "sunsets"
        self.refused(value, "'sunsets' is no row", "name the id of the row")

    def test_ledger_refuses_file_over_50000_bytes(self):
        value = self.ledger()
        row = value["capabilities"][1]
        value["capabilities"] += [dict(row, id=f"night_sky_{n}", note="z" * 560) for n in range(80)]
        self.assertTrue(all(len(json.dumps(r)) <= 800 for r in value["capabilities"]))
        self.refused(value, "over 50000", "merge rows that stand alike")

    def test_ledger_refuses_id_used_twice(self):
        value = self.ledger()
        value["capabilities"][1]["id"] = "clear_sky"
        self.refused(value, "maturity row clear_sky", "used twice", "another id")

    def test_ledger_refuses_responsibility_not_listed(self):
        value = self.ledger()
        value["capabilities"][0]["responsibility"] = "Z9"
        self.refused(value, "maturity row clear_sky", "'Z9' is not listed", "from responsibilities")

    def test_ledger_refuses_pointer_to_a_work_package_no_done_when_has(self):
        value = self.ledger()
        value["capabilities"][0]["rests_on"] = ["SKY:WP9"]
        self.refused(value, "maturity row clear_sky", "SKY:WP9 is a work package no done-when file has")
        value = self.ledger()
        value["capabilities"][0]["waits_on"] = ["RAIN:WP1 settles the wet look"]
        self.refused(value, "maturity row clear_sky", "RAIN:WP1")
        value = self.ledger()
        value["capabilities"][0]["rests_on"] = ["1b7647014"]
        self.assertEqual(self.faults(value), [])

    def test_ledger_refuses_a_layout_other_than_the_one_layout(self):
        value = self.ledger()
        self.refused(value, "not in the one layout", "ledger.py --layout", text=json.dumps(value, indent=2) + "\n")

    def test_ledger_layout_puts_each_row_on_a_line_and_leaves_a_laid_out_file_as_it_is(self):
        text = ledger.layout(self.ledger())
        lines = text.splitlines()
        rows = [line for line in lines if line.startswith('{"id": ') and '"rests_on"' in line]
        self.assertEqual(len(rows), 2)
        self.assertEqual(lines[lines.index(rows[0]) + 1], "")
        path = self.root / ledger.LEDGER
        path.parent.mkdir(parents=True)
        path.write_text(text, encoding="utf-8")
        with patch.object(ledger, "ROOT", self.root):
            self.assertEqual(ledger.main(["--layout"]), 0)
        self.assertEqual(path.read_text(encoding="utf-8"), text)

    def test_ledger_notes_a_done_wait_and_a_parked_pointer_without_failing(self):
        value = self.ledger()
        value["capabilities"][0]["waits_on"] = ["SKY:WP1 measures it in Chrome"]
        value["capabilities"][0]["rests_on"] = ["SKY:WP1", "SKY:WP2"]
        errors, notes = ledger.check(self.root, ledger.layout(value))
        self.assertEqual(errors, [])
        self.assertTrue(any("waits_on SKY:WP1 is Done" in note for note in notes), notes)
        self.assertTrue(any("SKY:WP2, which is parked" in note for note in notes), notes)

    def test_ledger_faults_do_not_read_records(self):
        value = self.ledger()
        (self.root / "docs/plans/SKY/RECORD.json").unlink()
        self.assertEqual(self.faults(value), [])

    def test_landed_ledger_holds_its_shape(self):
        root = Path(__file__).resolve().parents[1]
        self.assertEqual(ledger.check(root)[0], [])


def load_tests(loader, suite, _pattern):
    """Keep shape fixtures in the ordinary ./dev check self-test gate too."""
    import test_shape_rules
    import test_shape_ratchet

    for module in (test_shape_rules, test_shape_ratchet):
        suite.addTests(loader.loadTestsFromModule(module))
    return suite


if __name__ == "__main__":
    unittest.main()
