"""GATE-TIME WP34: a builder's checkout builds into its module's cache, and no workspace output crosses checkouts.

Real Cargo builds toy crates here, because only Cargo can show what it treats as fresh. The fixture workspace has
one registry dependency (resolved offline from Cargo's local registry), a build script that writes an input file's
text into OUT_DIR, and a crate that embeds CARGO_MANIFEST_DIR. The repository's own `dev` launcher, `.gitignore`
and helper are copied into the fixture so `./dev` runs as it does here.
"""

import fcntl
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
REPO = SCRIPTS.parent
sys.path.insert(0, str(SCRIPTS))
import module_build_cache  # noqa: E402

VARIABLE = "ORCHESTRATE_BUILD_OUTPUT"
# A registry package already in the repository's lockfile, so Cargo resolves it offline.
# serde_core's build script writes a file into OUT_DIR that its library includes, so its dep-info names a path
# under the `target` link of the checkout that built it.
REGISTRY = ("serde_core", re.search(r'name = "serde_core"\nversion = "([^"]+)"',
                                    (REPO / "Cargo.lock").read_text()).group(1))
TIMEOUT = 600

APP_MANIFEST = f"""[package]
name = "app"
version = "0.1.0"
edition = "2021"

[dependencies]
{REGISTRY[0]} = "={REGISTRY[1]}"
"""
BUILD_SCRIPT = """use std::path::Path;
fn main() {
    let text = std::fs::read_to_string("input.txt").unwrap();
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("value.txt"), text).unwrap();
    println!("cargo:rerun-if-changed=input.txt");
    println!("cargo:rerun-if-env-changed=WP34_HOLD");
    if let Ok(hold) = std::env::var("WP34_HOLD") {
        while Path::new(&hold).exists() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}
"""
LIBRARY = """pub const SOURCE: &str = "{value}";
pub const OUT: &str = include_str!(concat!(env!("OUT_DIR"), "/value.txt"));
pub const DIR: &str = env!("CARGO_MANIFEST_DIR");
pub use serde_core as serde;

#[test]
fn show() {{
    println!("SOURCE={{}} OUT={{}} DIR={{}}", SOURCE, OUT.trim(), DIR);
}}
"""
HOLD = """fn main() {
    let path = std::env::args().nth(1).unwrap();
    while std::path::Path::new(&path).exists() {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
"""


def run(cwd, *args, env, check=True):
    result = subprocess.run(args, cwd=cwd, env=env, capture_output=True, text=True, timeout=TIMEOUT)
    if check and result.returncode:
        raise AssertionError(f"{args} in {cwd} exited {result.returncode}:\n{result.stdout}\n{result.stderr}")
    return result


def git(cwd, *args):
    return run(cwd, "git", *args, env=os.environ | {"GIT_CONFIG_NOSYSTEM": "1"}).stdout


def clean_env(**extra):
    env = {key: value for key, value in os.environ.items()
           if not key.startswith(("CARGO_", "THRUM_", "ORCHESTRATE_", "RUSTC", "RUSTFLAGS", "GIT_"))}
    if "CARGO_HOME" in os.environ:
        env["CARGO_HOME"] = os.environ["CARGO_HOME"]
    return env | {"CARGO_INCREMENTAL": "0", "CARGO_TERM_COLOR": "never"} | extra


def cargo(cwd, *args, env):
    command, rest = args[0], list(args[1:])
    tail = rest[rest.index("--"):] if "--" in rest else []
    rest = rest[:len(rest) - len(tail)]
    return run(cwd, "rustup", "run", "stable", "cargo", command, "--offline", *rest, *tail, env=env)


def compiled(result):
    return re.findall(r"^\s*Compiling (\S+) v", result.stderr, re.M)


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def snapshot(folder):
    return {str(p.relative_to(folder)): (p.lstat().st_size, p.lstat().st_mtime_ns)
            for p in folder.rglob("*") if p.name not in module_build_cache.CARGO_LOCKS}


class Fixture:
    """A repository with a main checkout and builder worktrees A and B of one module."""

    def __init__(self):
        self.base = Path(tempfile.mkdtemp(prefix="wp34-")).resolve()
        self.repo = self.base / "repo"
        repo = self.repo
        write(repo / "Cargo.toml", '[workspace]\nmembers = ["app", "xtask"]\nresolver = "2"\n')
        write(repo / "app/Cargo.toml", APP_MANIFEST)
        write(repo / "app/build.rs", BUILD_SCRIPT)
        write(repo / "app/input.txt", "one\n")
        write(repo / "app/src/lib.rs", LIBRARY.format(value="one"))
        write(repo / "app/examples/hold.rs", HOLD)
        write(repo / "xtask/Cargo.toml", '[package]\nname = "xtask"\nversion = "0.1.0"\nedition = "2021"\n')
        write(repo / "xtask/src/main.rs", "fn main() {}\n")
        (repo / "scripts").mkdir()
        os.symlink(REPO / "dev", repo / "dev")
        shutil.copy2(REPO / ".gitignore", repo / ".gitignore")
        shutil.copy2(SCRIPTS / "module_build_cache.py", repo / "scripts/module_build_cache.py")
        cargo(repo, "generate-lockfile", env=clean_env())
        git(repo, "init", "-q", "-b", "main")
        git(repo, "add", "-A")
        git(repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "one")
        self.common = repo / ".git"
        self.cache = self.common / "orchestrate/build-output/GATE-TIME"
        self.a = self.worktree("a")

    def worktree(self, name, path=None, change=None):
        path = path or self.base / name
        git(self.repo, "worktree", "add", "-q", "-b", f"build/{name}", str(path), "main")
        if change:
            write(path / "app/input.txt", f"{change}\n")
            write(path / "app/src/lib.rs", LIBRARY.format(value=change))
            git(path, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qam", change)
        return path

    def builder(self, **extra):
        return clean_env(ORCHESTRATE_ROLE="build", **{VARIABLE: str(self.cache)}) | extra

    def dev(self, checkout, env):
        return run(checkout, "./dev", "noop", env=env)

    def close(self):
        shutil.rmtree(self.base, ignore_errors=True)


FOLDERS = (("default", ()), ("release", ("--release",)), ("separate", ("--target-dir", "target/separate")))


def show(checkout, flags, env):
    result = cargo(checkout, "test", *flags, "--lib", "--", "--nocapture", "show", env=env)
    found = re.search(r"SOURCE=(\S+) OUT=(\S+) DIR=(\S+)", result.stdout)
    assert found, result.stdout
    return found.groups(), compiled(result)


class TakeoverTest(unittest.TestCase):
    """WP34.1 (1)-(4) and (6) in one sequence, because each step starts from the last one's cache."""

    @classmethod
    def setUpClass(cls):
        cls.fx = Fixture()

    @classmethod
    def tearDownClass(cls):
        cls.fx.close()

    def test_owner_takeover_and_refusals(self):
        fx = self.fx
        env = fx.builder()
        # (1) The first checkout attaches and builds into three output folders, then compiles nothing again.
        fx.dev(fx.a, env)
        cache_target = module_build_cache.output_dir(fx.cache)
        self.assertTrue(module_build_cache.links_to(fx.a / "target", fx.cache))
        for name, flags in FOLDERS:
            values, _ = show(fx.a, flags, env)
            self.assertEqual(values, ("one", "one", str(fx.a / "app")), name)
        cargo(fx.a, "build", "--example", "hold", env=env)
        for name, flags in FOLDERS:
            values, again = show(fx.a, flags, env)
            self.assertEqual(again, [], f"{name}: a second build compiled {again}")
        for folder in ("debug", "release", "separate/debug"):
            self.assertTrue((cache_target / folder / ".cargo-lock").is_file(), folder)

        # The second checkout has other sources, and every file older than the first's build.
        b = fx.worktree("b", change="two")
        old = time.time() - 86400
        for path in [b, *b.rglob("*")]:
            if ".git" not in path.parts:
                os.utime(path, (old, old), follow_symlinks=False)

        # (4) A Cargo build lock held in the cache refuses the takeover.
        owned = snapshot(cache_target)
        with open(cache_target / "debug/.cargo-lock", "r+") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            refused = fx.dev(b, env)
        self.assertIn("is in use (Cargo holds", refused.stderr)
        self.assert_refused(b, owned)

        # (4) The same with a real Cargo build of the owner in progress.
        hold = fx.base / "hold"
        hold.touch()
        building = subprocess.Popen(["rustup", "run", "stable", "cargo", "build", "--offline"], cwd=fx.a,
                                    env=env | {"WP34_HOLD": str(hold)}, stdout=subprocess.DEVNULL,
                                    stderr=subprocess.DEVNULL)
        try:
            self.wait_for(lambda: module_build_cache.running_from(fx.cache))
            refused = fx.dev(b, env)
        finally:
            hold.unlink()
            building.wait(timeout=TIMEOUT)
        self.assertIn("is in use", refused.stderr)
        self.assertEqual(module_build_cache.read_owner(fx.cache)["checkout"], str(fx.a))
        self.assertTrue(module_build_cache.links_to(fx.a / "target", fx.cache))
        self.assertEqual(show(b, (), env)[0], ("two", "two", str(b / "app")))
        self.assertTrue((b / "target").is_dir() and not (b / "target").is_symlink())

        # (4) A process started from a file in the cache refuses the takeover.
        owned = snapshot(cache_target)
        hold.touch()
        process = subprocess.Popen([str(fx.a / "target/debug/examples/hold"), str(hold)])
        try:
            self.wait_for(lambda: module_build_cache.running_from(fx.cache))
            refused = fx.dev(b, env)
        finally:
            hold.unlink()
            process.wait(timeout=60)
        self.assertIn("is in use (process", refused.stderr)
        self.assert_refused(b, owned)

        # (2) The second checkout takes over: its own values everywhere, no registry compile.
        took = fx.dev(b, env)
        self.assertIn("took over", took.stderr)
        self.assertTrue(module_build_cache.links_to(b / "target", fx.cache))
        self.assertFalse(cache_target.exists(), "the takeover kept the old owner's output folder name")
        for name, flags in FOLDERS:
            values, built = show(b, flags, env)
            self.assertEqual(values, ("two", "two", str(b / "app")), name)
            self.assertNotIn(REGISTRY[0], built, f"{name} compiled the registry dependency: {built}")
            self.assertIn("app", built, name)

        # (3) The first checkout no longer leads to the cache, and builds correctly in its own target/.
        self.assertFalse(module_build_cache.links_to(fx.a / "target", fx.cache))
        self.assertFalse((fx.a / "target").is_symlink())
        self.assertEqual(show(fx.a, (), clean_env())[0], ("one", "one", str(fx.a / "app")))
        self.assertTrue(module_build_cache.links_to(b / "target", fx.cache))

        # (6) The attached checkout with no other change is clean.
        self.assertEqual(git(b, "status", "--porcelain"), "")
        self.assertTrue(module_build_cache.attached(b))
        self.assertFalse(module_build_cache.attached(fx.a))
        # A third checkout takes over from the second: dependency output built two owners ago still passes.
        c = fx.worktree("c", change="three")
        for path in [c, *c.rglob("*")]:
            if ".git" not in path.parts:
                os.utime(path, (old, old), follow_symlinks=False)
        self.assertIn("took over", fx.dev(c, env).stderr)
        for name, flags in FOLDERS:
            values, built = show(c, flags, env)
            self.assertEqual(values, ("three", "three", str(c / "app")), name)
            self.assertNotIn(REGISTRY[0], built, f"{name} compiled the registry dependency: {built}")
        self.assertFalse(module_build_cache.links_to(b / "target", fx.cache))
        b_target = b / "target"
        (b_target).symlink_to(module_build_cache.output_dir(fx.cache))  # As if B still had its link: merge verification refuses it.
        self.assertFalse(module_build_cache.attached(b))
        b_target.unlink()
        self.assertTrue(module_build_cache.attached(c))
        b = c

        # Merge verification counts the owner's link as build output, as it does a plain target/.
        import merge_verify
        self.assertTrue(merge_verify.ignored_output(b, fx.common, Path("target")))
        (fx.a / "target").rename(fx.base / "a-target")
        (fx.a / "target").symlink_to(module_build_cache.output_dir(fx.cache))
        self.assertFalse(merge_verify.ignored_output(fx.a, fx.common, Path("target")))

    def assert_refused(self, b, owned):
        fx = self.fx
        self.assertEqual(module_build_cache.read_owner(fx.cache)["checkout"], str(fx.a))
        self.assertTrue(module_build_cache.links_to(fx.a / "target", fx.cache))
        self.assertFalse((b / "target").is_symlink())
        self.assertEqual(snapshot(module_build_cache.output_dir(fx.cache)), owned, "the owner's output changed")

    @staticmethod
    def wait_for(condition):
        deadline = time.time() + TIMEOUT
        while not condition():
            if time.time() > deadline:
                raise AssertionError("timed out")
            time.sleep(0.1)


class StaleLinkTest(unittest.TestCase):
    """WP34.3: no link that outlived its checkout's ownership leads into a later owner's output, whether the module
    was cleared as the guide says or the old owner's worktree was moved, so the stale checkout's plain Cargo can't
    build into it."""

    def setUp(self):
        self.fx = Fixture()
        self.env = self.fx.builder()

    def tearDown(self):
        self.fx.close()

    def assert_stale(self, stale, owner):
        fx = self.fx
        link = stale / "target"
        self.assertTrue(link.is_symlink(), "the stale link is gone, so this case proves nothing")
        self.assertFalse(os.path.realpath(link).startswith(os.path.realpath(fx.cache) + os.sep)
                         and os.path.exists(link), f"{link} resolves into the cache")
        self.assertTrue(module_build_cache.links_to(owner / "target", fx.cache))
        owned = snapshot(module_build_cache.output_dir(fx.cache))
        built = run(stale, "rustup", "run", "stable", "cargo", "build", "--offline", env=clean_env(),
                    check=False)  # Plain Cargo, no ./dev.
        self.assertEqual(snapshot(module_build_cache.output_dir(fx.cache)), owned,
                         f"plain Cargo in {stale} wrote into the owner's cache: {built.stderr[-2000:]}")
        self.assertFalse(module_build_cache.attached(stale))
        # The stale checkout's next ./dev takes over and builds its own values.
        self.assertIn("took over", self.fx.dev(stale, self.env).stderr)
        self.assertEqual(show(stale, (), self.env)[0], ("one", "one", str(stale / "app")))

    def test_clear_then_another_worktree_attaches(self):
        fx = self.fx
        fx.dev(fx.a, self.env)
        shutil.rmtree(fx.cache)  # CONTRIBUTING.md: to clear a module, delete <root>/<MODULE>.
        self.assertFalse((fx.a / "target").exists())
        b = fx.worktree("b", change="two")
        self.assertIn("took over", fx.dev(b, self.env).stderr)
        self.assert_stale(fx.a, b)

    def test_moved_owner_then_takeover(self):
        fx = self.fx
        fx.dev(fx.a, self.env)
        moved = fx.base / "a-moved"
        git(fx.repo, "worktree", "move", str(fx.a), str(moved))
        b = fx.worktree("b", change="two")
        self.assertIn("took over", fx.dev(b, self.env).stderr)
        self.assert_stale(moved, b)


class OtherCallersTest(unittest.TestCase):
    """WP34.1 (5): every caller but a builder's turn in a builder checkout keeps a plain target/."""

    def test_plain_target_and_no_writes(self):
        fx = Fixture()
        try:
            orchestrate = fx.common / "orchestrate"
            merge_cache = fx.worktree("merge", orchestrate / "merge-cargo-v3/checkout")
            main_check = fx.worktree("main-check", orchestrate / "main-checks/gpu-tests/tree")
            builder = fx.builder()
            cases = [
                ("variable unset", fx.a, clean_env(ORCHESTRATE_ROLE="build")),
                ("review", fx.a, builder | {"ORCHESTRATE_ROLE": "review"}),
                ("plan", fx.a, builder | {"ORCHESTRATE_ROLE": "plan"}),
                ("main checkout", fx.repo, builder),
                ("merge cache", merge_cache, builder),
                ("main-branch check", main_check, builder),
            ]
            for name, checkout, env in cases:
                with self.subTest(name):
                    fx.dev(checkout, env)
                    target = checkout / "target"
                    self.assertTrue(target.is_dir() and not target.is_symlink(), name)
                    self.assertFalse(fx.cache.parent.exists(), f"{name} wrote under the root")
        finally:
            fx.close()


    def test_scheduled_replacement_keeps_dependencies_but_never_an_old_workspace_unit(self):
        fx = Fixture()
        self.addCleanup(fx.close)
        state = fx.common / "orchestrate"
        checkout = fx.worktree("scheduled", state / "main-checks/workspace-tests/checkout")
        cache = state / "build-output/MAIN-CHECK-WORKSPACE-TESTS"
        env = clean_env(ORCHESTRATE_ATTEMPT_LEASE=str(checkout.parent / ".checkout.attempt"),
                        **{VARIABLE: str(cache)})
        for bad in ({VARIABLE: str(fx.cache)}, {"ORCHESTRATE_ATTEMPT_LEASE": "other"}):
            self.assertIsNone(module_build_cache.eligible(checkout, env | bad)[0])
        fx.dev(checkout, env)
        self.assertTrue(module_build_cache.attached(checkout))
        self.assertIn(REGISTRY[0], show(checkout, (), env)[1])
        fx.dev(checkout, env)
        self.assertEqual(show(checkout, (), env)[1], [])
        git(fx.repo, "worktree", "remove", "--force", str(checkout))
        fx.worktree("next", checkout, change="two")
        fx.dev(checkout, env)
        result, built = show(checkout, (), env)
        self.assertEqual(result[:2], ("two", "two"))
        self.assertIn("app", built)
        self.assertNotIn(REGISTRY[0], built)


class ReaderTest(unittest.TestCase):
    """WP34.1 (7): the helper is the one reader of the variable."""

    def test_only_the_helper_names_the_variable(self):
        names = subprocess.run(["git", "grep", "-l", "-z", "--untracked", "--exclude-standard", VARIABLE],
                               cwd=REPO, capture_output=True, check=False).stdout
        allowed = {"scripts/module_build_cache.py", "scripts/test_module_build_cache.py"}
        others = [name for name in os.fsdecode(names).split("\0") if name and name not in allowed
                  and not name.endswith(".md") and not name.startswith("docs/plans/")]
        self.assertEqual(others, [])


def fake_folder(target, name, size, age):
    folder = target / name
    (folder / "build/pkg/0123").mkdir(parents=True)
    (folder / ".cargo-lock").touch()
    (folder / "build/pkg/0123/blob").write_bytes(b"x" * size)
    stamp = time.time() - age
    for path in (folder / "build/pkg", folder / "build", folder):
        os.utime(path, (stamp, stamp))
    return folder


def fake_cache(root, name, age, size=64 * 1024):
    cache = root / name
    (cache / "target").mkdir(parents=True)
    (cache / "target/blob").write_bytes(b"x" * size)
    (cache / "used").touch()
    stamp = time.time() - age
    for path in (cache / "used", cache):
        os.utime(path, (stamp, stamp))
    return cache


class IncrementalTest(unittest.TestCase):
    """rustc's incremental state is kept for the crates built last, within a cap, and looked at once an hour."""

    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.target = self.root / "target"
        (self.target / "debug").mkdir(parents=True)
        (self.target / "debug/.cargo-lock").touch()
        self.now = 1_000_000

    def crate(self, name, age, folder="debug"):
        crate = self.target / folder / "incremental" / name
        crate.mkdir(parents=True)
        (crate / "state").write_bytes(b"x" * 100_000)
        os.utime(crate, (self.now - age, self.now - age))
        return crate

    def bound(self, now=0):
        return module_build_cache.bound_incremental(self.target, 250_000, self.now + now)

    def test_the_crates_built_longest_ago_go_first(self):
        oldest, middle, newest = self.crate("a", 30), self.crate("b", 20, "wasm32/debug"), self.crate("c", 10)
        self.assertGreater(self.bound(), 100_000)
        self.assertEqual([oldest.exists(), middle.exists(), newest.exists()], [False, True, True])

    def test_it_looks_once_an_hour(self):
        self.assertEqual(self.bound(), 0)
        crates = [self.crate(name, age) for name, age in (("a", 30), ("b", 20), ("c", 10))]
        self.assertEqual(self.bound(60), 0)
        self.assertGreater(self.bound(module_build_cache.INCREMENTAL_EVERY + 1), 0)
        self.assertEqual([crate.exists() for crate in crates], [False, True, True])

    def test_a_running_build_keeps_its_state(self):
        crates = [self.crate(name, age) for name, age in (("a", 30), ("b", 20), ("c", 10))]
        with (self.target / "debug/.cargo-lock").open() as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            self.assertEqual(self.bound(), 0)
        self.assertTrue(all(crate.exists() for crate in crates))
        self.assertGreater(self.bound(), 0)

    def test_a_checkout_with_no_builds_is_left_alone(self):
        self.assertEqual(module_build_cache.bound_incremental(self.root / "none", 0, self.now), 0)
        self.assertFalse((self.root / "none").exists())


class BoundTest(unittest.TestCase):
    """WP34.2: the cap, the idle period and the free-space floor, never while a cache is in use."""

    KIB = 1024

    @classmethod
    def setUpClass(cls):
        cls.tools = Path(tempfile.mkdtemp(prefix="wp34-hold-")).resolve()
        write(cls.tools / "hold.rs", HOLD)
        run(cls.tools, "rustup", "run", "stable", "rustc", "-O", "-o", "hold", "hold.rs", env=clean_env())

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.tools, ignore_errors=True)

    def setUp(self):
        self.fx = Fixture()
        self.env = self.fx.builder(THRUM_BUILD_CACHE_CAP=str(600 * self.KIB))
        self.fx.dev(self.fx.a, self.env)  # Attach and build the fixture's xtask once.
        self.target = module_build_cache.output_dir(self.fx.cache)
        shutil.rmtree(self.target / "debug")

    def tearDown(self):
        self.fx.close()

    def folders(self):
        return [fake_folder(self.target, name, 300 * self.KIB, age)
                for name, age in (("oldest", 300), ("middle", 200), ("newest", 100))]

    def attach(self, env=None):
        return run(self.fx.a, "./dev", "build-cache", "attach", env=env or self.env)

    def assert_report(self, result):
        self.assertRegex(result.stderr, r"reclaimed .+: kept \d+ bytes, \d+ bytes free")

    def test_cap_at_attach_least_recently_used_first(self):
        oldest, middle, newest = self.folders()
        result = self.attach()
        self.assert_report(result)
        self.assertFalse(oldest.exists())
        self.assertFalse(middle.exists())
        self.assertTrue(newest.exists())
        self.assertLessEqual(module_build_cache.size(self.fx.cache), 600 * self.KIB)

    def test_cap_at_dev_start(self):
        oldest, middle, newest = self.folders()
        result = self.fx.dev(self.fx.a, self.env)
        self.assert_report(result)
        self.assertFalse(oldest.exists())
        self.assertTrue(newest.exists())

    def test_whole_cache_when_folders_are_not_enough(self):
        (self.target / "loose").write_bytes(b"x" * 900 * self.KIB)
        result = self.attach()
        self.assertIn("the whole cache", result.stderr)
        self.assertTrue(self.target.is_dir())
        self.assertFalse((self.target / "loose").exists())

    def test_cap_waits_for_a_build_lock_or_process(self):
        oldest, middle, newest = self.folders()
        with open(oldest / ".cargo-lock", "r+") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            result = self.attach()
        self.assertIn("left in use (Cargo holds", result.stderr)
        self.assertTrue(oldest.exists() and middle.exists())
        with self.running_from(self.target):
            result = self.attach()
        self.assertIn("left in use (process", result.stderr)
        self.assertTrue(oldest.exists() and middle.exists())

    def test_idle_cache_of_another_module(self):
        root = self.fx.cache.parent
        idle = fake_cache(root, "IDLE", 7200)
        recent = fake_cache(root, "RECENT", 60)
        result = self.attach(self.env | {"THRUM_BUILD_CACHE_IDLE": "3600"})
        self.assert_report(result)
        self.assertIn("IDLE, unused for", result.stderr)
        self.assertFalse(idle.exists())
        self.assertTrue(recent.exists())

    def test_idle_cache_in_use_stays(self):
        root = self.fx.cache.parent
        locked = fake_cache(root, "LOCKED", 7200)
        fake_folder(locked / "target", "debug", 1024, 7200)
        running = fake_cache(root, "RUNNING", 7200)
        with open(locked / "target/debug/.cargo-lock", "r+") as lock, self.running_from(running / "target"):
            fcntl.flock(lock, fcntl.LOCK_EX)
            self.attach(self.env | {"THRUM_BUILD_CACHE_IDLE": "3600"})
        self.assertTrue(locked.exists())
        self.assertTrue(running.exists())

    def test_free_space_floor_oldest_first(self):
        root = self.fx.cache.parent
        for name, age in (("NEWER", 60), ("OLDER", 120)):
            fake_cache(root, name, age)
        result = self.attach(self.env | {"THRUM_BUILD_CACHE_FLOOR": str(10 ** 18)})
        self.assert_report(result)
        removed = re.findall(r"reclaimed (\w+), under the", result.stderr)
        self.assertEqual(removed, ["OLDER", "NEWER"])
        self.assertTrue(self.fx.cache.exists())

    def test_free_space_floor_stops_when_met(self):
        root = self.fx.cache.parent
        caches = [fake_cache(root, name, age) for name, age in (("C1", 300), ("C2", 200), ("C3", 100))]

        def free(_):
            return 2 * 10 ** 9 - 10 ** 9 * sum(c.exists() for c in caches)

        config = module_build_cache.settings({"THRUM_BUILD_CACHE_FLOOR": str(10 ** 9)})
        module_build_cache.reclaim(self.fx.cache, config, free=free)
        self.assertEqual([c.exists() for c in caches], [False, False, True])

    def running_from(self, folder):
        test = self

        class Running:
            def __enter__(self):
                os.link(test.tools / "hold", folder / "hold")
                self.sentinel = folder.parent / "running"
                self.sentinel.touch()
                self.process = subprocess.Popen([str(folder / "hold"), str(self.sentinel)])
                deadline = time.time() + 30
                while not module_build_cache.running_from(folder):
                    test.assertLess(time.time(), deadline)
                    time.sleep(0.05)

            def __exit__(self, *_):
                self.sentinel.unlink()
                self.process.wait(timeout=60)
                self.process.wait()

        return Running()


if __name__ == "__main__":
    unittest.main()
