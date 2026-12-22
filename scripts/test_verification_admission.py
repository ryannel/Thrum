"""Broad checks share capacity without changing their command or accepting stale work."""

import fcntl
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import tempfile
import time
import unittest
import uuid

import verification_admission as admission

FIXTURE_WAIT_SECONDS = 60


class Admission(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.events = self.root.parent / (self.root.name + "-events")
        self.addCleanup(lambda: self.events.unlink(missing_ok=True))
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.name", "fixture")
        self.git("config", "user.email", "fixture@example.invalid")
        self.env = {k: v for k, v in os.environ.items()
                    if not k.startswith(("THRUM_", "ORCHESTRATE_"))}
        self.env.update(EVENTS=str(self.events), THRUM_MERGE_VERIFY="1")
        self.script = Path(admission.__file__).resolve()

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.root, stderr=subprocess.PIPE)

    def program(self, body=None):
        body = body or "event('begin'); time.sleep(.2); event('end')"
        dev = self.root / "dev"
        if not dev.is_symlink():
            dev.unlink(missing_ok=True)
            dev.symlink_to(Path(__file__).with_name("child_fixture_exec.sh").resolve())
        (self.root / "dev.body").write_text(f'''#!{sys.executable}
import json, os, time
from pathlib import Path
def event(kind):
 with Path(os.environ['EVENTS']).open('a') as f:
  f.write(json.dumps([kind, time.monotonic(), os.getpid(), os.getcwd()])+'\\n')
def wait_for_holder():
 if 'HOLDER' in os.environ:
  while not Path(os.environ['HOLDER']).exists():
   time.sleep(.01)
{body}
''')
        self.git("add", "dev", "dev.body")
        self.git("commit", "-qm", "fixture")
        self.git("update-ref", "refs/remotes/origin/main", "HEAD")

    def launch(self, *, root=None, **overrides):
        status = self.root.parent / f"{self.root.name}-{uuid.uuid4().hex}-status"
        environment = self.env | overrides | {"ORCHESTRATE_CHECK_STATUS": str(status),
                                               "ORCHESTRATE_CHECK_TOKEN": "fixture"}
        process = subprocess.Popen([sys.executable, str(self.script), "check"],
                                   cwd=root or self.root, env=environment,
                                   stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                   start_new_session=True)
        process.status_path = status
        self.addCleanup(lambda: status.unlink(missing_ok=True))
        def cleanup():
            if process.poll() is None:
                # The driver can be waiting on a fixture child that is itself
                # waiting on a gate. Kill the owned group so it cannot keep
                # the inherited pipes open after the driver dies.
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
            process.communicate(timeout=FIXTURE_WAIT_SECONDS)
        self.addCleanup(cleanup)
        return process

    def wait(self, predicate):
        # This is a harness watchdog for process and Git startup on the loaded
        # check host, not a limit on the behavior being asserted.
        until = time.monotonic() + FIXTURE_WAIT_SECONDS
        while not predicate():
            self.assertLess(time.monotonic(), until)
            time.sleep(.01)

    def wait_for_snapshot(self, process):
        self.wait(lambda: process.status_path.exists())
        self.assertEqual(json.loads(process.status_path.read_text())["phase"], "waiting")

    def rows(self):
        return [json.loads(line) for line in self.events.read_text().splitlines()] if self.events.exists() else []

    def test_two_broad_checks_execute_in_arrival_order_without_overlap(self):
        first, second, gate = self.gated_pair("event('begin'); wait_for_holder(); event('end')")
        gate.touch()
        for process in (first, second):
            out, err = process.communicate(timeout=FIXTURE_WAIT_SECONDS)
            self.assertEqual(process.returncode, 0, (out, err))
        self.assertEqual([row[0] for row in self.rows()], ["begin", "end", "begin", "end"])
        ledger = self.root / ".git/orchestrate/verification-admission.jsonl"
        rows = [json.loads(line) for line in ledger.read_text().splitlines()]
        self.assertGreater(rows[1]["waiting_s"], 0)
        self.assertGreaterEqual(rows[1]["elapsed_s"], rows[1]["waiting_s"] + rows[1]["execution_s"])
        self.assertTrue(all(row["command"] == "THRUM_MERGE_VERIFY=1 ./dev check" for row in rows))

    def test_changed_checkout_while_waiting_is_unjudged(self):
        first, second, gate = self.gated_pair("event('begin'); wait_for_holder(); event('end')")
        (self.root / "new-input").write_text("changed")
        gate.touch()
        first.communicate(timeout=FIXTURE_WAIT_SECONDS)
        out, err = second.communicate(timeout=FIXTURE_WAIT_SECONDS)
        self.assertEqual(second.returncode, 75, (out, err))
        self.assertEqual([row[0] for row in self.rows()], ["begin", "end"])

    def test_nested_entry_validates_the_inherited_lease(self):
        self.program(f'''import subprocess, sys
assert subprocess.call([sys.executable, {str(self.script)!r}, '--owns'],
 pass_fds=(int(os.environ['THRUM_VERIFICATION_FD']),)) == 0
event('nested')''')
        process = self.launch()
        out, err = process.communicate(timeout=FIXTURE_WAIT_SECONDS)
        self.assertEqual(process.returncode, 0, (out, err))
        self.assertEqual(self.rows()[0][0], "nested")

    def test_published_ticket_is_already_leased(self):
        folder = self.root / "tickets"
        folder.mkdir()
        path = folder / "one.ticket"
        with admission.create_ticket(folder, path):
            self.assertEqual(admission.live_tickets(folder), [path])
        self.assertEqual(admission.live_tickets(folder), [])

    def gated_pair(self, program):
        self.program(program)
        gate = self.root.parent / (self.root.name + "-release")
        self.addCleanup(lambda: gate.unlink(missing_ok=True))
        first = self.launch(HOLDER=str(gate))
        self.wait(lambda: self.rows())
        second = self.launch()
        self.wait_for_snapshot(second)
        return first, second, gate

    def test_independent_worktrees_have_independent_admission(self):
        self.program("event('begin'); wait_for_holder(); event('end')")
        with tempfile.TemporaryDirectory() as scratch:
            other = Path(scratch) / "other"
            gate = Path(scratch) / "release"
            self.git("worktree", "add", "--detach", str(other), "HEAD")
            first = self.launch(HOLDER=str(gate))
            self.wait(lambda: self.rows())
            second = self.launch(root=other)
            self.assertEqual(second.communicate(timeout=FIXTURE_WAIT_SECONDS), (b"", b""))
            self.assertEqual(second.returncode, 0)
            self.assertIsNone(first.poll())
            gate.touch()
            first.communicate(timeout=FIXTURE_WAIT_SECONDS)
        self.assertEqual(first.returncode, 0)
        self.assertEqual([row[0] for row in self.rows()], ["begin", "begin", "end", "end"])

    def test_queued_ignored_inputs_distinguish_changed_unchanged_unreadable(self):
        for mode, expected in (("changed", 75), ("unchanged", 37), ("unreadable", 75)):
            with self.subTest(mode=mode):
                self.events.unlink(missing_ok=True)
                config = self.root / "local.cfg"
                config.unlink(missing_ok=True)
                (self.root / ".gitignore").write_text("/local.cfg\n")
                # Every subcase uses the same revision and ignored path.
                if mode == "changed":
                    self.git("add", ".gitignore")
                    body = """event('begin')
wait_for_holder()
if 'HOLDER' not in os.environ and Path('local.cfg').read_text() == 'fail':
 raise SystemExit(37)
"""
                    self.program(body)
                config.write_text("fail")
                gate = self.root.parent / (self.root.name + "-release-" + mode)
                self.addCleanup(lambda gate=gate: gate.unlink(missing_ok=True))
                first = self.launch(HOLDER=str(gate))
                self.wait(lambda: self.rows())
                second = self.launch()
                self.wait_for_snapshot(second)
                head = self.git("rev-parse", "HEAD")
                ignored = self.git("ls-files", "--others", "--ignored", "--exclude-standard")
                if mode == "changed":
                    config.write_text("pass")
                elif mode == "unreadable":
                    config.unlink()
                    config.symlink_to("missing-config")
                self.assertEqual(self.git("rev-parse", "HEAD"), head)
                self.assertEqual(self.git("ls-files", "--others", "--ignored", "--exclude-standard"), ignored)
                gate.touch()
                first.communicate(timeout=FIXTURE_WAIT_SECONDS)
                out, err = second.communicate(timeout=FIXTURE_WAIT_SECONDS)
                self.assertEqual(first.returncode, 0)
                self.assertEqual(second.returncode, expected, (out, err))
                queued = self.rows()[1:]
                self.assertEqual(len(queued), int(mode == "unchanged"))
                if queued:
                    self.assertEqual(Path(queued[0][3]).resolve(), self.root.resolve())
                if mode == "changed":
                    self.assertIn(b"checkout changed", err)
                elif mode == "unreadable":
                    self.assertIn(b"cannot revalidate", err)
                print(f"queued ignored input {mode}: HEAD={head.decode().strip()} "
                      f"path={ignored.decode().strip()} exit={expected} child starts={queued} "
                      f"stderr={err.decode().strip()}", flush=True)

    def assert_queued_change(self, path, edited, *, stage=False, expected=75, **overrides):
        # A separate holder lets the test alter exactly one input after the
        # request fingerprint, without relying on process-start timing.
        slot = admission.queue_folder(self.root) / "slot.lock"
        slot.parent.mkdir(parents=True, exist_ok=True)
        with slot.open("a") as holder:
            fcntl.flock(holder, fcntl.LOCK_EX)
            queued = self.launch(**overrides)
            self.wait_for_snapshot(queued)
            status = self.git("status", "--porcelain", "--ignored=matching")
            index = self.git("ls-files", "--stage")
            head = self.git("rev-parse", "HEAD")
            if edited is not None:
                path.write_bytes(edited)
            if stage:
                self.git("add", str(path.relative_to(self.root)))
            self.assertEqual(self.git("status", "--porcelain", "--ignored=matching"), status)
            self.assertEqual(self.git("ls-files", "--stage"), index)
            self.assertEqual(self.git("rev-parse", "HEAD"), head)
        out, err = queued.communicate(timeout=FIXTURE_WAIT_SECONDS)
        self.assertEqual(queued.returncode, expected, (out, err))
        self.assertEqual([row[0] for row in self.rows()], [] if expected == 75 else ["begin"])
        if expected != 75:
            self.assertEqual(Path(self.rows()[0][3]).resolve(), self.root.resolve())
        if expected == 75:
            self.assertIn(b"checkout changed", err)
        print(f"queued {path.relative_to(self.root)}: same HEAD, index and status, "
              f"exit={queued.returncode}, child starts={len(self.rows())}", flush=True)
        self.events.unlink(missing_ok=True)

    def test_queued_clean_paths_bind_raw_bytes_under_git_conversion(self):
        changes = (
            ("contract.md text eol=lf", b"pinned\r\n", b"pinned\n"),
            ("contract.md filter=fixture", b"pinned local\n", b"pinned\n"),
        )
        for attributes, original, edited in changes:
            with self.subTest(attributes=attributes):
                self.git("config", "filter.fixture.clean", "sed 's/ local$//'")
                (self.root / ".gitattributes").write_text(attributes + "\n")
                contract = self.root / "contract.md"
                contract.write_bytes(original)
                self.git("add", ".gitattributes", "contract.md")
                self.program("event('begin')")
                self.assertEqual(self.git("status", "--porcelain"), b"")
                self.assert_queued_change(contract, edited, stage=True)

    def test_queued_cargo_tools_and_includes_are_inputs_under_build_outputs(self):
        (self.root / ".gitignore").write_text("/target/\n/tmp/\n")
        for directory in ("target", "tmp", ".cargo"):
            (self.root / directory).mkdir()
        config = self.root / ".cargo/config.toml"
        linker = self.root / "target/local.cfg"
        runner = self.root / "tmp/run-test"
        include = self.root / "tmp/local.toml"
        config.write_text('include = ["../tmp/local.toml"]\n[target.aarch64-apple-darwin]\n'
                          'linker = "./target/local.cfg"\n')
        # Cargo's executable paths are anchored two levels up from the
        # defining file, including for files brought in via include.
        include.write_text('[target.aarch64-apple-darwin]\nrunner = ["./tmp/run-test", "arg"]\n')
        linker.write_text("fixture-linker")
        runner.write_text("fixture-runner")
        noise = self.root / "target/build-output"
        noise.touch()
        self.git("add", ".gitignore", ".cargo")
        self.program("event('begin')")
        self.assert_queued_change(linker, b"changed linker")
        self.assert_queued_change(runner, b"changed runner")
        self.assert_queued_change(include, b"# changed included config\n")
        self.assert_queued_change(runner, b"environment-selected runner",
                                  CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="./tmp/run-test arg")
        real_runner = self.root / "target/runner-contents"
        runner.rename(real_runner)
        runner.symlink_to("../target/runner-contents")
        self.assert_queued_change(real_runner, b"changed referent of a selected tool",
                                  CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="./tmp/run-test")
        self.assert_queued_change(noise, b"rewritten output does not invalidate either snapshot", expected=0)

    def test_queued_env_runner_binds_utility_not_its_arguments(self):
        (self.root / ".gitignore").write_text("/target/\n")
        (self.root / ".cargo").mkdir()
        (self.root / "target").mkdir()
        config = self.root / ".cargo/config.toml"
        config.write_text('[target.cfg_fixture]\nrunner = ["/usr/bin/env", "./target/local-runner", '
                          '"./target/unrelated-output"]\n')
        runner = self.root / "target/local-runner"
        runner.write_text("#!/bin/sh\nexit 37\n")
        runner.chmod(0o755)
        noise = self.root / "target/unrelated-output"
        noise.touch()
        self.git("add", ".gitignore", ".cargo")
        self.program("""event('begin')
import subprocess
raise SystemExit(subprocess.call(['/bin/sh', './target/local-runner']))
""")
        key = "CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER"
        self.assert_queued_change(runner, None, expected=37, **{key: "/usr/bin/env ./target/local-runner"})
        self.assert_queued_change(runner, b"#!/bin/sh\nexit 0\n",
                                  **{key: "env PATH=./target local-runner"})
        self.assert_queued_change(runner, b"#!/bin/sh\nexit 37\n")
        self.assert_queued_change(noise, b"new output", expected=37)

    def test_queued_clippy_config_binds_search_directory_and_referent(self):
        (self.root / ".gitignore").write_text("/target/\n")
        (self.root / ".cargo").mkdir()
        selected = self.root / "target/actual-config"
        (selected / "nested").mkdir(parents=True)
        alias = self.root / "target/config"
        alias.symlink_to("actual-config/nested", target_is_directory=True)
        (self.root / ".cargo/config.toml").write_text(
            '[env]\nCLIPPY_CONF_DIR = { value = "target/config", relative = true }\n')
        settings = selected / "settings"
        settings.write_text("fail")
        (selected / ".clippy.toml").symlink_to("settings")
        self.git("add", ".gitignore", ".cargo")
        self.program("""event('begin')
if Path('target/actual-config/.clippy.toml').read_text() == 'fail':
 raise SystemExit(37)
""")
        self.assert_queued_change(settings, None, expected=37, CLIPPY_CONF_DIR="./target/config")
        self.assert_queued_change(settings, b"pass", CLIPPY_CONF_DIR="./target/config")
        self.assert_queued_change(settings, b"fail")
        self.assert_queued_change(selected / "nested/clippy.toml", b"new higher-priority config")

    def test_queued_rustflags_can_select_a_linker_from_build_outputs(self):
        (self.root / ".gitignore").write_text("/target/\n")
        (self.root / "target").mkdir()
        linker = self.root / "target/linker"
        linker.write_text("fixture-linker")
        self.git("add", ".gitignore")
        self.program("event('begin')")
        self.assert_queued_change(linker, b"changed encoded-flag tool",
                                  CARGO_ENCODED_RUSTFLAGS="-C\x1flinker=./target/linker")

    def test_merge_base_moves_without_changing_caller_head(self):
        # The request sees HEAD as the base, then origin/main backs up one commit.
        self.program()
        previous = self.git("rev-parse", "HEAD").decode().strip()
        first, second, gate = self.gated_pair("event('begin'); wait_for_holder()")
        self.git("update-ref", "refs/remotes/origin/main", previous)
        gate.touch()
        first.communicate(timeout=FIXTURE_WAIT_SECONDS)
        _, err = second.communicate(timeout=FIXTURE_WAIT_SECONDS)
        self.assertEqual(second.returncode, 75, err)
        self.assertEqual(len(self.rows()), 1)

    def test_detached_descendant_retains_capacity_after_driver_dies(self):
        payload = """
event('worker-start')
while not Path(os.environ['WORKER_RELEASE']).exists(): time.sleep(.01)
event('worker-exit')
"""
        common = """import json, os, time
from pathlib import Path
def event(kind):
 with Path(os.environ['EVENTS']).open('a') as f:
  f.write(json.dumps([kind, time.monotonic(), os.getpid(), os.getcwd()]) + '\\n')
"""
        self.program(f"""import subprocess, sys
if 'WORKER_RELEASE' in os.environ:
 subprocess.Popen([sys.executable, '-c', {common + payload!r}], start_new_session=True,
  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
  pass_fds=(int(os.environ['THRUM_VERIFICATION_FD']),))
else:
 event('contender-start')""")
        release = self.root.parent / (self.root.name + "-worker-release")
        self.addCleanup(lambda: release.unlink(missing_ok=True))
        self.addCleanup(release.touch)
        first = self.launch(WORKER_RELEASE=str(release))
        self.wait(lambda: self.rows())
        first.kill()
        first.communicate(timeout=FIXTURE_WAIT_SECONDS)
        second = self.launch()
        self.wait_for_snapshot(second)
        self.assertEqual([row[0] for row in self.rows()], ["worker-start"])
        release.touch()
        out, err = second.communicate(timeout=FIXTURE_WAIT_SECONDS)
        self.assertEqual(second.returncode, 0, (out, err))
        self.assertEqual([row[0] for row in self.rows()], ["worker-start", "worker-exit", "contender-start"])
        print(f"caller checkout driver loss: {self.rows()}", flush=True)

    def test_cpu_only_admission_acquires_no_gpu_lock_and_forbids_gpu(self):
        self.program(
            "event('env:' + os.environ.get('THRUM_REQUIRE_GPU', '') + ':' + os.environ.get('THRUM_FORBID_GPU', ''))"
        )
        process = self.launch()
        out, err = process.communicate(timeout=FIXTURE_WAIT_SECONDS)
        self.assertEqual(process.returncode, 0, (out, err))
        self.assertEqual([row[0] for row in self.rows()], ["env::"])
        orchestrate_dir = self.root / ".git" / "orchestrate"
        self.assertFalse((orchestrate_dir / "locks").exists())
        repo_root = Path(__file__).resolve().parents[1]
        repo_dev = (repo_root / "dev").read_text()
        self.assertIn('elif [[ "${1:-}" == check || "${1:-}" == check-all ]]; then', repo_dev)
        self.assertIn("unset THRUM_REQUIRE_GPU", repo_dev)
        self.assertIn("export THRUM_FORBID_GPU=1", repo_dev)
        settings = (repo_root / "ORCHESTRATE.md").read_text()
        lock_match = re.search(r"^[ \t]*[-*]\s*\*\*Test command lock:\*\*[ \t]*(.*)$", settings, re.M | re.I)
        if lock_match:
            cleaned = re.sub(r"\*\(.*?\)\*", "", lock_match[1]).replace("`", "").strip().lower()
            self.assertIn(cleaned, ("", "none"), f"ORCHESTRATE.md still sets Test command lock: {lock_match[0]}")


if __name__ == "__main__":
    unittest.main()
