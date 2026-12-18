#!/usr/bin/env python3
"""Run the ordinary check in the repository's bounded merge verification cache."""

import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib

import device_tests
import verification_admission
import module_build_cache
import merge_check_archive


GIB = 1024 ** 3
# The Mac whole-workspace check retained 18.83 GB before eviction with
# the SDK guards and draw-probe pass. Leave room for that build so the
# next scoped check can reuse its test units.
CAP = 18 * GIB
# Deployed launchers trim merge-cargo to 8 GiB or merge-cargo-v2 to 15 GiB.
# Give this retention policy its own checkout and lease so either can still run.
CACHE_DIRECTORY = "merge-cargo-v3"
# The collector pins the push that first enables this route, not a plan-only push.
MERGE_BUILD_OVERLAP = True
FREE_FLOOR = 30_000_000_000
# The measured full-debug check with draw-probe and the 2D controls used
# 12.31 GiB. Reserve room for a fresh build even with unrelated warm outputs.
BUILD_HEADROOM = 14 * GIB
MAIN = "refs/remotes/origin/main"
COMMAND = ("./dev", "check")
CARGO_CONFIG = (".cargo/config", ".cargo/config.toml")
RUSTFMT_CONFIG = (".rustfmt.toml", "rustfmt.toml")
CLIPPY_CONFIG = (".clippy.toml", "clippy.toml")
LEGACY_WATER_TARGET = Path("examples/water/target")
# Sizes and SHA-256 digests of the two qualified legacy test products. The
# filenames identify solver inputs, so the keys alone do not verify the bytes.
LEGACY_RIVER_PRODUCTS = {
    "95a68a3fa777733a01348f61ccce8794382c29f96e9766148fcda52b13a734b6.river":
        (687756, "939cff01957a6aafe03c7c6bc482fc8b9ca98793a785e16bfe0d054db4a3cb6c"),
    "aadd02bf424c73474838c3c1a74b901e522da08540f4df26cd6114d0f008d2fc.river":
        (385625, "f05198f7604319de609c49579eebb514a3b48593a345f89f0b9e062ea0a286f5"),
}


class Unavailable(Exception):
    """The caller must run its own check."""


def git(root, *args, lease=()):
    result = subprocess.run(["git", *args], cwd=root, capture_output=True, check=True, pass_fds=lease)
    return result.stdout


def say(message):
    print(f"merge verification cache: {message}", flush=True)


def transport_config(env):
    """Only transport settings, irrelevant to the offline checkout and Cargo inputs."""
    count = env.get("GIT_CONFIG_COUNT", "")
    if not count.isascii() or not count.isdecimal() or len(count) > 5:
        return False
    for i in range(int(count)):
        key = env.get(f"GIT_CONFIG_KEY_{i}", "").lower()
        section, _, name = key.partition(".")
        scope, _, setting = name.rpartition(".")
        # No includes, path rewrites, filters, hooks or repository settings.
        if (scope and not scope.startswith(("https://", "http://"))) or f"GIT_CONFIG_VALUE_{i}" not in env:
            return False
        if not ((section == "credential" and setting in {"helper", "usehttppath"}) or
                (section == "http" and setting in {"proactiveauth", "followredirects"})):
            return False
    return True


def check_environment(root, env):
    if env.get("THRUM_MERGE_CACHE") == "0":
        raise Unavailable("disabled by THRUM_MERGE_CACHE=0")
    if any(key.startswith("THRUM_") and key not in ("THRUM_MERGE_CACHE", "THRUM_REQUIRE_GPU",
                                                     "THRUM_FORBID_GPU", "THRUM_GPU_ATTEMPT_LOG",
                                                     "THRUM_PYTHON",
                                                     "THRUM_VERIFICATION_FD", "THRUM_VERIFICATION_TOKEN",
                                                     "THRUM_VERIFICATION_LEASE")
           for key in env):
        raise Unavailable("explicit Thrum check input override")
    if any(key.startswith("THRUM_VERIFICATION_") for key in env) and not verification_admission.owns():
        raise Unavailable("unverified broad-check lease")
    # These overrides can redirect worktree inputs or build outputs. A relative
    # search path can also resolve a different tool after changing directories.
    git_overrides = git(root, "rev-parse", "--local-env-vars").decode().splitlines()
    output_overrides = ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR")
    overrides = [key for key in (*git_overrides, *output_overrides) if key in env
                 and not (key == "GIT_CONFIG_COUNT" and transport_config(env))]
    if overrides:
        # The key identifies a caller setting that prevents reuse. Its value
        # can contain private paths or Git configuration and stays out of logs.
        raise Unavailable(f"explicit Git or Cargo output override {', '.join(overrides)}")
    for key in ("PATH", "PYTHONPATH", "RUST_TARGET_PATH"):
        if key in env and any(not Path(value).is_absolute() for value in env[key].split(os.pathsep)):
            raise Unavailable(f"checkout-relative {key}")
    rust_tools = ("RUSTC", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "RUSTDOC")
    cargo_build_paths = tuple(f"CARGO_BUILD_{name}" for name in rust_tools)
    config_paths = ("HOME", "XDG_CONFIG_HOME", "CARGO_HOME", "RUSTUP_HOME",
                    "CLIPPY_CONF_DIR", "CARGO_MANIFEST_DIR")
    for key in (*config_paths, *rust_tools, *cargo_build_paths, "CARGO", "RUSTFMT",
                "THRUM_PYTHON", "THRUM_GPU_ATTEMPT_LOG"):
        if env.get(key) and not Path(env[key]).is_absolute():
            raise Unavailable(f"checkout-relative {key}")
    # Cargo resolves a linker path from the environment against its working
    # directory. Runners and compiler flags can carry paths in their arguments.
    compiler_flags = ("RUSTFLAGS", "RUSTDOCFLAGS", "CARGO_ENCODED_RUSTFLAGS",
                      "CARGO_ENCODED_RUSTDOCFLAGS", "CARGO_BUILD_RUSTFLAGS",
                      "CARGO_BUILD_RUSTDOCFLAGS", "CARGO_BUILD_TARGET")
    for key, value in env.items():
        if not value:
            continue
        if key in compiler_flags or (key.startswith("CARGO_TARGET_")
                                     and key.endswith(("_RUNNER", "_RUSTFLAGS", "_RUSTDOCFLAGS"))):
            raise Unavailable(f"explicit Cargo or compiler input override {key}")
        if key.startswith("CARGO_TARGET_") and key.endswith("_LINKER") and not Path(value).is_absolute():
            raise Unavailable(f"checkout-relative {key}")


def relocate_legacy_rivers(root):
    """Move the legacy-only tree as a unit, without replacing workspace products."""
    source = root / LEGACY_WATER_TARGET
    directory = source
    for name in ("scenes", "water-scene", "rivers"):
        real_directory(directory)
        if {path.name for path in directory.iterdir()} != {name}:
            return False
        directory /= name
    real_directory(directory)
    if {path.name for path in directory.iterdir()} != LEGACY_RIVER_PRODUCTS.keys():
        return False
    for name, (size, sha256) in LEGACY_RIVER_PRODUCTS.items():
        path = directory / name
        if path.is_symlink() or not path.is_file():
            return False
        with path.open("rb") as stream:
            data = stream.read(size + 1)
        if len(data) != size or hashlib.sha256(data).hexdigest() != sha256:
            return False
    target = root / "target"
    real_directory(target)
    target.mkdir(exist_ok=True)
    retained = Path(tempfile.mkdtemp(prefix="legacy-water-test-", dir=target))
    try:
        source.rename(retained / "target")
    except OSError:
        retained.rmdir()
        raise
    say(f"relocated verified legacy water test products to {retained.relative_to(root)}")
    return True


def ignored_output(root, common, path):
    """WP15 exclusions shared by cache equivalence and queued caller identity."""
    full = root / path
    if path.parts[0] in ("target", "tmp") and not (root / path.parts[0]).is_symlink():
        return True
    if path == Path("target") and module_build_cache.attached(root):
        return True  # The checkout's link to its module build cache: build output too.
    if "__pycache__" in path.parts and not full.is_symlink():
        return True
    return (path == Path(".orchestrate/evidence") and full.is_symlink()
            and full.resolve() == common / "orchestrate/evidence")


def revision(root, common, *, relocate_water=False):
    entries = git(root, "-c", "core.fsmonitor=false", "status", "--porcelain=v1", "-z",
                  "--untracked-files=all", "--ignored=matching", "--ignore-submodules=none")
    legacy = False
    for entry in filter(None, entries.split(b"\0")):
        if not entry.startswith(b"!! "):
            raise Unavailable("staged, unstaged or untracked caller changes")
        path = Path(os.fsdecode(entry[3:]))
        if ignored_output(root, common, path):
            continue
        if relocate_water and path == LEGACY_WATER_TARGET:
            legacy = True
            continue
        raise Unavailable(f"checkout-local ignored path {path}")

    # Git status can hide paths marked assume-unchanged or skip-worktree. A
    # submodule's checked-out files also need more than the parent's commit.
    index = git(root, "ls-files", "--cached", "--stage", "-v", "-z").split(b"\0")
    if any(not entry.startswith((b"H 100", b"H 120000 ")) for entry in index if entry):
        raise Unavailable("index contains sparse, assumed-unchanged or submodule paths")
    for entry in index:
        if entry.startswith(b"H 120000 "):
            path = Path(os.fsdecode(entry.partition(b"\t")[2]))
            if path.name in (*RUSTFMT_CONFIG, *CLIPPY_CONFIG):
                raise Unavailable(f"checkout-local tool configuration symlink {path}")
    if legacy and not relocate_legacy_rivers(root):
        raise Unavailable(f"checkout-local ignored path {LEGACY_WATER_TARGET}")
    return git(root, "rev-parse", "--verify", "HEAD^{commit}").decode().strip()


def verify_tracked_contents(root, commit):
    # Refresh an index built from the commit without trusting the caller's
    # cached file stats, which can outlive an assume-unchanged bit.
    with tempfile.TemporaryDirectory(prefix="merge-index-") as scratch:
        env = dict(os.environ, GIT_INDEX_FILE=str(Path(scratch) / "index"))
        command = ["git", "-c", "core.fsmonitor=false", "-c", "core.splitIndex=false",
                   "-c", "core.ignoreStat=false"]
        subprocess.run([*command, "read-tree", commit], cwd=root, env=env,
                       capture_output=True, check=True)
        refreshed = subprocess.run([*command, "update-index", "--refresh"], cwd=root, env=env,
                                   capture_output=True)
        if refreshed.returncode:
            raise Unavailable("tracked files do not match the caller's commit")


def inherited_config(root, names):
    """Keep the ordered paths each tool can discover outside the checkout."""
    found = []
    for parent in root.parents:
        for name in names:
            path = parent / name
            try:
                path.lstat()
            except (FileNotFoundError, NotADirectoryError):
                continue
            found.append(path)
    return found


def verification_environment(root, env):
    """Default configured checks to line tables, including caller-local checks."""
    profiles = ("dev", "test")
    variables = tuple(f"CARGO_PROFILE_{profile.upper()}_DEBUG" for profile in profiles)
    if any(variable in env for variable in variables):
        return env
    cargo_home = root / env.get("CARGO_HOME", str(Path.home() / ".cargo"))
    try:
        configs = [root / "Cargo.toml", cargo_home / "config", cargo_home / "config.toml",
                   *(root / name for name in CARGO_CONFIG), *inherited_config(root, CARGO_CONFIG)]
    except OSError:
        return env
    for path in configs:
        try:
            with path.open("rb") as file:
                config = tomllib.load(file)
        except (FileNotFoundError, NotADirectoryError):
            continue
        except (OSError, ValueError):
            return env
        # Let Cargo resolve includes and report invalid configuration itself.
        overrides = config.get("profile", {})
        configured_env = config.get("env", {})
        if ("include" in config or not isinstance(overrides, dict)
                or not isinstance(configured_env, dict)):
            return env
        # Cargo also supplies [env] to xtask and its nested Cargo commands.
        if configured_env.keys() & variables:
            return env
        for profile in profiles:
            settings = overrides.get(profile, {})
            if not isinstance(settings, dict) or "debug" in settings:
                # Cargo's test profile inherits dev settings. Preserve the
                # caller's whole dev/test choice, including inherited values.
                return env
    return env | dict.fromkeys(variables, "line-tables-only")


def check_local_cargo_config(root):
    # Cargo resolves paths in these files relative to the checkout. An
    # otherwise clean tree can still supply a tool from an ignored directory.
    build_inputs = {"rustc", "rustc-wrapper", "rustc-workspace-wrapper", "rustdoc",
                    "rustflags", "rustdocflags", "target"}
    target_inputs = {"linker", "runner", "rustflags", "rustdocflags"}
    directory = root / ".cargo"
    if directory.is_symlink():
        raise Unavailable("checkout-local Cargo configuration symlink")
    for name in CARGO_CONFIG:
        path = root / name
        if path.is_symlink():
            raise Unavailable("checkout-local Cargo configuration symlink")
        try:
            with path.open("rb") as file:
                config = tomllib.load(file)
        except FileNotFoundError:
            continue
        except (tomllib.TOMLDecodeError, UnicodeError) as error:
            raise Unavailable("unreadable checkout-local Cargo configuration") from error
        build = config.get("build", {})
        targets = config.get("target", {})
        if ("include" in config or "env" in config
                or not isinstance(build, dict) or not isinstance(targets, dict)
                or build.keys() & build_inputs
                or any(not isinstance(target, dict) or target.keys() & target_inputs
                       for target in targets.values())):
            raise Unavailable("checkout-local Cargo tool or build configuration")


def check_cargo_layout(root):
    # Keep Cargo's ordinary output layout for every step. In particular, a
    # fixture's own Cargo invocation must keep its own build directory.
    metadata = subprocess.check_output(
        ["rustup", "run", "stable", "cargo", "metadata", "--locked", "--offline", "--no-deps",
         "--format-version", "1"], cwd=root, stderr=subprocess.PIPE,
    )
    layout = json.loads(metadata)
    target = str(root / "target")
    if (layout.get("target_directory") != target or layout.get("build_directory", target) != target
            or git(root, "ls-files", "-z", "--", "target")):
        raise Unavailable("checkout-local Cargo layout")


def real_directory(path):
    if path.is_symlink() or path.exists() and not path.is_dir():
        raise Unavailable(f"expected an owned directory at {path}")


def prepare_checkout(root, checkout, common, commit, lease):
    # Tracked configuration inside the checkout is checked with the other
    # inputs. Both trees must also see the same configuration above them.
    for tool, names in (
        ("Cargo", CARGO_CONFIG),
        ("rustfmt", RUSTFMT_CONFIG),
        ("Clippy", CLIPPY_CONFIG),
    ):
        if inherited_config(root, names) != inherited_config(checkout, names):
            raise Unavailable(f"checkout-local inherited {tool} configuration")
    check_local_cargo_config(root)
    real_directory(checkout)
    if not checkout.exists():
        git(root, "worktree", "add", "--quiet", "--detach", str(checkout), commit, lease=lease)
    else:
        # Refuse to clean a replacement path or another repository.
        if (git(checkout, "rev-parse", "--path-format=absolute", "--git-common-dir",
                "--show-toplevel").splitlines() != [os.fsencode(common), os.fsencode(checkout)]
                or git(checkout, "rev-parse", "--git-dir").strip() == os.fsencode(common)):
            raise Unavailable("cache checkout is not a dedicated linked worktree")
        git(checkout, "checkout", "--quiet", "--force", "--detach", commit, lease=lease)
    clean_checkout(checkout, lease)
    if git(root, "config", "--null", "--list") != git(checkout, "config", "--null", "--list"):
        raise Unavailable("checkout-local Git configuration")
    base = git(root, "merge-base", commit, MAIN)
    if (git(checkout, "merge-base", "HEAD", MAIN) != base
            or revision(root, common) != commit or revision(checkout, common) != commit):
        raise Unavailable("caller and cache inputs differ")
    verify_tracked_contents(root, commit)
    verify_tracked_contents(checkout, commit)
    if (verification_admission.tracked_content_identity(root)
            != verification_admission.tracked_content_identity(checkout)):
        raise Unavailable("caller and cache working bytes differ")
    check_cargo_layout(root)
    check_cargo_layout(checkout)
    return base.decode().strip()


def clean_checkout(checkout, lease):
    # Keep Cargo products in the standard location and start per-run state clean.
    # Guard refusal controls run on main in `./dev check-all`, so `tmp/sim2d/profile-controls`
    # is cleaned rather than retained (GATE-TIME WP48).
    git(checkout, "clean", "-ffdxq", "-e", "/target/", lease=lease)
    real_directory(checkout / "target")
    for path in (checkout / "target/nextest", checkout / "target/tmp"):
        if path.is_symlink() or path.is_file():
            path.unlink()
        elif path.is_dir():
            shutil.rmtree(path)


def build_directories(checkout):
    target = checkout / "target"
    real_directory(target)
    if target.resolve() != checkout.resolve() / "target":
        raise Unavailable(f"build directory is redirected: {target}")
    return [target] if target.exists() else []


def retained_bytes(checkout):
    paths = build_directories(checkout)
    if not paths:
        return 0
    result = subprocess.run(["du", "-skc", *paths], capture_output=True, check=True)
    return int(result.stdout.splitlines()[-1].split()[0]) * 1024


def space(cache, checkout):
    return retained_bytes(checkout), shutil.disk_usage(cache).free


def reset(checkout, reason):
    paths = build_directories(checkout)
    if paths:
        say(f"reset ({reason})")
    for path in paths:
        shutil.rmtree(path)


def linked_binary(path):
    return (not path.is_symlink() and not path.suffix
            and path.is_file() and path.stat().st_mode & 0o111)


def device_only_names(checkout):
    """A retention hint only. The runner always discovers and checks its own harness."""
    try:
        cases = device_tests.load(checkout)
    except (OSError, ValueError):
        return set()
    # Match the workspace selector. Empty and ignored-only targets still
    # link on CPU. Cargo selects a target name across all packages.
    def names(device):
        selected = device_tests.select(cases, "workspace", device=device)
        return {binary.partition("::")[2] for binary, _ in selected if "::" in binary and "/" not in binary}

    return {f"test-integration-test-{name}.json" for name in names(True) - names(False)}


def test_outputs(debug, device_only):
    """Evict device-only executables first, then other test units by age."""
    build = debug / "build"
    deps = debug / "deps"
    for directory in (build, deps):
        real_directory(directory)
    # Cargo 1.100 stores each unit's fingerprint and its complete outputs
    # together. Deleting a test-only unit triggers a fresh build of that test.
    for fingerprint in build.glob("*/*/fingerprint/test-*.json"):
        unit = fingerprint.parents[1]
        if unit.resolve() == unit and any(linked_binary(path) for path in (unit / "out").glob("*")):
            yield fingerprint.name not in device_only, unit.stat().st_mtime_ns, unit
    # Older stable Cargo stores linked executables in one dependencies directory.
    for path in deps.glob("*"):
        if linked_binary(path):
            yield True, path.stat().st_mtime_ns, path


def eviction_group(path):
    # A test under the older Cargo layout may have an adjacent symbol bundle.
    bundle = path.with_suffix(".dSYM")
    if (path.is_symlink() or path.is_file()) and (bundle.is_symlink() or bundle.is_dir()):
        return path, bundle
    return (path,)


def evict(group):
    for path in group:
        if path.is_symlink() or path.is_file():
            path.unlink()
        elif path.is_dir():
            shutil.rmtree(path)


def eviction_sizes(groups):
    paths = [path for group in groups for path in group]
    try:
        output = subprocess.check_output(["du", "-skl", *paths])
        rows = [line.split(b"\t", 1) for line in output.splitlines()]
        if [name for _, name in rows] == [os.fsencode(path) for path in paths]:
            return {path: int(blocks) * 1024 for path, (blocks, _) in zip(paths, rows)}
    except (OSError, subprocess.CalledProcessError, ValueError):
        pass
    return {}


def trim_tests(checkout, tests, retained):
    groups = [eviction_group(path) for path in tests]
    if not groups or retained <= CAP:
        return retained
    sizes = eviction_sizes(groups)
    for group in groups:
        evict(group)
        retained -= sum(sizes.get(path, 0) for path in group)
        # du -l counts every hard link, so the estimate can overstate the
        # recovery. Always check the real total before declaring the cap met.
        if not sizes or retained <= CAP:
            retained = retained_bytes(checkout)
            if retained <= CAP:
                return retained
    return retained_bytes(checkout)


def trim(checkout, retained):
    """Reclaim optional outputs before the common host build, under the lease."""
    target = checkout / "target"
    debug = target / "debug"
    # Incremental is off for verification. Prefer the common host/Wasm
    # libraries to example and test links.
    real_directory(debug)
    # Prefer retaining the native test links over rendered docs and the
    # optional Cargo products of Nextest setup scripts and test subprocesses.
    # Earlier probes stored a separate dependency graph per documented crate.
    # The game refusal drills now run only in workspace-tests.
    for path in (target / "game-rules-tests", target / "sdk-rustdoc", debug / "incremental",
                 debug / "examples", target / "doc", target / "nextest-cargo"):
        if retained > CAP and (path.exists() or path.is_symlink()):
            evict(eviction_group(path))
            retained = retained_bytes(checkout)
    if retained > CAP:
        ranked = sorted(test_outputs(debug, device_only_names(checkout)))
        retained = trim_tests(checkout, dict.fromkeys(path for _, _, path in ranked), retained)
    # Cross-target `.rmeta` trees (Wasm Clippy, the Windows type-check) go before the whole target.
    for path in (target / "wasm32-unknown-unknown", target / "x86_64-pc-windows-msvc", target):
        if retained <= CAP:
            break
        if path.exists() or path.is_symlink():
            evict(eviction_group(path))
            retained = retained_bytes(checkout)
    return retained


def enforce_retention(cache, checkout, retained, free):
    if free < FREE_FLOOR:
        reset(checkout, f"free-space floor, built={retained} bytes, available={free} bytes")
        return space(cache, checkout)
    if retained > CAP:
        built = retained
        retained = trim(checkout, retained)
        free = shutil.disk_usage(cache).free
        say(f"trimmed built={built} bytes to retained={retained} bytes, available={free} bytes")
    return retained, free


def admit_space(cache, checkout):
    retained, free = enforce_retention(cache, checkout, *space(cache, checkout))
    required = FREE_FLOOR + BUILD_HEADROOM
    if free < required and retained:
        reset(checkout, f"admission, retained={retained} bytes, available={free} bytes")
        retained, free = space(cache, checkout)
    if free < required:
        raise Unavailable(f"low free space, retained={retained} bytes, available={free} bytes, "
                          f"required={required} bytes")
    return retained, free


def finish(cache, checkout, incomplete, lease):
    try:
        clean_checkout(checkout, lease)
        retained, free = enforce_retention(cache, checkout, *space(cache, checkout))
        say(f"retained={retained} bytes, available={free} bytes")
        incomplete.unlink()
    except (Unavailable, OSError, subprocess.CalledProcessError, ValueError) as error:
        say(f"maintenance deferred to the next run ({error})")


def cache_lease(cache):
    fd = os.open(cache / "lock", os.O_CREAT | os.O_NOFOLLOW | os.O_RDWR, 0o600)
    lease = os.fdopen(fd, "r+b")
    try:
        fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError as error:
        lease.close()
        if isinstance(error, BlockingIOError):
            raise Unavailable("busy") from error
        raise
    return lease


def cached_check(root, env, common):
    check_environment(root, env)
    env = capacity_environment(common, env)
    state = common / "orchestrate"
    cache = state / CACHE_DIRECTORY
    checkout = cache / "checkout"
    if root == checkout or root.is_relative_to(cache):
        raise Unavailable("already in the cache checkout")
    commit = revision(root, common, relocate_water=True)
    for directory in (state, cache):
        real_directory(directory)
        directory.mkdir(exist_ok=True)

    with cache_lease(cache) as lease:
        lease_fds = (lease.fileno(), *verification_admission.inherited_fds())
        base = prepare_checkout(root, checkout, common, commit, lease_fds)
        incomplete = cache / "incomplete"
        if incomplete.exists():
            reset(checkout, "interrupted check or maintenance")
            incomplete.unlink()
        epoch = os.urandom(16).hex()
        incomplete.write_text(epoch)
        try:
            retained, free = admit_space(cache, checkout)
        except Unavailable:
            incomplete.unlink()
            raise
        say(f"{'warm' if retained else 'cold'} candidate={commit} base={base} "
            f"retained={retained} bytes, available={free} bytes")
        # The check inherits the lease. If the helper is interrupted, the
        # next caller still cannot clean up while the check is running.
        if MERGE_BUILD_OVERLAP:
            env["THRUM_MERGE_BUILD_OVERLAP"] = "1"
        cache_env = env | {"THRUM_MERGE_CACHE_FD": str(lease.fileno()),
                           "THRUM_MERGE_CACHE_LEASE": str(cache / "lock")}
        child = subprocess.Popen(COMMAND, cwd=checkout, env=verification_environment(checkout, cache_env),
                                 pass_fds=lease_fds)
        try:
            status = child.wait()
        except OSError as error:
            say(f"could not wait for the started check ({error})")
            return 1
        if status < 0:
            return 128 - status
    # The driver no longer holds its descriptor. If a surviving worker still
    # has the old open file description, a fresh exclusive lease is impossible.
    # A contender can also win this handoff. Its epoch then owns maintenance.
    try:
        with cache_lease(cache) as maintenance:
            if incomplete.is_file() and incomplete.read_text() == epoch:
                finish(cache, checkout, incomplete,
                       (maintenance.fileno(), *verification_admission.inherited_fds()))
    except (OSError, Unavailable, ValueError) as error:
        say(f"maintenance deferred to the next run ({error})")
    return status


def capacity_environment(common, env):
    return env | {"THRUM_MERGE_CAPACITY_DIR": str(common / "orchestrate" / "merge-test-capacity")}


def check():
    root = Path.cwd()
    env = dict(os.environ)
    env.pop("THRUM_MERGE_VERIFY", None)
    common = Path(os.fsdecode(git(root, "rev-parse", "--path-format=absolute",
                                 "--git-common-dir").rstrip(b"\n"))).resolve()
    try:
        return cached_check(root, env, common)
    except (Unavailable, OSError, subprocess.CalledProcessError, json.JSONDecodeError) as error:
        say(f"ordinary check in {root} ({error})")
    env.pop("THRUM_MERGE_BUILD_OVERLAP", None)
    os.execve(COMMAND[0], COMMAND, verification_environment(root, capacity_environment(common, env)))


def main(command=None):
    return merge_check_archive.run(command or [sys.executable, str(Path(__file__).resolve()), "--check"])


if __name__ == "__main__":
    sys.exit(check() if sys.argv[1:] == ["--check"] else main())
