#!/usr/bin/env python3
"""Exercise the merge cache with disposable Git worktrees and a small check."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import tomllib
import unittest
from unittest.mock import patch

if sys.platform == "darwin":
    import fcntl
    import merge_check_archive as archive
    import merge_verify as verify
    from test_merge_window import make_complete
    from verify_merge_window import invocation_record, resolve


# The fixture tests ordering and exit verdicts under concurrent builder load.
FIXTURE_TIMEOUT = 60


@unittest.skipUnless(sys.platform == "darwin", "the merge verification cache runs on macOS")
class MergeVerification(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        sandbox = Path(scratch.name).resolve()
        self.root = sandbox / "repo"
        self.root.mkdir()
        home = sandbox / "home"
        home.mkdir()
        self.cache = self.root / ".git/orchestrate" / verify.CACHE_DIRECTORY
        self.checkout = self.cache / "checkout"
        self.target = self.checkout / "target"
        # Admission overrides enter these fixtures only through run_check.
        self.env = {
            "PATH": os.pathsep.join(str(Path(entry).absolute()) for entry in os.get_exec_path()),
            "HOME": str(home),
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "Merge Test",
            "GIT_AUTHOR_EMAIL": "merge@example.invalid",
            "GIT_COMMITTER_NAME": "Merge Test",
            "GIT_COMMITTER_EMAIL": "merge@example.invalid",
        }
        self.git("init", "--quiet", "-b", "main")
        (self.root / ".gitignore").write_text("/target/\n/local.cfg\n")
        (self.root / "input").write_text("pass\n")
        dev = self.root / "dev"
        dev.symlink_to(Path(__file__).with_name("child_fixture_exec.sh").resolve())
        (self.root / "dev.body").write_text(r"""#!/bin/sh
set -eu
echo "check cwd=$PWD"
echo "merge capacity ${THRUM_MERGE_CAPACITY_DIR-}"
printf 'check RUSTFLAGS=%s\n' "${RUSTFLAGS-}"
printf 'check profile debug dev=%s test=%s\n' "${CARGO_PROFILE_DEV_DEBUG-}" "${CARGO_PROFILE_TEST_DEBUG-}"
test "$1" = check
mkdir -p target/nextest
echo artifact > target/artifact
touch target/nextest/run-report
if test -n "${FIXTURE_PRODUCTS-}"; then
  mkdir -p target/debug/deps
  if test -f target/debug/deps/libcommon.rlib; then
    echo "reused common artifact from $(cat target/debug/deps/libcommon.rlib)"
  else
    cat input > target/debug/deps/libcommon.rlib
  fi
  if test "$FIXTURE_PRODUCTS" = full; then
    unit=target/debug/build/common/0123456789abcdef
    mkdir -p "$unit/fingerprint" "$unit/out"
    touch "$unit/fingerprint/test-integration-test-it.json"
    dd if=/dev/zero of="$unit/out/it-0123456789abcdef" bs=1024 count=2048 2>/dev/null
    chmod +x "$unit/out/it-0123456789abcdef"
  fi
fi
if test -n "${FIXTURE_CACHE_DRIVER-}"; then
  exec "$FIXTURE_PYTHON" "$FIXTURE_CACHE_DRIVER"
fi
if test -n "${FIXTURE_READY-}"; then
  : > "$FIXTURE_READY"
  while ! test -f "$FIXTURE_RELEASE"; do sleep 0.03; done
fi
if test "$(cat input)" = script-only; then
  echo "selected: no Rust test binary; the change reaches no package"
else
  echo "selected: the test binaries of 1 packages"
fi
printf './dev check step times (wall):\n  2.0 s  tests\n'
printf 'fixture stderr\n' >&2
if test "$(cat input)" = fail; then
  echo 'local or committed assertion failed'
  exit 37
fi
if test -f examples/water/target/local-input; then
  echo 'caller-local water input failed'
  exit 38
fi
""")
        self.git("add", ".")
        self.git("commit", "--quiet", "-m", "fixture")
        self.git("update-ref", verify.MAIN, "HEAD")
        self.base = self.git("rev-parse", "HEAD")

    def git(self, *args, root=None):
        return subprocess.check_output(["git", *args], cwd=root or self.root, env=self.env, text=True).strip()

    def check_command(self, *, cargo_layout=False, river_products=None, cache_directory=None):
        runner = ("import sys; sys.path.insert(0, sys.argv[1]); import merge_verify as v;"
                  " v.FREE_FLOOR = v.BUILD_HEADROOM = 0;"
                  " v.CAP = int(v.os.environ.get('FIXTURE_CAP', v.CAP));")
        if not cargo_layout:
            runner += " v.check_cargo_layout = lambda root: None;"
        if river_products is not None:
            runner += f" v.LEGACY_RIVER_PRODUCTS = {river_products!r};"
        if cache_directory is not None:
            runner += f" v.CACHE_DIRECTORY = {cache_directory!r};"
        return [sys.executable, "-c", runner + " sys.exit(v.check())", str(Path(verify.__file__).parent)]

    def run_check(self, *, root=None, cargo_layout=False, river_products=None, cache_directory=None, **env):
        return subprocess.run(self.check_command(cargo_layout=cargo_layout, river_products=river_products,
                                                 cache_directory=cache_directory),
                              cwd=root or self.root, text=True,
                              capture_output=True, env=self.env | env, timeout=FIXTURE_TIMEOUT)

    def assert_check(self, result, status, *lines):
        self.assertEqual(result.returncode, status, result.stdout + result.stderr)
        for line in lines:
            self.assertIn(line, result.stdout)

    def test_cached_and_fallback_checks_share_first_pass_capacity(self):
        directory = self.cache.with_name("merge-test-capacity")
        self.assert_check(self.run_check(), 0, f"check cwd={self.checkout}", f"merge capacity {directory}")
        self.assert_check(self.run_check(THRUM_MERGE_CACHE="0"), 0, f"check cwd={self.root}",
                          f"merge capacity {directory}")

    def test_detached_worker_keeps_cache_checkout_after_driver_loss(self):
        self.check_detached_worker(driver_survives=False)

    def test_cache_maintenance_leaves_a_surviving_worker_alone(self):
        self.check_detached_worker(driver_survives=True)

    def check_detached_worker(self, *, driver_survives):
        scratch = self.root.parent
        worker, driver, release, events = (scratch / name for name in ("worker", "driver", "release", "events"))
        worker.write_text("""import json, os, time
from pathlib import Path
def mark(event):
 with Path(os.environ["FIXTURE_EVENTS"]).open("a") as stream:
  stream.write(json.dumps([event, time.monotonic(), os.getpid(), os.getcwd()]) + "\\n")
mark("worker-start")
while not Path(os.environ["FIXTURE_RELEASE"]).exists():
 time.sleep(.01)
mark("worker-exit")
""")
        driver.write_text("""import os, signal, subprocess, sys
from pathlib import Path
fd = int(os.environ["THRUM_MERGE_CACHE_FD"])
assert os.path.samestat(os.fstat(fd), os.stat(os.environ["THRUM_MERGE_CACHE_LEASE"]))
subprocess.Popen([sys.executable, os.environ["FIXTURE_CACHE_WORKER"]], pass_fds=(fd,),
                 stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
Path("worker-checkout-state").write_text("held")
if os.environ.get("FIXTURE_CACHE_DRIVER_SURVIVES"):
 raise SystemExit(37)
os.kill(os.getppid(), signal.SIGKILL)
""")
        first = subprocess.Popen(self.check_command(), cwd=self.root, env=self.env | {
            "FIXTURE_CACHE_DRIVER": str(driver), "FIXTURE_CACHE_WORKER": str(worker),
            "FIXTURE_PYTHON": sys.executable, "FIXTURE_RELEASE": str(release), "FIXTURE_EVENTS": str(events),
            "FIXTURE_CACHE_DRIVER_SURVIVES": "1" if driver_survives else "",
        }, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        try:
            stdout, stderr = first.communicate(timeout=FIXTURE_TIMEOUT)
            self.assertEqual(37 if driver_survives else -signal.SIGKILL, first.returncode, stdout + stderr)
            if driver_survives:
                self.assertIn("maintenance deferred to the next run (busy)", stdout)
            self.assertEqual("held", (self.checkout / "worker-checkout-state").read_text())
            limit = time.monotonic() + FIXTURE_TIMEOUT
            while not events.exists():
                self.assertLess(time.monotonic(), limit)
                time.sleep(.01)
            (self.root / "input").write_text("new candidate\n")
            self.git("commit", "-qam", "contender")
            self.assert_check(self.run_check(), 0, "(busy)", f"check cwd={self.root}")
            self.assertEqual(self.git("rev-parse", "HEAD", root=self.checkout), self.base)
            self.assertEqual("held", (self.checkout / "worker-checkout-state").read_text())
            during = [json.loads(row) for row in events.read_text().splitlines()]
            self.assertEqual([row[0] for row in during], ["worker-start"])
            self.assertEqual(Path(during[0][3]), self.checkout)
            release.touch()
            with (self.cache / "lock").open("rb") as lease:
                while True:
                    try:
                        fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
                        break
                    except BlockingIOError:
                        self.assertLess(time.monotonic(), limit)
                        time.sleep(.01)
            reused = self.run_check()
            self.assert_check(reused, 0, "reset (interrupted check or maintenance)", f"check cwd={self.checkout}")
            self.assertFalse((self.checkout / "worker-checkout-state").exists())
            self.assertEqual(self.git("rev-parse", "HEAD", root=self.checkout), self.git("rev-parse", "HEAD"))
            final = [json.loads(row) for row in events.read_text().splitlines()]
            self.assertEqual([row[0] for row in final], ["worker-start", "worker-exit"])
            scenario = "check exits with live worker" if driver_survives else "driver loss"
            print(f"cache checkout {scenario}: {final}, reset completed at {time.monotonic()}", flush=True)
        finally:
            release.touch()
            if first.poll() is None:
                first.kill()
                first.communicate(timeout=FIXTURE_TIMEOUT)

    def test_old_cache_maintenance_leaves_new_test_outputs(self):
        relative = Path("target/debug/build/common/0123456789abcdef")
        self.assert_check(self.run_check(FIXTURE_PRODUCTS="full"), 0, f"check cwd={self.checkout}")
        retained = self.checkout / relative

        def inventory():
            return {
                path: (path.stat().st_ino, path.stat().st_mtime_ns, path.read_bytes())
                for path in retained.rglob("*") if path.is_file()
            }

        snapshot = inventory()
        self.assertTrue(snapshot)
        for directory in ("merge-cargo", "merge-cargo-v2"):
            with self.subTest(directory=directory):
                old_checkout = self.cache.with_name(directory) / "checkout"
                # An older launcher can take its own lease while the active
                # cache is in use, and its trim cannot remove the active units.
                with (self.cache / "lock").open("r+b") as lock:
                    fcntl.flock(lock, fcntl.LOCK_EX)
                    self.assert_check(self.run_check(cache_directory=directory, FIXTURE_PRODUCTS="full",
                                                     FIXTURE_CAP=str(512 * 1024)),
                                      0, f"check cwd={old_checkout}", "trimmed built=")
                self.assertFalse((old_checkout / relative).exists())
                self.assertEqual(snapshot, inventory())

    def test_mac_wrappers_receive_nextests_threads_required(self):
        profile_path = Path(__file__).resolve().parents[1] / ".config/nextest.toml"
        with profile_path.open("rb") as source:
            profiles = tomllib.load(source)["profile"]
        default_weights = [
            (rule["filter"], [f"--thrum-merge-weight={rule['threads-required']}"])
            for rule in profiles["default"]["overrides"] if "threads-required" in rule
        ]
        for profile in ("merge-first", "merge-rerun"):
            with self.subTest(profile=profile):
                merge_weights = [(rule["filter"], rule["run-extra-args"])
                                 for rule in profiles[profile]["overrides"]]
                self.assertEqual(merge_weights, default_weights)

    def test_candidate_verdict_and_isolated_outputs(self):
        self.assert_check(self.run_check(), 0, "cold", f"base={self.base}", f"check cwd={self.checkout}")
        (self.root / "input").write_text("fail\n")
        self.git("commit", "--quiet", "-am", "failing candidate")
        failed = self.git("rev-parse", "HEAD")
        self.assert_check(self.run_check(), 37, f"warm candidate={failed}", f"base={self.base}",
                          "local or committed assertion failed")
        self.git("revert", "--no-edit", "HEAD")
        self.assert_check(self.run_check(), 0, "warm", f"check cwd={self.checkout}")
        self.assertTrue((self.target / "artifact").is_file())
        self.assertFalse((self.target / "nextest/run-report").exists())
        self.assertFalse((self.root / "target").exists())
        (self.root / "input").write_text("fail\n")
        self.assert_check(self.run_check(), 37, "staged, unstaged or untracked caller changes",
                          f"check cwd={self.root}", "local or committed assertion failed")
        self.check_cargo_debug_inheritance()

    def check_cargo_debug_inheritance(self):
        # Cargo exposes the inherited debug level to build scripts and the test
        # can observe it. Exercise the real shared and ignored-input routes.
        self.env["RUSTUP_HOME"] = os.environ.get("RUSTUP_HOME", str(Path.home() / ".rustup"))
        cargo = ["rustup", "run", "stable", "cargo"]
        (self.root / "src").mkdir()
        (self.root / "src/lib.rs").write_text(
            '#[test]\nfn inherited() { assert_eq!(env!("CALLER_DEBUG"), "false"); }\n'
        )
        (self.root / "build.rs").write_text(
            'fn main() { println!("cargo::rustc-env=CALLER_DEBUG={}", '
            'std::env::var("DEBUG").unwrap()); }\n'
        )
        (self.root / "dev.body").write_text(
            "#!/bin/sh\nexec rustup run stable cargo test --locked --offline --lib\n"
        )
        ignored_evidence = Path("docs", "evidence")
        (self.root / ".gitignore").write_text(f"/target/\n/{ignored_evidence}/\n")
        manifest = self.root / "Cargo.toml"
        package = '[package]\nname = "profile_probe"\nversion = "0.1.0"\nedition = "2024"\n'
        manifest.write_text(package)
        subprocess.run([*cargo, "generate-lockfile", "--offline"], cwd=self.root, env=self.env,
                       check=True, capture_output=True, timeout=FIXTURE_TIMEOUT)
        local_evidence = self.root / ignored_evidence
        local_evidence.parent.mkdir()
        config = Path(self.env["HOME"]) / ".cargo/config.toml"
        config.parent.mkdir(exist_ok=True)
        debug = "[profile.dev]\ndebug = false\n"
        for origin in ("manifest", "Cargo configuration", "environment"):
            with self.subTest(debug_from=origin):
                manifest.write_text(package + (debug if origin == "manifest" else ""))
                config.write_text(debug if origin == "Cargo configuration" else "")
                overrides = {"CARGO_PROFILE_DEV_DEBUG": "false"} if origin == "environment" else {}
                self.git("add", ".")
                self.git("commit", "--quiet", "--allow-empty", "-m", f"Debug setting from {origin}")
                ordinary = subprocess.run(["./dev", "check"], cwd=self.root, env=self.env | overrides,
                                          capture_output=True, text=True, timeout=FIXTURE_TIMEOUT)
                passed = "test inherited ... ok"
                self.assert_check(ordinary, 0, passed)
                self.assert_check(self.run_check(cargo_layout=True, **overrides), 0,
                                  "candidate=", f"base={self.base}", passed)
                local_evidence.mkdir()
                proof = local_evidence / "local.txt"
                proof.touch()
                self.assert_check(self.run_check(cargo_layout=True, **overrides), 0,
                                  f"checkout-local ignored path {ignored_evidence}", passed)
                proof.unlink()
                local_evidence.rmdir()

    def test_retains_common_build_products(self):
        cap = 512 * 1024
        self.assert_check(self.run_check(FIXTURE_CAP=str(cap), FIXTURE_PRODUCTS="full"),
                          0, "cold", "trimmed built=")
        self.assertLessEqual(verify.retained_bytes(self.checkout), cap)
        self.assertFalse((self.target / "debug/build/common/0123456789abcdef").exists())
        common = self.target / "debug/deps/libcommon.rlib"
        self.assertEqual("pass\n", common.read_text())

        (self.root / "input").write_text("next\n")
        self.git("commit", "--quiet", "-am", "a different candidate")
        next_commit = self.git("rev-parse", "HEAD")
        with (self.cache / "lock").open("r+b") as lease:
            fcntl.flock(lease, fcntl.LOCK_EX)
            self.assert_check(self.run_check(FIXTURE_CAP="0", FIXTURE_PRODUCTS="small"),
                              0, "busy", f"check cwd={self.root}")
            self.assertEqual("pass\n", common.read_text())
        self.assert_check(self.run_check(FIXTURE_CAP=str(cap), FIXTURE_PRODUCTS="small"), 0,
                          f"warm candidate={next_commit}", "reused common artifact from pass")

        with (self.cache / "lock").open("r+b") as lease:
            fcntl.flock(lease, fcntl.LOCK_EX)
            with patch.object(verify.shutil, "disk_usage") as disk_usage:
                # The former line-table allowance would admit this full-debug
                # build, even with the cache empty. Test the exact new boundary.
                full_debug_bytes = 13_222_957_056
                former_admission = verify.FREE_FLOOR + 10 * verify.GIB
                self.assertLess(former_admission - full_debug_bytes, verify.FREE_FLOOR)
                disk_usage.return_value.free = former_admission
                with self.assertRaisesRegex(verify.Unavailable, "low free space"):
                    verify.admit_space(self.cache, self.checkout)
                self.assertFalse(self.target.exists())
                required = verify.FREE_FLOOR + verify.BUILD_HEADROOM
                self.assertGreaterEqual(verify.BUILD_HEADROOM, full_debug_bytes)
                disk_usage.return_value.free = required - 1
                with self.assertRaisesRegex(verify.Unavailable, "low free space"):
                    verify.admit_space(self.cache, self.checkout)
                disk_usage.return_value.free = required
                self.assertEqual((0, required), verify.admit_space(self.cache, self.checkout))
                self.target.mkdir()
                (self.target / "cached").touch()
                disk_usage.return_value.free = verify.FREE_FLOOR - 1
                with self.assertRaisesRegex(verify.Unavailable, "low free space"):
                    verify.admit_space(self.cache, self.checkout)
                self.assertFalse(self.target.exists())
        self.assertEqual("next\n", (self.root / "target/debug/deps/libcommon.rlib").read_text())

    def test_trims_rendered_docs_before_workspace_test_units(self):
        self.assert_check(self.run_check(FIXTURE_PRODUCTS="full"), 0, "cold")
        test_unit = self.target / "debug/build/common/0123456789abcdef"
        old = self.target / "sdk-rustdoc"
        old.mkdir()
        (old / "fixture").write_bytes(b"x" * (1024 * 1024))
        rustdoc = self.target / "doc"
        rustdoc.mkdir()
        (rustdoc / "index.html").write_bytes(b"x" * (1024 * 1024))
        cap = verify.retained_bytes(self.checkout) - 1536 * 1024

        with patch.object(verify, "CAP", cap):
            retained = verify.trim(self.checkout, verify.retained_bytes(self.checkout))

        self.assertLessEqual(retained, cap)
        self.assertFalse(old.exists())
        self.assertFalse(rustdoc.exists())
        self.assertTrue((test_unit / "out/it-0123456789abcdef").is_file())

    def test_trims_main_drills_and_device_links_before_older_cpu_targets(self):
        self.assert_check(self.run_check(FIXTURE_PRODUCTS="full"), 0, "cold")
        inventory = self.checkout / ".config/device-tests.tsv"
        inventory.parent.mkdir()
        inventory.write_text("common::it\tcheck\tcpu\tworkspace\tc.rs\n"
                             "other::it\tcheck\tdevice\tworkspace\td.rs\n"
                             "other::soak\tcheck\tdevice\tignored:workspace\td.rs\n"
                             "other::probe\tcheck\tdevice\tfeature:other:probe\td.rs\n"
                             "common::draw\tcheck\tdevice\tworkspace\td.rs\n")
        cpu = self.target / "debug/build/common/0123456789abcdef"
        device = cpu.with_name("fedcba9876543210")
        shutil.copytree(cpu, device)
        fingerprint = device / "fingerprint/test-integration-test-it.json"
        fingerprint.rename(fingerprint.with_name("test-integration-test-draw.json"))
        os.utime(cpu, (1, 1))
        old = self.target / "game-rules-tests"
        old.mkdir()
        (old / "fixture").write_bytes(b"x" * (1024 * 1024))
        cap = verify.retained_bytes(self.checkout) - 512 * 1024

        with patch.object(verify, "CAP", cap):
            retained = verify.trim(self.checkout, verify.retained_bytes(self.checkout))
        self.assertLessEqual(retained, cap)
        self.assertFalse(old.exists())
        self.assertTrue(device.is_dir())
        self.assertTrue(cpu.is_dir())

        self.assertEqual({"test-integration-test-draw.json"}, verify.device_only_names(self.checkout))
        with patch.object(verify, "CAP", retained - 512 * 1024):
            self.assertLessEqual(verify.trim(self.checkout, retained), verify.CAP)
        self.assertFalse(device.exists())
        self.assertTrue((cpu / "out/it-0123456789abcdef").is_file())
        inventory.write_text("malformed\n")
        self.assertEqual(set(), verify.device_only_names(self.checkout))

    def test_trims_nextest_cargo_products_before_workspace_test_units(self):
        self.assert_check(self.run_check(FIXTURE_PRODUCTS="full"), 0, "cold")
        test_unit = self.target / "debug/build/common/0123456789abcdef"
        nested_cargo = self.target / "nextest-cargo"
        nested_cargo.mkdir()
        (nested_cargo / "fixture").write_bytes(b"x" * (1024 * 1024))
        cap = verify.retained_bytes(self.checkout) - 512 * 1024

        with patch.object(verify, "CAP", cap):
            retained = verify.trim(self.checkout, verify.retained_bytes(self.checkout))

        self.assertLessEqual(retained, cap)
        self.assertFalse(nested_cargo.exists())
        self.assertTrue((test_unit / "out/it-0123456789abcdef").is_file())

    def test_trims_cross_target_checks_after_test_links_before_resetting_target(self):
        self.assert_check(self.run_check(FIXTURE_PRODUCTS="full"), 0, "cold")
        test_unit = self.target / "debug/build/common/0123456789abcdef"
        cross = [self.target / "wasm32-unknown-unknown", self.target / "x86_64-pc-windows-msvc"]
        for folder in cross:
            folder.mkdir()
            (folder / "fixture.rmeta").write_bytes(b"x" * (1024 * 1024))
        cap = verify.retained_bytes(self.checkout) - 1536 * 1024

        with patch.object(verify, "CAP", cap):
            with patch.object(verify, "trim_tests", side_effect=lambda _c, _t, retained: (
                    self.assertTrue(all(folder.is_dir() for folder in cross)), retained)[1]):
                retained = verify.trim(self.checkout, verify.retained_bytes(self.checkout))

        self.assertLessEqual(retained, cap)
        self.assertFalse(any(folder.exists() for folder in cross))
        self.assertTrue(self.target.is_dir())
        self.assertTrue((test_unit / "out/it-0123456789abcdef").is_file())

    def test_verification_debug_defaults_keep_caller_overrides(self):
        self.assert_check(self.run_check(), 0, "dev=line-tables-only test=line-tables-only")
        self.assert_check(self.run_check(RUSTFLAGS="-Cdebuginfo=1", CARGO_PROFILE_TEST_DEBUG="2"),
                          0, f"check cwd={self.root}", "check RUSTFLAGS=-Cdebuginfo=1",
                          "dev= test=2")
        config = Path(self.env["HOME"]) / ".cargo/config.toml"
        config.parent.mkdir()
        config.write_text('[env]\nCARGO_PROFILE_DEV_DEBUG = "false"\n')
        self.assert_check(self.run_check(), 0, "dev= test=\n")
        config.write_text("[profile.dev]\ndebug = true\n")
        self.assert_check(self.run_check(), 0, "dev= test=\n")
        (self.root / "Cargo.toml").write_text('[profile.test]\ndebug = "full"\n')
        self.assert_check(self.run_check(), 0, f"check cwd={self.root}", "dev= test=\n")

    def test_caller_inputs_take_fallback(self):
        self.assert_check(self.run_check(), 0, "cold")
        input_path = self.root / "input"
        input_path.write_text("fail\n")
        self.assert_check(self.run_check(), 37, f"ordinary check in {self.root}", "assertion failed")
        self.git("add", "input")
        self.assert_check(self.run_check(), 37, "staged, unstaged or untracked caller changes")
        self.git("restore", "--source=HEAD", "--staged", "--worktree", "input")
        (self.root / "extra").touch()
        self.assert_check(self.run_check(), 0, "staged, unstaged or untracked caller changes")
        (self.root / "extra").unlink()
        (self.root / "local.cfg").touch()
        self.assert_check(self.run_check(), 0, "checkout-local ignored path local.cfg")
        (self.root / "local.cfg").unlink()
        self.git("update-index", "--assume-unchanged", "input")
        input_path.write_text("fail\n")
        self.assert_check(self.run_check(), 37, "index contains sparse, assumed-unchanged or submodule paths")
        self.git("update-index", "--no-assume-unchanged", "input")
        input_path.write_text("pass\n")
        self.assert_check(self.run_check(), 0, "warm", f"check cwd={self.checkout}")
        self.assert_check(self.run_check(THRUM_MERGE_CACHE="0"), 0, "disabled", f"check cwd={self.root}")
        self.check_legacy_water_cutover()

    def check_legacy_water_cutover(self):
        ignores = self.root / ".gitignore"
        ignores.write_text(ignores.read_text() + "**/target/\n")
        self.git("commit", "--quiet", "-am", "Ignore generated package targets")
        candidate = self.git("rev-parse", "HEAD")
        proof = {}
        for route in ("builder", "_MERGE-BATCH"):
            caller = self.root.parent / route
            self.git("worktree", "add", "--quiet", "--detach", str(caller), candidate)
            legacy = caller / verify.LEGACY_WATER_TARGET
            rivers = legacy / "scenes/water-scene/rivers"
            rivers.mkdir(parents=True)
            products = {name: b"THRUMRIV\x03\x00\x00\x00" + bytes.fromhex(Path(name).stem) + b"fixture"
                        for name in verify.LEGACY_RIVER_PRODUCTS}
            fingerprints = {name: (len(data), hashlib.sha256(data).hexdigest())
                            for name, data in products.items()}
            for name, payload in products.items():
                (rivers / name).write_bytes(payload)

            def contents(directory):
                return {path.relative_to(directory): path.read_bytes()
                        for path in directory.rglob("*") if path.is_file()}

            extra = legacy / "local-input"
            extra.write_bytes(b"caller input")
            before = contents(legacy)
            ordinary = subprocess.run(["./dev", "check"], cwd=caller, env=self.env,
                                      capture_output=True, text=True, timeout=FIXTURE_TIMEOUT)
            self.assert_check(ordinary, 38, "caller-local water input failed")
            local = self.run_check(root=caller, river_products=fingerprints)
            self.assert_check(local, ordinary.returncode,
                              f"ordinary check in {caller}", f"ignored path {verify.LEGACY_WATER_TARGET}",
                              "caller-local water input failed")
            self.assertEqual(before, contents(legacy))
            local_files = {str(path): payload.hex() for path, payload in before.items()}
            extra.unlink()
            one_product = rivers / next(reversed(products))
            intact = one_product.read_bytes()
            for invalid in (intact[:45], intact[:-1] + b"?", intact + b"?"):
                one_product.write_bytes(invalid)
                before = contents(legacy)
                local_invalid = self.run_check(root=caller, river_products=fingerprints)
                self.assert_check(local_invalid, 0, f"ordinary check in {caller}",
                                  f"ignored path {verify.LEGACY_WATER_TARGET}")
                self.assertEqual(before, contents(legacy))
                self.assertEqual([], list((caller / "target").glob("legacy-water-test-*")))
            one_product.write_bytes(intact)
            before = contents(legacy)
            detached = self.run_check(root=caller, river_products=fingerprints)
            self.assert_check(detached, 0, "relocated verified legacy water test products",
                              f"warm candidate={candidate}", f"check cwd={self.checkout}")
            self.assertFalse(legacy.exists())
            relocated, = (caller / "target").glob("legacy-water-test-*/target")
            self.assertEqual(before, contents(relocated))
            self.assert_check(self.run_check(root=caller), 0, f"warm candidate={candidate}")
            proof[route] = {
                "ordinary": {"exit": ordinary.returncode, "stdout": ordinary.stdout},
                "configured_local": {"exit": local.returncode, "stdout": local.stdout},
                "additional_file_tree_unchanged": local_files,
                "detached": {"exit": detached.returncode, "stdout": detached.stdout},
                "relocated_paths": sorted(str(path) for path in contents(relocated)),
            }
        if destination := os.environ.get("WP22_ROUTE_EVIDENCE"):
            archive.write_json(Path(destination), proof)

    def test_busy_cache_and_interrupted_run(self):
        self.assert_check(self.run_check(), 0, "cold")
        artifact = self.target / "unfinished"
        artifact.touch()
        (self.cache / "incomplete").touch()
        with (self.cache / "lock").open("r+b") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            self.assert_check(self.run_check(), 0, "busy", f"check cwd={self.root}")
            self.assertTrue(artifact.is_file())
        self.assert_check(self.run_check(), 0, "reset (interrupted", "cold", f"check cwd={self.checkout}")
        self.assertFalse(artifact.exists())
        self.assertTrue((self.root / "target/artifact").is_file())

    def test_inherited_tool_configuration_takes_fallback(self):
        parent = self.root / "callers"
        parent.mkdir()
        caller = parent / "singleton"
        self.git("worktree", "add", "--quiet", "--detach", str(caller), self.base)
        self.assert_check(self.run_check(root=caller), 0, "cold", f"check cwd={self.checkout}")
        for tool, relative in (("rustfmt", "rustfmt.toml"), ("rustfmt", ".rustfmt.toml"),
                               ("Clippy", "clippy.toml"), ("Clippy", ".clippy.toml"),
                               ("Cargo", ".cargo/config.toml")):
            with self.subTest(configuration=relative):
                config = parent / relative
                config.parent.mkdir(exist_ok=True)
                config.touch()
                self.assert_check(self.run_check(root=caller), 0, f"inherited {tool} configuration",
                                  f"check cwd={caller}")
                config.unlink()
        self.assert_check(self.run_check(root=caller), 0, "warm", f"check cwd={self.checkout}")

    def test_offline_transport_settings_do_not_change_checkout_or_output_identity(self):
        env = {"GIT_CONFIG_COUNT": "4"}
        for n, (key, value) in enumerate((
            ("credential.https://example.invalid.helper", ""),
            ("credential.https://example.invalid.useHttpPath", "true"),
            ("http.https://example.invalid.proactiveAuth", "none"),
            ("http.https://example.invalid.followRedirects", "false"),
        )):
            env[f"GIT_CONFIG_KEY_{n}"] = key
            env[f"GIT_CONFIG_VALUE_{n}"] = value
        self.assert_check(self.run_check(), 0, "cold")
        self.assert_check(self.run_check(**env), 0, "warm", f"check cwd={self.checkout}")
        verify.check_environment(self.root, {"GIT_CONFIG_COUNT": "0"})
        for key in ("core.hooksPath", "core.worktree", "include.path", "filter.x.clean",
                    "url.https://example.invalid.insteadOf", "http.cookieFile", "credential.unrecognised"):
            with self.subTest(key=key), self.assertRaisesRegex(verify.Unavailable, "GIT_CONFIG_COUNT"):
                verify.check_environment(self.root, env | {"GIT_CONFIG_KEY_3": key})
        for override in ({"GIT_CONFIG_COUNT": "invalid"}, {"GIT_CONFIG_COUNT": "5"},
                         {"GIT_CONFIG_COUNT": "-1"}, {"GIT_INDEX_FILE": "other"},
                         {"CARGO_TARGET_DIR": "other"}):
            with self.subTest(override=override), self.assertRaises(verify.Unavailable):
                verify.check_environment(self.root, env | override)

    def test_override_diagnostic_names_the_settings_and_never_their_values(self):
        env = {"GIT_INDEX_FILE": "private/index", "CARGO_TARGET_DIR": "private/output"}
        with self.assertRaises(verify.Unavailable) as refused:
            verify.check_environment(self.root, env)
        self.assertIn("GIT_INDEX_FILE", str(refused.exception))
        self.assertIn("CARGO_TARGET_DIR", str(refused.exception))
        self.assertNotIn("private", str(refused.exception))

    def test_checkout_dependent_tools_take_fallback(self):
        self.assert_check(self.run_check(), 0, "cold")
        overrides = {
            "CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER": "./tmp/linker",
            "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_LINKER": "./tmp/wasm-linker",
            "CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER": "/usr/bin/env ./tmp/runner",
            "CARGO_BUILD_RUSTC_WRAPPER": "./tmp/rustc",
            "RUSTFMT": "./tmp/rustfmt",
        }
        for key, value in overrides.items():
            with self.subTest(override=key):
                self.assert_check(self.run_check(**{key: value}), 0, key, f"check cwd={self.root}")
        self.assert_check(self.run_check(CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER="/usr/bin/cc"),
                          0, "warm", f"check cwd={self.checkout}")

    def test_compiler_flags_are_preserved_on_fallback(self):
        self.assert_check(self.run_check(), 0, "cold", "check RUSTFLAGS=\n")
        flags = "-Cdebuginfo=1"
        self.assert_check(self.run_check(RUSTFLAGS=flags), 0, "explicit Cargo or compiler input override RUSTFLAGS",
                          f"check cwd={self.root}", f"check RUSTFLAGS={flags}\n")
        self.assert_check(self.run_check(), 0, "warm", f"check cwd={self.checkout}")

    def test_tracked_configurations_can_reference_caller_files(self):
        caller = self.root / "singleton"
        self.git("worktree", "add", "--quiet", "--detach", str(caller), self.base)
        self.assert_check(self.run_check(root=caller), 0, "cold")
        (caller / "target").mkdir()
        (caller / "target/local.cfg").touch()
        (caller / "rustfmt.toml").symlink_to("target/local.cfg")
        self.git("add", "rustfmt.toml", root=caller)
        self.git("commit", "--quiet", "-m", "Use an external formatter config", root=caller)
        self.assert_check(self.run_check(root=caller), 0, "configuration symlink rustfmt.toml",
                          f"check cwd={caller}")
        self.git("checkout", "--quiet", "--detach", self.base, root=caller)
        config = caller / ".cargo/config.toml"
        config.parent.mkdir()
        config.write_text('[target.aarch64-apple-darwin]\nlinker = "./target/local.cfg"\n')
        self.git("add", ".cargo", root=caller)
        self.git("commit", "--quiet", "-m", "Select a checkout-local tool", root=caller)
        self.assert_check(self.run_check(root=caller), 0, "checkout-local Cargo tool or build configuration",
                          f"check cwd={caller}")

    def test_same_git_blob_with_different_working_bytes_takes_fallback(self):
        (self.root / ".gitattributes").write_text("input text eol=lf\n")
        self.git("add", ".gitattributes")
        self.git("commit", "-qm", "Pin normalized input")
        self.assert_check(self.run_check(), 0, "cold", f"check cwd={self.checkout}")
        (self.root / "input").write_bytes(b"pass\r\n")
        self.git("add", "input")
        self.assertEqual(self.git("status", "--porcelain"), "")
        self.assert_check(self.run_check(), 0, "caller and cache working bytes differ",
                          f"check cwd={self.root}")

    def start_retained(self, root, label, **overrides):
        gate = self.root.parent / label
        gate.mkdir()
        env = self.env | overrides | {
            "FIXTURE_READY": str(gate / "ready"), "FIXTURE_RELEASE": str(gate / "release"),
        }
        inner = ("import sys; sys.path.insert(0, sys.argv[1]); import merge_verify as v;"
                 " v.FREE_FLOOR = v.BUILD_HEADROOM = 0;"
                 " v.check_cargo_layout = lambda root: None; sys.exit(v.check())")
        outer = ("import sys; sys.path.insert(0, sys.argv[1]); import merge_verify as v;"
                 " v.merge_check_archive.spawn_collector = lambda *_: None;"
                 " sys.exit(v.main([sys.executable, '-c', sys.argv[2], sys.argv[1]]))")
        # Gates make this an overlapping run rather than a timing-sensitive replay.
        child = subprocess.Popen([sys.executable, "-c", outer, str(Path(verify.__file__).parent), inner],
                                 cwd=root, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                 env=env, start_new_session=True)

        def cleanup():
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGKILL)
            child.communicate()

        self.addCleanup(cleanup)
        deadline = time.monotonic() + FIXTURE_TIMEOUT
        while not (gate / "ready").is_file() and child.poll() is None and time.monotonic() < deadline:
            time.sleep(0.02)
        if not (gate / "ready").is_file():
            self.fail(f"{label} did not reach its gate")
        return child, gate / "release"

    def test_retained_invocations(self):
        """Replay the WATERS same-key overlap and replace the memo after reuse."""
        common = self.root / ".git"
        saved = archive.archive_path(common)
        state = common / "orchestrate"
        checks = state / "checks"
        checks.mkdir(parents=True)
        one, two = (self.root.parent / name for name in ("one", "two"))
        for tree in (one, two):
            self.git("worktree", "add", "--quiet", "--detach", str(tree), self.base)
        (self.root / "input").write_text("fail\n")
        key = archive.checkout_key(self.root, self.base)
        memo_path = checks / f"{key[:24]}-{archive.digest(archive.COMMAND)[:16]}.json"

        def finish(child, release, wall, expected, *, interrupt=False, end_floor=0, checkout_key=key,
                   started_s=None):
            if interrupt:
                os.killpg(child.pid, signal.SIGTERM)
            else:
                release.touch()
            stdout, stderr = child.communicate(timeout=FIXTURE_TIMEOUT)
            self.assertEqual(child.returncode, expected, stderr)
            invocation = archive.MARKER_PATTERN.search(stdout)[1]
            ended = max(time.time(), end_floor)
            if started_s is None:
                started_s = round(ended - wall, 1)
            else:
                wall = ended - started_s
            log_key = "changed" if expected == 37 else checkout_key[:24]
            stem = f"{log_key}-{archive.digest(archive.COMMAND)[:16]}-{child.pid}-{int(ended * 1e9)}"
            run = {"command": archive.COMMAND, "started_s": started_s,
                   "seconds": wall, "exit": expected, "lock": None, "role": "build"}
            for field, value in (("stdout", stdout), ("stderr", stderr)):
                path = checks / f"{stem}.{field}"
                path.write_text(value)
                run[field] = str(path)
            with (state / "check-runs.jsonl").open("a") as ledger:
                ledger.write(json.dumps(run) + "\n")
            return invocation, run, ended

        def memo(run, stamp):
            payload = {field: run[field] for field in ("command", "stdout", "stderr", "exit")}
            payload["at"] = stamp
            memo_path.write_text(json.dumps(payload))
            os.utime(memo_path, (stamp, stamp))

        first, release_a = self.start_retained(one, "first")
        second, release_b = self.start_retained(two, "second")
        a, row_a, end_a = finish(first, release_a, 377.7, 0)
        memo(row_a, end_a + 0.01)
        watcher = archive.Collector(common, saved)
        watcher.poll(end_a + 0.02)
        # This interruption can take longer than a synthetic duration under builder load.
        started = time.time()
        interrupted, never_release = self.start_retained(one, "interrupted", THRUM_MERGE_CACHE="0")
        stuck, interrupted_row, _ = finish(interrupted, never_release, None, 143, interrupt=True,
                                           started_s=started)
        self.assertEqual(archive.read_json(saved / a / "record.json")["state"], "complete")

        b, row_b, end_b = finish(second, release_b, 294.3, 0, end_floor=end_a + 0.25)
        self.assertLess(row_b["started_s"], end_a)
        self.assertLess(archive.read_json(saved / b / "record.json")["started_s"], end_a)
        (two / "input").write_text("script-only\n")
        self.git("commit", "--quiet", "-am", "script-only push", root=two)
        script_tip = self.git("rev-parse", "HEAD", root=two)
        script_key = archive.checkout_key(two, script_tip)
        script_only, release_script = self.start_retained(two, "script-only")
        _, _, end_script = finish(script_only, release_script, 35, 0, checkout_key=script_key)
        self.git("commit", "--quiet", "--allow-empty", "-m", "restore the verified tree", root=one)
        reused_tip = self.git("rev-parse", "HEAD", root=one)
        tick = int(end_script) + 2
        pushed = tick + 0.2
        lock = {"asked_s": tick - 1, "got_s": tick - 0.3, "released_s": tick + 0.3}
        later_lock = {"asked_s": tick, "got_s": tick + 0.8, "released_s": tick + 2}
        # At the reused push both timed rows exist but A's memo is still current.
        reflog = common / "logs" / archive.MAIN
        reflog.parent.mkdir(parents=True, exist_ok=True)
        reflog.write_text(f"{self.base} {self.base} Merge <merge@example.invalid> {int(pushed)} +0000\tupdate by push\n")
        os.utime(reflog, (pushed, pushed))
        watcher.poll(pushed + 0.01)
        memo(row_b, tick + 0.5)
        watcher.poll(tick + 1.1)
        failure, release_fail = self.start_retained(self.root, "failure")
        failed, failed_row, end_fail = finish(failure, release_fail, 48, 37)
        watcher.poll(max(end_fail + 0.1, tick + 1.1))

        # Restart with only the retained timed rows and the original logs. Even
        # an old, previously missed binding must survive the upcoming rotation.
        (saved / b / "ledger.json").unlink()
        (state / "check-runs.jsonl").unlink()
        archive.Collector(common, saved).poll(max(end_fail, tick) + 121)
        self.assertEqual(row_b, archive.read_json(saved / b / "ledger.json")["row"])

        for field in ("stdout", "stderr"):
            for path in checks.glob(f"*.{field}"):
                path.unlink()
        for tree in (one, two):
            self.git("worktree", "remove", "--force", str(tree))
        timed = archive.read_json(saved / "timed.json")
        self.assertEqual(5, len(timed))
        versions = {p.stem: archive.read_json(p) for p in (saved / "memos").glob("*.json")}
        self.assertEqual({row_a["stdout"], row_b["stdout"]}, {v["memo"]["stdout"] for v in versions.values()})
        bindings = {run["stdout"]: i for i, run in ((a, row_a), (b, row_b), (failed, failed_row))}
        inferred = []
        for pushed_s, locks in ((end_a + 0.05, []), (pushed, [lock])):
            push = {"checkout_key": key, "pushed_s": int(pushed_s), "reflog_write_s": pushed_s}
            inferred.append(resolve(push, timed, bindings, versions.values(), locks, saved, archive.COMMAND))
        self.assertTrue(all("record" in found for found in inferred), inferred)
        self.assertEqual([377.7, 377.7], [found["seconds"] for found in inferred])
        self.assertEqual({a}, {found["record"]["id"] for found in inferred})
        self.assertEqual("retained memo spanning verification", inferred[1]["binding"])
        missing = resolve(push, timed, bindings, [versions[archive.digest(row_b["stdout"])]],
                          [lock], saved, archive.COMMAND)
        self.assertTrue(missing["disposition"].startswith("gap:"))
        self.assertNotIn("seconds", missing)
        self.assertEqual([377.7, 294.3], [row["seconds"] for row in missing["pre_push_successes"]])

        # Reproduce the push-to-ledger join through the public reader, including
        # a distinct intermediate push and a return to the original tree key.
        window_dir = self.root.parent / "window"
        window_dir.mkdir()
        activation_commit = archive.digest("activation")
        activated = int(row_a["started_s"]) - 1
        archive.write_json(window_dir / "activation.json",
                           {"commit": activation_commit, "pushed_s": activated, "command": archive.COMMAND})
        pushes = [
            {"previous": archive.digest("previous"), "commit": activation_commit,
             "pushed_s": activated, "reflog_write_s": activated + 0.2,
             "checkout_key": script_key, "previous_key": archive.digest("introduction")},
            {"previous": activation_commit, "commit": self.base,
             "pushed_s": int(end_a + 0.05), "reflog_write_s": end_a + 0.05,
             "checkout_key": key, "previous_key": script_key},
            {"previous": self.base, "commit": script_tip,
             "pushed_s": int(end_script + 0.05), "reflog_write_s": end_script + 0.05,
             "checkout_key": script_key, "previous_key": key},
            {"previous": script_tip, "commit": reused_tip,
             "pushed_s": tick, "reflog_write_s": pushed,
             "checkout_key": key, "previous_key": script_key},
        ]
        for push in pushes:
            push["command"] = archive.COMMAND
        archive.write_json(saved / "pushes.json", pushes)
        archive.write_json(saved / "locks.json", [lock, later_lock])

        def public_window():
            reader = Path(__file__).with_name("verify_merge_window.py")
            check = subprocess.run([sys.executable, str(reader), str(window_dir), "--archive", str(saved)],
                                   capture_output=True, text=True, timeout=FIXTURE_TIMEOUT)
            self.assertEqual(1, check.returncode, check.stderr)
            return json.loads(check.stdout)

        overlap_window = public_window()
        original, script_push, reuse = overlap_window["pushes"]
        self.assertEqual(1, overlap_window["count"])
        self.assertEqual([], overlap_window["gaps"])
        self.assertEqual("no Rust test binary", script_push["disposition"])
        self.assertEqual("same timed invocation already counted", reuse["disposition"])
        self.assertEqual([377.7, 377.7], [original["seconds"], reuse["seconds"]])

        memo_a = saved / "memos" / f"{archive.digest(row_a['stdout'])}.json"
        memo_a.unlink()
        # A second lock begins in the same second after the second memo was
        # written. The coarse push cannot be attributed to that later lock.
        coarse_pushes = [*pushes[:-1], {**pushes[-1], "reflog_write_s": None}]
        archive.write_json(saved / "pushes.json", coarse_pushes)
        coarse_window = public_window()
        self.assertEqual([reused_tip], [gap["commit"] for gap in coarse_window["gaps"]])
        self.assertNotIn("seconds", coarse_window["pushes"][-1])

        archive.write_json(saved / "pushes.json", pushes)
        unknown = {key: value for key, value in row_b.items() if key not in ("stdout", "stderr")}
        archive.write_json(saved / "timed.json", [unknown if row == row_b else row for row in timed])
        pathless_window = public_window()
        self.assertEqual([script_tip, reused_tip], [gap["commit"] for gap in pathless_window["gaps"]])
        self.assertNotIn("seconds", pathless_window["pushes"][-1])

        # A ledger append can fail after the archive is complete and still
        # leave orchestrate with a memo. Neither timed copy survives here.
        binding_a = saved / a / "ledger.json"
        binding_a.unlink()
        archive.write_json(saved / "timed.json", [row for row in timed if row != row_a])
        untimed_window = public_window()
        reuse_without_timing = untimed_window["pushes"][-1]
        self.assertEqual(reused_tip, reuse_without_timing["commit"])
        self.assertTrue(reuse_without_timing["disposition"].startswith("gap:"))
        self.assertNotIn("seconds", reuse_without_timing)
        self.assertEqual([a], reuse_without_timing["untimed_successes"])
        self.assertEqual([row_b], reuse_without_timing["pre_push_successes"])
        archive.write_json(binding_a, {"id": a, "row": row_a})
        archive.write_json(memo_a, versions[memo_a.stem])
        binding_b = saved / b / "ledger.json"
        binding_b.unlink()
        archive.write_json(saved / "timed.json", [row for row in timed if row != row_b])
        identified_window = public_window()
        self.assertEqual([], identified_window["gaps"])
        self.assertEqual(1, identified_window["count"])
        self.assertEqual(377.7, identified_window["pushes"][-1]["seconds"])
        archive.write_json(binding_b, {"id": b, "row": row_b})
        archive.write_json(saved / "timed.json", timed)
        for invocation, row, cache in ((a, row_a, "cold"), (b, row_b, "busy"),
                                       (failed, failed_row, "caller changes")):
            retained = invocation_record(saved, invocation, row)
            self.assertIn(cache, "\n".join(retained["cache"]))
            self.assertEqual("the test binaries of 1 packages", retained["selection"])
            self.assertEqual({"tests": 2.0}, retained["step_seconds"])
            self.assertEqual(row["exit"], retained["exit"])
            self.assertIn("fixture stderr", archive.read_stream(saved / invocation, "stderr"))
        partial = saved / f".{stuck}.partial"
        self.assertEqual("incomplete", archive.read_json(partial / "record.json")["state"])
        self.assertEqual(interrupted_row, archive.read_json(partial / "ledger.json")["row"])
        self.assertFalse((saved / stuck).exists())

        if destination := os.environ.get("WP18_REPLAY_EVIDENCE"):
            destination = Path(destination)
            destination.mkdir(parents=True, exist_ok=True)
            shutil.copytree(saved, destination / "archive", dirs_exist_ok=True)
            shutil.copyfile(window_dir / "activation.json", destination / "activation.json")
            archive.write_json(destination / "attribution.json",
                               {"original": inferred[0], "memo_reuse": inferred[1],
                                "window": overlap_window, "without_binding": missing,
                                "coarse_push_without_binding": coarse_window, "pathless_success": pathless_window,
                                "missing_timed_row": untimed_window,
                                "untimed_competitor_with_spanning_memo": identified_window,
                                "overlapping_success": b, "failed_fallback": failed, "interrupted": stuck})

    def test_recording_failure_preserves_check_exit(self):
        runner = ("import sys; sys.path.insert(0, sys.argv[1]); import merge_check_archive as a;"
                  " from pathlib import Path; a.archive_path = lambda _: Path('input');"
                  " sys.exit(a.run([sys.executable, '-c', 'import sys; sys.exit(37)']))")
        result = subprocess.run([sys.executable, "-c", runner, str(Path(verify.__file__).parent)],
                                cwd=self.root, text=True, capture_output=True, env=self.env, timeout=FIXTURE_TIMEOUT)
        self.assertEqual(37, result.returncode)
        self.assertIn("merge verification archive: recording error:", result.stderr)

    def test_collector_prunes_and_observes_memo_after_launching_worktree_removal(self):
        common = self.root / ".git"
        saved = archive.archive_path(common)
        saved.mkdir(parents=True)
        (saved / "active").touch()
        scripts = self.root / "scripts"
        scripts.mkdir()
        for name in ("merge_check_archive.py", "verify_merge_window.py"):
            shutil.copy2(Path(archive.__file__).with_name(name), scripts / name)
        self.git("add", "scripts")
        self.git("commit", "--quiet", "-m", "Collector fixture")
        checkout = self.root.parent / "collector-checkout"
        self.git("worktree", "add", "--quiet", "--detach", str(checkout), "HEAD")

        # Run the shipped entry point. Mark each completed poll and advance
        # the hourly prune clock only after the worktree has been removed.
        runner = """
import runpy, sys, time
from pathlib import Path

script, common = map(Path, sys.argv[1:])
sys.path.insert(0, str(script.parent))
wall, sleep = time.time, time.sleep
time.time = lambda: wall() + (3601 if (common / "advance").exists() else 0)
def tick(seconds):
    (common / "polled").touch()
    sleep(seconds)
time.sleep = tick
sys.argv = [str(script), "collect", str(common)]
runpy.run_path(str(script), run_name="__main__")
"""
        script = checkout / "scripts/merge_check_archive.py"
        with subprocess.Popen([sys.executable, "-B", "-c", runner, str(script), str(common)],
                              cwd=common, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as child:
            def wait_for(condition, step):
                deadline = time.monotonic() + FIXTURE_TIMEOUT
                while not condition() and child.poll() is None and time.monotonic() < deadline:
                    time.sleep(0.03)
                detail = child.communicate()[1] if child.poll() is not None else ""
                self.assertTrue(condition(), f"{step} failed: {detail}")
                self.assertIsNone(child.poll(), detail)

            try:
                wait_for((common / "polled").exists, "initial unpinned poll")
                self.git("worktree", "remove", str(checkout))
                self.assertFalse(checkout.exists())
                window_dir = archive.activation_window(saved)
                make_complete(window_dir)
                for item in (window_dir / "archive").iterdir():
                    item.rename(saved / item.name)
                expired = saved / ("e" * 32)
                expired.mkdir()
                archive.write_json(expired / "record.json", {
                    "id": expired.name, "state": "complete", "exit": 37, "checkout_key": None,
                    "started_s": time.time() - archive.ROUTINE_AGE,
                })
                (common / "advance").touch()
                wait_for(lambda: not expired.exists(), "first pinned prune")

                checks = common / "orchestrate/checks"
                checks.mkdir()
                key, command_key = "a" * 24, archive.digest(archive.COMMAND)[:16]
                ended = time.time() + 3601
                stem = f"{key}-{command_key}-42-{round(ended * 1e9)}"
                row = {"command": archive.COMMAND, "exit": 0, "started_s": ended - 2, "seconds": 2,
                       **{field: str(checks / f"{stem}.{field}") for field in ("stdout", "stderr")}}
                archive.write_json(checks / f"{key}-{command_key}.json", row)
                (common / "orchestrate/check-runs.jsonl").write_text(json.dumps(row) + "\n")
                observed = saved / "memos" / f"{archive.digest(row['stdout'])}.json"
                wait_for(observed.exists, "new memo observation")
                self.assertEqual(row, archive.read_json(observed)["memo"])
            finally:
                if child.poll() is None:
                    child.terminate()
                child.communicate(timeout=FIXTURE_TIMEOUT)

    def test_trim_verifies_recovery_when_a_test_shares_a_hard_link(self):
        deps = self.target / "debug/deps"
        deps.mkdir(parents=True)
        older, middle, newer = (deps / name for name in ("older", "middle", "newer"))
        for timestamp, path in enumerate((older, middle, newer), start=1):
            path.write_bytes(bytes([timestamp]) * (512 * 1024))
            path.chmod(0o755)
            os.utime(path, (timestamp, timestamp))
        retained_link = self.target / "debug/retained-link"
        os.link(older, retained_link)
        before = verify.retained_bytes(self.checkout)
        cap = before - 256 * 1024
        with patch.object(verify, "CAP", cap):
            after = verify.trim(self.checkout, before)
        self.assertLessEqual(after, cap)
        self.assertEqual(after, verify.retained_bytes(self.checkout))
        self.assertFalse(older.exists())
        self.assertFalse(middle.exists())
        self.assertTrue(newer.is_file())
        self.assertTrue(retained_link.is_file())

    def test_retention_and_low_space_reclaim_only_cache_artifacts(self):
        self.assert_check(self.run_check(), 0, "cold")
        ordinary = self.root / "target"
        ordinary.mkdir()
        (ordinary / "keep").touch()
        (self.target / "oversized").write_bytes(b"full" * 4096)
        with patch.object(verify, "CAP", 0), patch.object(verify, "FREE_FLOOR", 0):
            verify.admit_space(self.cache, self.checkout)
        self.assertFalse(self.target.exists())
        self.target.mkdir()
        (self.target / "old").write_bytes(b"old")
        with patch.object(verify, "FREE_FLOOR", 10 ** 20):
            with self.assertRaisesRegex(verify.Unavailable, "low free space"):
                verify.admit_space(self.cache, self.checkout)
        self.assertFalse(self.target.exists())
        self.assertTrue((ordinary / "keep").is_file())

    def test_clean_checkout_removes_profile_controls_and_retained_bytes_counts_only_target(self):
        self.assert_check(self.run_check(), 0, "cold")
        self.assertFalse(hasattr(verify, "PROFILE_CONTROLS"))
        target_file = self.target / "retained.bin"
        target_file.write_bytes(b"t" * (256 * 1024))
        controls_target = self.checkout / "tmp/sim2d/profile-controls/fixture-a/target"
        controls_target.mkdir(parents=True)
        (controls_target / "big.bin").write_bytes(b"c" * (1024 * 1024))
        # Retained-byte accounting measures only target, ignoring tmp/sim2d/profile-controls.
        self.assertEqual(verify.build_directories(self.checkout), [self.target])
        with_controls = verify.retained_bytes(self.checkout)
        # Checkout cleanup deletes tmp/sim2d/profile-controls while keeping target.
        verify.clean_checkout(self.checkout, ())
        self.assertFalse((self.checkout / "tmp/sim2d/profile-controls").exists())
        self.assertTrue(target_file.is_file())
        self.assertEqual(verify.retained_bytes(self.checkout), with_controls)


if __name__ == "__main__":
    unittest.main()
