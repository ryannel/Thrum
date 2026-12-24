#!/usr/bin/env python3
"""Prove the SDK's distributable package, registry games and reference on their targets.

It cannot pass today. It drives the features and patch tables that a game's manifest had before a game named one crate,
and slice 7 of docs/plans/next/deliver.md puts `./dev release` in its place."""

import argparse
from contextlib import contextmanager
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import tarfile
import tempfile
import tomllib

import background_launch
from repo_check import published_closure
from sdk_outside_game import (ROOT, fixed_native, isolated_path, leased, mac_window,
                              process, ready_window, run, steering, wait_for)
from sdk_publish_registry import serve, package_index
from rust_compiler import CHANNEL

EVIDENCE = ROOT / ".orchestrate/evidence/GAME-SDK/WP24"
WORK = ROOT / "tmp/wp24-proof"
CARGO = ["rustup", "run", CHANNEL, "cargo"]
WASM = "wasm32-unknown-unknown"
HOST = "aarch64-apple-darwin"
PINS = {"metal-shader-passthrough", "metal-pipeline-archive"}


def save(folder, name, data):
    (folder / name).write_text(json.dumps(data, indent=2, sort_keys=True) + "\n")


def cargo_metadata(log, command, folder, env=None):
    combined = run(log, command, folder, env)
    # Cargo emits index and fetch diagnostics to stderr. The proof log keeps
    # them alongside the one-line metadata document from stdout.
    return json.loads(next(line for line in combined.splitlines() if line.startswith('{"packages":')))


def closure(log):
    policy = tomllib.loads((ROOT / ".config/architecture.toml").read_text())
    roots = policy["published_manifests"]["roots"]
    metadata = cargo_metadata(log, [*CARGO, "metadata", "--offline", "--locked",
                                    "--no-deps", "--format-version", "1"], ROOT)
    workspace = {p["name"]: p for p in metadata["packages"]}
    included = published_closure(workspace, roots)
    ordered = []
    remaining = set(included)
    while remaining:
        ready = sorted(name for name in remaining if not any(
            d["name"] in remaining for d in workspace[name]["dependencies"]
            if d.get("path") and d.get("kind") != "dev"))
        if not ready:
            raise RuntimeError(f"workspace release closure is cyclic: {remaining}")
        ordered.extend(ready)
        remaining.difference_update(ready)
    return workspace, ordered, workspace[roots[0]]["version"], roots[0]


def check_archive(archive, name, version, workspace, internal):
    assert archive.stat().st_size < 10_000_000, archive
    with tarfile.open(archive, "r:gz") as tar:
        manifest = tomllib.loads(tar.extractfile(f"{archive.stem}/Cargo.toml").read().decode())
        assert manifest["package"]["name"] == name
        assert manifest["package"]["version"] == version
        assert manifest["package"]["publish"] is False
        if internal:
            readme = manifest["package"]["readme"]
            assert isinstance(readme, str), (archive, readme)
            body = tar.extractfile(f"{archive.stem}/{readme}").read().decode()
            opening = next(line for line in body.splitlines() if line.strip() and not line.startswith("#"))
            assert opening.startswith("An internal part of [Thrum]("), (archive, opening)
        for scope in [manifest, *manifest.get("target", {}).values()]:
            for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
                for alias, spec in scope.get(kind, {}).items():
                    spec = {"version": spec} if isinstance(spec, str) else spec
                    assert not {"git", "path"} & spec.keys(), (archive, alias, spec)
                    if spec.get("package", alias) in workspace:
                        assert spec["version"] == f"={version}", (archive, alias, spec)
        assert not any(n.split("/")[1:2] in (["tests"], ["test-fixtures"], ["examples"])
                       for n in tar.getnames())


def stage_args(index):
    return ["--config", 'source.crates-io.replace-with="wp24-packaging"',
            "--config", f'source.wp24-packaging.registry="{index}/package/"']


def make_archives(log, scratch, index, packages, version, workspace, source_id, sdk):
    assert tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["publish"] is False
    output = scratch / "package"
    output.mkdir(exist_ok=True)
    if not (scratch / "packaged").is_file() or (scratch / "packaged").read_text() != source_id:
        for old in output.glob("*.crate"):
            old.unlink()
        for name in packages:
            run(log, [*CARGO, "package", "--no-verify", "--no-metadata", "--allow-dirty",
                      "--target-dir", scratch, *stage_args(index), "-p", name], ROOT)
        (scratch / "packaged").write_text(source_id)
    archives = {name: output / f"{name}-{version}.crate" for name in packages}
    assert set(output.glob("*.crate")) == set(archives.values())
    for name, archive in archives.items():
        check_archive(archive, name, version, workspace, internal=name not in (sdk, "thrum-cli"))
    return archives


def unpack(archives, destination):
    destination.mkdir(exist_ok=True)
    for archive in archives.values():
        with tarfile.open(archive, "r:gz") as tar:
            tar.extractall(destination, filter="data")


def normal_env(scratch):
    toolchain = Path(subprocess.check_output(
        ["rustup", "which", "--toolchain", CHANNEL, "rustc"], text=True).strip()).parent
    return dict(os.environ, RUSTC=str(toolchain / "rustc"),
                PATH=str(toolchain) + os.pathsep + os.environ["PATH"],
                CARGO_TARGET_DIR=str(scratch / "built"),
                CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_DEV_STRIP="none", CARGO_PROFILE_TEST_DEBUG="0", CARGO_PROFILE_TEST_STRIP="none",
                CARGO_INCREMENTAL="0", CLANG_MODULE_CACHE_PATH=str(scratch / "clang"),
                CARGO_REGISTRIES_CRATES_IO_PROTOCOL="sparse")


def package(log, scratch, archives, index, workspace, packages, evidence):
    rows = []
    with tempfile.TemporaryDirectory(prefix="thrum-package-") as outside:
        extracted = Path(outside).resolve()
        unpack(archives, extracted)
        for name, archive in archives.items():
            crate = extracted / archive.stem
            run(log, ["cargo", "build", "--locked", *stage_args(index)], crate, normal_env(scratch))
            consumers = [other for other in packages if any(
                dep["name"] == name and dep.get("path") and dep["kind"] != "dev"
                for dep in workspace[other]["dependencies"])]
            rows.append({"crate": name, "bytes": archive.stat().st_size,
                         "needed_by": consumers,
                         "sha256": package_index(archive, False)["cksum"]})
    save(evidence, "packaged-list.json", rows)


def docs(log, scratch, archives, index, sdk):
    with tempfile.TemporaryDirectory(prefix="thrum-docs-") as outside:
        dest = Path(outside).resolve()
        unpack({sdk: archives[sdk]}, dest)
        crate = dest / archives[sdk].stem
        config = tomllib.loads((crate / "Cargo.toml").read_text())["package"]["metadata"]["docs"]["rs"]
        features = ",".join(config["features"])
        env = dict(normal_env(scratch), RUSTC_BOOTSTRAP="thrum")
        for target in [config["default-target"], *config["targets"]]:
            # On this Mac the host build scripts still need their host linker.
            # Deny the target C compiler (which would find Xcode automatically),
            # so the whole docs.rs target graph must work without any target C.
            docs_env = dict(env, DOCS_RS="1", **{f"CC_{target.replace('-', '_')}": "/usr/bin/false"})
            with log.open("a") as sink:
                sink.write(f"\nDOCS_RS=1; target C compiler disabled for {target}\n")
            result = run(log, ["cargo", "rustdoc", "--locked", *stage_args(index), "--lib",
                               "--target", target, "--features", features, "--",
                               *config["rustdoc-args"], "-D", "warnings"], crate, docs_env)
            assert not re.search(r"(?m)^(warning|error):", result), result
            content = (scratch / "built" / target / "doc/thrum/index.html").read_text()
            assert sdk in content and "cargo install thrum-cli" in content
            game = (scratch / "built" / target / "doc/thrum/struct.Game.html").read_text()
            assert 'Available on <strong>crate feature <code>play</code></strong>' in game
        run(log, ["cargo", "test", "--doc", "--locked", *stage_args(index), "--features", features],
            crate, env)


def sandbox(log, folder, mirror, env):
    gitdir = Path(subprocess.check_output(["git", "rev-parse", "--path-format=absolute",
                                          "--git-common-dir"], cwd=ROOT, text=True).strip()).resolve()
    # Orchestrate's verifier lives under the shared Git directory. Within
    # either tree the only readable content is the independent pin mirror.
    # Cargo can inspect ancestor metadata when canonicalizing mirror paths.
    profile = folder / "checkout-denied.sb"
    checkout, shared, allowed = (json.dumps(str(path.resolve())) for path in (ROOT, gitdir, mirror))
    profile.write_text(
        "(version 1)\n(allow default)\n"
        "(deny file-read-data (require-all\n"
        f"  (require-any (subpath {checkout}) (subpath {shared}))\n"
        f"  (require-not (subpath {allowed}))))\n")
    isolate = ["/usr/bin/sandbox-exec", "-f", profile]
    for protected in (ROOT / "crates/thrum/Cargo.toml", gitdir / "HEAD"):
        assert protected.is_file(), protected
        denied = run(log, [*isolate, "/bin/cat", protected], folder, env, expect=1)
        assert "Operation not permitted" in denied, denied
    # Positive control through the same sanitized PATH used by cargo install.
    run(log, [*isolate, "cargo", "--version"], folder, env)
    return isolate


@contextmanager
def installed(log, scratch, index, version, revision):
    mirror = scratch / "metal-pin.git"
    if not mirror.is_dir():
        with tempfile.TemporaryDirectory(prefix="pin-", dir=scratch) as staged:
            bare = Path(staged) / "mirror.git"
            run(log, ["git", "init", "--bare", bare], scratch)
            run(log, ["git", "fetch", "--depth=1", ROOT.as_uri(), revision], bare)
            run(log, ["git", "update-ref", "HEAD", revision], bare)
            bare.rename(mirror)
    assert not (mirror / "objects/info/alternates").exists()
    assert run(log, ["git", "rev-parse", "HEAD"], mirror).strip() == revision
    # Cargo searches for .cargo files from both the game and the generated
    # rules crate under its target directory. Keep both outside the checkout.
    with tempfile.TemporaryDirectory(prefix="thrum-wp24-maker-", dir="/private/tmp") as temporary:
        folder = Path(temporary)
        env = isolated_path(folder)
        bindgen = shutil.which("wasm-bindgen")
        if bindgen:
            (folder / "path/wasm-bindgen").symlink_to(bindgen)
        env.update(CARGO_TARGET_DIR=str(folder / "built"),
                   CARGO_BUILD_BUILD_DIR=str(folder / "built"),
                   CARGO_PROFILE_TEST_DEBUG="0",
                   CARGO_REGISTRIES_WP24_INDEX=index + "/release/",
                   THRUM_REGISTRY="wp24", THRUM_SOURCE_URL=mirror.as_uri(),
                   TMPDIR=str(folder))
        isolate = sandbox(log, folder, mirror, env)
        prefix = folder / "installed"
        run(log, [*isolate, "cargo", "install", "--debug", "--locked", *stage_args(index), "--registry", "wp24",
                  "--version", f"={version}", "--root", prefix, "thrum-cli"], folder, env)
        binary = prefix / "bin/thrum"
        assert os.fsencode(ROOT / "crates") not in binary.read_bytes()
        wrapper = folder / "thrum"
        command = shlex.join(map(str, [*isolate, binary]))
        wrapper.write_text(f'#!/bin/sh\nexec {command} "$@"\n')
        wrapper.chmod(0o755)
        run(log, [wrapper, "new", "first", "--template", "2d"], folder, env)
        game = folder / "first"
        yield wrapper, game, env, isolate


def sources(log, output, game, env, isolate, packages, sdk, version, target, pinned):
    data = cargo_metadata(log, [*isolate, "cargo", "metadata", "--locked", "--format-version", "1",
                                "--filter-platform", target], game, env)
    index_url = env["CARGO_REGISTRIES_WP24_INDEX"]
    engine = set(packages)
    by_id = {p["id"]: p for p in data["packages"]}
    selected = [by_id[n["id"]] for n in data["resolve"]["nodes"]]
    records = {p["name"] + "@" + p["version"]: p["source"] for p in selected}
    assert sdk + "@" + version in records
    for p in selected:
        name, source = p["name"], p["source"]
        if name == "first":
            assert source is None
        elif name in engine:
            assert source in (index_url, "registry+" + index_url) and p["version"] == version, p
        elif pinned and name in ("wgpu-core", "wgpu-hal") and source and source.startswith("git+"):
            assert source.startswith("git+" + env["THRUM_SOURCE_URL"]), p
        else:
            assert source and source.startswith(("registry+", "sparse+")), p
    if pinned and target == HOST:
        assert all(records[n + "@30.0.1"].startswith("git+") for n in ("wgpu-core", "wgpu-hal"))
    save(output, "sources.json", records)


def native(log, output, tool, game, env, pinned):
    # The window reads capture requests from the maker's folder. Retain the
    # captures only after the sandboxed game has stopped using the handoff.
    output.mkdir(parents=True, exist_ok=True)
    capture = game.parent / f"native-{output.parent.name}-{output.name}"
    capture.mkdir()
    live_log = output / "tool.log"
    # The sandboxed tool cannot read the checkout, so the build log lives in the capture folder.
    builds = capture / "lease-builds.jsonl"
    try:
        journal = capture / "window.jsonl"
        # Package, install and test run before native(), and leased() builds the game before its
        # lease: only the window holds the display.
        with leased(env, tool, game, builds=builds) as window_env, \
                mac_window(live_log, tool, dict(window_env, THRUM_WINDOW_REPORT=str(journal)), game, capture) as player:
            lease = background_launch.display_metadata(window_env)
            pid = ready_window(live_log, capture, player)
            before, moved = steering(capture, player, "ship")
            assert moved["world"]["pose"][0] > before["world"]["pose"][0] + 0.1
            rows = (capture / "pid.txt").read_text().splitlines()
            capabilities = json.loads(next(row.removeprefix("capabilities ") for row in rows
                                           if row.startswith("capabilities ")))
            assert capabilities["backend"] == "Metal" and "Apple M3 Max" in capabilities["adapter"]
            assert set(capabilities["admitted"]) & PINS == (PINS if pinned else set())
            save(capture, "capabilities.json", capabilities)
            fixed_native(log, game, window_env, pid, capture / "fixed", "registry ship", moved, "D")
        if lease:
            rows = [json.loads(row) for row in journal.read_text().splitlines()]
            shown, submitted = (next(row for row in rows if row["event"] == event)
                                for event in ("game", "first_submission"))
            assert shown["number"] == submitted["number"] and shown["time"] <= submitted["time"]
            assert shown["ordered"] and submitted["visible"], (shown, submitted)
            assert all(row["pid"] == pid and row["display"] == lease["display_id"]
                       and not row["active"] and not row["key"] and row["policy"] == 1
                       and row["event"] != "became_key" for row in rows), rows
            save(capture, "display.json", lease)
    finally:
        shutil.copytree(capture, output, dirs_exist_ok=True)


def chrome(log, output, tool, game, env, scratch):
    live_log = output / "tool.log"
    with process(live_log, [tool, "run", "--web"], game, env) as server:
        def address():
            if server.poll() is not None:
                raise RuntimeError(f"server exited, see {live_log}")
            return next((line.split("=", 1)[1] for line in live_log.read_text().splitlines()
                         if line.startswith("THRUM_GAME_URL=http://127.0.0.1:")), None)
        url = wait_for(address, "tool's loopback URL", timeout=480)
        profile = Path(tempfile.mkdtemp(prefix="chrome-", dir=scratch))
        try:
            run(log, ["/usr/bin/caffeinate", "-d", "-i", "node",
                      ROOT / "scripts/sdk_outside_chrome.mjs", url, output, "publish-2d", profile], ROOT)
        finally:
            shutil.rmtree(profile)


def web_binding(log, game, env, isolate):
    # Fresh registry consumers may resolve a newer compatible release than the
    # workspace lockfile. Install the generator matching this game's resolution.
    resolved = cargo_metadata(log, [*isolate, "cargo", "metadata", "--format-version", "1",
                                    "--filter-platform", WASM], game, env)
    (version,) = {p["version"] for p in resolved["packages"] if p["name"] == "wasm-bindgen"}
    binaries = game.parent / "path"
    command = binaries / "wasm-bindgen"
    if command.is_file() and run(log, [command, "--version"], game, env).split()[1] == version:
        return
    install = WORK / "binding-generators" / version
    binary = install / "bin/wasm-bindgen"
    if not binary.is_file():
        install.mkdir(parents=True, exist_ok=True)
        setup = dict(normal_env(WORK), CARGO_TARGET_DIR=str(WORK / "binding-generators/build"))
        run(log, ["cargo", "install", "--locked", "--debug", "--version", f"={version}",
                  "--root", install, "--bin", "wasm-bindgen", "wasm-bindgen-cli"], WORK, setup)
    command.unlink(missing_ok=True)
    # The cache is outside this candidate's scratch and is not readable
    # from the sandbox. Stage the matching standalone binary in the maker.
    shutil.copy2(binary, command)


def exercise(log, scratch, index, packages, version, sdk, revision, target, evidence):
    with installed(log, scratch, index, version, revision) as (tool, game, env, isolate):
        manifest = game / "Cargo.toml"
        pinned = manifest.read_text()
        portable = pinned.split("[patch.crates-io]")[0].replace(', features = ["pinned-metal"]', '')
        assert len(tomllib.loads(pinned)["patch"]["crates-io"]) == 2
        assert list(tomllib.loads(portable)["dependencies"]) == [sdk]
        assert "patch" not in tomllib.loads(portable)
        for name, body in [("pinned", pinned), ("portable", portable)]:
            output = evidence / ("mac-" if target == HOST else "web-") / name
            if output.exists():
                shutil.rmtree(output)
            output.mkdir(parents=True)
            manifest.write_text(body)
            (output / "Cargo.toml").write_text(body)
            assert tomllib.loads(body)["dependencies"][sdk]["version"] == version
            if target == WASM:
                web_binding(log, game, env, isolate)
            check = run(log, [tool, "check"], game, env)
            assert ("pinned-metal backend" if name == "pinned" else "portable backend") in check
            sources(log, output, game, env, isolate, packages, sdk, version, target, name == "pinned")
            shutil.copyfile(game / "Cargo.lock", output / "Cargo.lock")
            if target == HOST:
                args = ["--no-default-features"] if name == "portable" else []
                run(log, [*isolate, "cargo", "test", "--locked", *args], game, env)
                native(log, output, tool, game, env, name == "pinned")
            else:
                chrome(log, output, tool, game, env, scratch)
        feature_only = pinned.split("[patch.crates-io]")[0]
        if target == HOST:
            recover_native_pin(log, tool, game, env, isolate, pinned, feature_only, evidence)
            workspace_backends(log, tool, game, env, isolate, pinned, portable, sdk, version, evidence)
        else:
            # Browser-only makers can keep the feature without carrying a Mac patch.
            output = evidence / "web-" / "feature-only"
            if output.exists():
                shutil.rmtree(output)
            output.mkdir()
            manifest.write_text(feature_only)
            (output / "Cargo.toml").write_text(feature_only)
            (game / "Cargo.lock").unlink()
            web_binding(log, game, env, isolate)
            sources(log, output, game, env, isolate, packages, sdk, version, WASM, pinned=False)
            chrome(log, output, tool, game, env, scratch)


def recover_native_pin(log, tool, game, env, isolate, pinned, feature_only, evidence):
    manifest = game / "Cargo.toml"
    lock = game / "Cargo.lock"
    recovery = evidence / "mac-" / "recovery"
    recovery.mkdir(exist_ok=True)
    (recovery / "Cargo.toml").write_text(feature_only)
    cargo = [*isolate, "cargo"]
    # Hold the compatible released core that exposed the transition bug.
    run(log, [*cargo, "update", "-p", "wgpu-core", "--precise", "30.0.2"], game, env)
    previous = lock.read_bytes()
    (recovery / "portable.Cargo.lock").write_bytes(previous)
    manifest.write_text(feature_only)
    refused = run(log, [tool, "check"], game, env, expect=1)
    assert "pinned-metal requires both wgpu patches" in refused
    assert pinned.split("[patch.crates-io]")[1].strip() in refused
    assert "failed to select a version for `wgpu-core`" in refused
    assert lock.read_bytes() == previous
    manifest.write_text(pinned)
    refused = run(log, [tool, "check"], game, env, expect=1)
    assert "cargo update -p wgpu-core --precise 30.0.1" in refused
    assert lock.read_bytes() == previous
    run(log, [*cargo, "update", "-p", "wgpu-core", "--precise", "30.0.1"], game, env)
    assert "pinned-metal backend" in run(log, [tool, "check"], game, env)
    new = lock.read_bytes()
    (recovery / "pinned.Cargo.lock").write_bytes(new)
    records = lambda data: {p["name"]: p for p in tomllib.loads(data.decode())["package"]}
    before, after = records(previous), records(new)
    assert before["serde"] == after["serde"]
    for name in ("wgpu-core", "wgpu-hal"):
        assert after[name]["source"].startswith("git+" + env["THRUM_SOURCE_URL"])


def workspace_backends(log, tool, game, env, isolate, pinned, portable, sdk, version, evidence):
    """Keep the request constant, then move it between Cargo dependency roles."""
    portable = portable.replace("[workspace]\n\n", "")
    root = game.parent
    workspace = root / "Cargo.toml"
    base = '[workspace]\nresolver = "3"\nmembers = ["first", "metal-helper"]\n'
    patches = "[patch.crates-io]" + pinned.split("[patch.crates-io]")[1]
    helper = root / "metal-helper"
    (helper / "src").mkdir(parents=True)
    (helper / "src/lib.rs").touch()
    helper_manifest = (
        '[package]\nname = "metal-helper"\nversion = "0.1.0"\nedition = "2024"\n'
        f'[dependencies]\n{sdk} = {{ version = "{version}", registry = "wp24", '
        'default-features = false, features = ["pinned-metal"] }\n'
    )
    (helper / "Cargo.toml").write_text(helper_manifest)
    output = evidence / "mac-" / "workspace"
    if output.exists():
        shutil.rmtree(output)
    output.mkdir()
    (output / "helper.Cargo.toml").write_text(helper_manifest)
    (output / "portable.Cargo.toml").write_text(portable)
    (output / "workspace-patched.Cargo.toml").write_text(base + patches)
    (output / "workspace-released.Cargo.toml").write_text(base)
    manifest = game / "Cargo.toml"
    manifest.write_text(portable)
    (game / "Cargo.lock").unlink()
    workspace.write_text(base + patches)
    assert "portable backend" in run(log, [tool, "check"], game, env)
    cargo = [*isolate, "cargo"]
    for member in ("first", "metal-helper"):
        tree = run(log, [*cargo, "tree", "--locked", "-p", member, "--target", HOST, "--edges",
                         "normal", "--invert", sdk, "--depth", "0", "--format", "{f}"], game, env)
        assert any("pinned-metal" in line.split(",") for line in tree.splitlines()) == (
            member == "metal-helper"), tree
    native(log, output / "patched-window", tool, game, env, pinned=False)

    workspace.write_text(base)
    (root / "Cargo.lock").unlink()
    assert "portable backend" in run(log, [tool, "check"], game, env)
    # A test-only edge still doesn't affect the game binary on resolver 3.
    edge = 'metal-helper = { path = "../metal-helper" }\n'
    manifest.write_text(portable + "\n[dev-dependencies]\n" + edge)
    (output / "dev-edge.Cargo.toml").write_text(manifest.read_text())
    assert "portable backend" in run(log, [tool, "check"], game, env)
    # Make the same helper an ordinary dependency. The game has not added
    # pinned-metal to its own SDK line, but its build now activates it.
    manifest.write_text(portable.rstrip() + "\n" + edge)
    (output / "normal-edge.Cargo.toml").write_text(manifest.read_text())
    refused = run(log, [tool, "check"], game, env, expect=1)
    assert "pinned-metal requires both wgpu patches" in refused
    assert patches.split("\n", 1)[1].strip() in refused
    workspace.write_text(base + patches)
    (root / "Cargo.lock").unlink()
    assert "pinned-metal backend" in run(log, [tool, "check"], game, env)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("check", choices=["package", "mac-metal", "chrome-webgpu", "docs"])
    parser.add_argument("--output", type=Path, default=EVIDENCE, help="directory for the proof records")
    args = parser.parse_args()
    # mac-metal leases a display around each window only, in native().
    prove(args.check, args.output.resolve())


def prove(check, evidence):
    evidence.mkdir(parents=True, exist_ok=True)
    WORK.mkdir(parents=True, exist_ok=True)
    log = evidence / (check + ".log")
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    diff = subprocess.check_output(["git", "diff", "HEAD", "--binary"], cwd=ROOT)
    source_id = revision + ":" + hashlib.sha256(diff).hexdigest()
    log.write_text(f"Commit {revision}\nProof input {source_id}\n")
    workspace, names, version, sdk = closure(log)
    scratch = WORK / revision
    scratch.mkdir(exist_ok=True)
    (scratch / "package").mkdir(exist_ok=True)
    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    # A revision keeps one registry identity across the named proofs. Separate
    # revisions have independent archives, ports and target directories.
    with (scratch / "registry.lock").open("a") as lease:
        fcntl.flock(lease, fcntl.LOCK_EX)
        port_file = scratch / "registry-port"
        port = int(port_file.read_text()) if port_file.is_file() else 0
        with serve(cargo_home, scratch / "package", version, port) as index:
            port_file.write_text(index.rsplit(":", 1)[1])
            archives = make_archives(log, scratch, index, names, version, workspace, source_id, sdk)
            if check == "package":
                package(log, scratch, archives, index, workspace, names, evidence)
            elif check == "docs":
                docs(log, scratch, archives, index, sdk)
            else:
                target = HOST if check == "mac-metal" else WASM
                exercise(log, scratch, index, names, version, sdk, revision, target, evidence)
    print(f"{check} passed at {revision}; {os.path.relpath(log, ROOT)}")


if __name__ == "__main__":
    main()
