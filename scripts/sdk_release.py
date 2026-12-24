#!/usr/bin/env python3
"""Make a release of the SDK on this Mac: the two crates a registry holds, and the engines and the tool already compiled.

    python3 scripts/sdk_release.py <folder>

The folder gets `thrum-<version>.crate`, `thrum-cli-<version>.crate` and `downloads/`. Nothing leaves this Mac.
`scripts/sdk_arrival.py <folder>` then plays a person who installs it.

The source is copied out of the checkout first, and everything is compiled from the copy with a home folder beside it,
so no file names a person's folder. The copy holds what the engine and its tool are compiled from and no more: no game,
no example, no test. Slice 7 of docs/plans/next/deliver.md puts `./dev release` around this, with its inspections."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tomllib

from repo_check import published_closure
from rust_compiler import CHANNEL

ROOT = Path(__file__).resolve().parents[1]
WORK = Path("/private/tmp/thrum-release")
# Where a release's files will be, once the owner has chosen a home for them.
DOWNLOADS = "https://github.com/ryannel/Thrum/releases/download/v{version}"
COMPUTER = "aarch64-apple-darwin"
SETS = {"dev": "Making", "ship": "Shipping"}
# Folders of a package that nothing a game uses is compiled from.
BESIDE = {"tests", "test-fixtures", "benches", "examples", "named"}
# Tables of a manifest for programs and packages that stay behind.
DROPPED = re.compile(r"\[\[(test|bench|example)\]\]|\[(target\..*\.)?dev-dependencies\]|\[profile\.(test|long-tests|dev\.package\.thrum-).*\]")


def run(command, folder, env=None, **options):
    done = subprocess.run([str(word) for word in command], cwd=folder, env=env, text=True, capture_output=True, **options)
    if done.returncode:
        raise SystemExit(f"{' '.join(map(str, command))}\n{done.stdout[-4000:]}{done.stderr[-8000:]}")
    return done.stdout


def tables(text):
    """A manifest's tables, each with the comment above it."""
    parts, comment = [[]], []
    for line in text.splitlines(keepends=True):
        if line.startswith("#") or not line.strip():
            comment.append(line)
            continue
        if line.startswith("["):
            parts.append([])
        parts[-1] += [*comment, line]
        comment = []
    return ["".join(part) for part in parts if part]


def heading(table):
    return next((line.split("#")[0].strip() for line in table.splitlines() if line.startswith("[")), "")


def package_manifest(text, folder):
    """A package's manifest without its tests, and without programs whose source stays behind."""
    kept = []
    for table in tables(text):
        if DROPPED.fullmatch(heading(table)):
            continue
        if heading(table) == "[[bin]]" and not (folder / tomllib.loads(table)["bin"][0]["path"]).is_file():
            continue
        kept.append(table)
    return "".join(kept)


def workspace_manifest(text, members):
    kept = []
    for table in tables(text):
        if DROPPED.fullmatch(heading(table)):
            continue
        if heading(table) == "[workspace]":
            table = re.sub(r"(?m)^members = .*$", f"members = {json.dumps(sorted(members))}", table)
            table = re.sub(r"(?m)^default-members = .*\n", "", table)
        kept.append(table)
    return "".join(kept)


def freeze(source):
    """Copy what the engine and its tool are compiled from, and return the revision it is."""
    cargo = ["rustup", "run", CHANNEL, "cargo"]
    metadata = json.loads(run([*cargo, "metadata", "--offline", "--locked", "--no-deps", "--format-version", "1"], ROOT))
    packages = {package["name"]: package for package in metadata["packages"]}
    closure = published_closure(packages, ["thrum-engine", "thrum-cli"])
    folders = {Path(packages[name]["manifest_path"]).parent.relative_to(ROOT) for name in closure}
    vendored = {Path(patch["path"]) for patch in
                tomllib.loads((ROOT / "Cargo.toml").read_text())["patch"]["crates-io"].values()}
    listed = run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--",
                  *folders, *vendored], ROOT)
    for name in map(Path, filter(None, listed.split("\0"))):
        owner = max((folder for folder in folders if name.is_relative_to(folder)), key=lambda f: len(f.parts), default=None)
        inside = name.relative_to(owner).parts if owner else name.parts
        tests = owner and ("tests" in inside or name.name == "tests.rs" or name.parts[-2:-1] == ("bin",))
        if owner and inside[0] in BESIDE or tests or not (ROOT / name).exists():
            continue
        copy(ROOT / name, source / name)
    # A few of the engine's own files are compiled out of a folder that stays behind.
    for file in source.rglob("*.rs"):
        for name in re.findall(r'include_(?:bytes|str)!\(\s*"([^"]+)"', file.read_text()):
            wanted = Path(os.path.normpath(file.parent / name))
            if not wanted.exists() and (ROOT / wanted.relative_to(source)).is_file():
                copy(ROOT / wanted.relative_to(source), wanted)
    for folder in folders:
        manifest = source / folder / "Cargo.toml"
        manifest.write_text(package_manifest(manifest.read_text(), source / folder))
    root = (ROOT / "Cargo.toml").read_text()
    (source / "Cargo.toml").write_text(workspace_manifest(root, map(str, folders)))
    shutil.copy(ROOT / "rust-toolchain.toml", source)
    shutil.copy(ROOT / "LICENSE", source)
    # Cargo drops what the copy does not use and changes no version.
    shutil.copy(ROOT / "Cargo.lock", source)
    run([*cargo, "metadata", "--offline", "--format-version", "1"], source)
    shutil.copy(source / "Cargo.lock", source / "tools/thrum-cli/support/engine.lock")
    revision = run(["git", "rev-parse", "HEAD"], ROOT).strip()
    (source / "revision.txt").write_text(revision + "\n")


def contents(folder, but):
    """Stands for all files of a folder but those in one folder of it."""
    every = hashlib.sha256()
    for file in sorted(folder.rglob("*")):
        name = file.relative_to(folder)
        if file.is_file() and name.parts[0] != but and name.name != "revision.txt":
            every.update(f"{name} {hashlib.sha256(file.read_bytes()).hexdigest()}\n".encode())
    return every.hexdigest()


def copy(file, to):
    """Copy a file, and what a link leads to in place of the link."""
    to.parent.mkdir(parents=True, exist_ok=True)
    if file.is_dir():
        for inner in file.resolve().rglob("*"):
            if inner.is_file():
                copy(inner, to / inner.relative_to(file.resolve()))
    else:
        shutil.copyfile(file, to)


def clone(folder, to):
    """Copy a folder without using the disk for it twice."""
    if not to.is_dir():
        to.parent.mkdir(parents=True, exist_ok=True)
        run(["cp", "-Rc", folder, to], ROOT)


def account(work):
    """An environment with a home beside the source, the right Rust and this Mac's downloaded crates."""
    home = work / "account"
    own = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    for name in ("cache", "index"):
        clone(own / "registry" / name, home / ".cargo/registry" / name)
    (home / ".cargo/config.toml").write_text("[net]\noffline = true\n")
    rust = Path(run(["rustup", "which", "--toolchain", CHANNEL, "rustc"], ROOT).strip()).parents[1]
    toolchain = home / ".rustup/toolchains" / rust.name
    clone(rust, toolchain)
    # With Rust's own source beside it, a compiler names that source by its path here.
    shutil.rmtree(toolchain / "lib/rustlib/src", ignore_errors=True)
    env = {"HOME": home, "CARGO_HOME": home / ".cargo", "RUSTUP_HOME": home / ".rustup", "THRUM_HOME": work / "engines",
           "TMPDIR": work / "scratch", "PATH": f"{toolchain}/bin:/usr/bin:/bin:/usr/sbin:/sbin",
           "RUSTC": toolchain / "bin/rustc", "THRUM_BUILD": "source"}
    env["TMPDIR"].mkdir(exist_ok=True)
    for name in ("RUSTC_WRAPPER", "CARGO_BUILD_JOBS", "SCCACHE_DIR"):
        if os.environ.get(name):
            env[name] = os.environ[name]
    return {name: str(value) for name, value in env.items()}


def pack(folder, archive, xz=False):
    """Pack a folder so that the same files make the same archive."""
    def plain(entry):
        entry.uid = entry.gid = 0
        entry.uname = entry.gname = ""
        # Cargo asks a build script again about a file that is newer than its last answer.
        entry.mtime = 86400
        entry.mode = 0o755 if entry.isdir() or entry.mode & 0o100 else 0o644
        return entry
    packer = ["xz", "-9", "-T0", "-c"] if xz else ["zstd", "-19", "-T0", "-q", "-c"]
    with archive.open("wb") as to:
        with subprocess.Popen(packer, stdin=subprocess.PIPE, stdout=to) as packed:
            with tarfile.open(fileobj=packed.stdin, mode="w|", format=tarfile.PAX_FORMAT) as tar:
                for name in sorted(folder.rglob("*")):
                    tar.add(name, name.relative_to(folder), recursive=False, filter=plain)
        if packed.returncode:
            raise SystemExit(f"{packer[0]} could not pack {folder}")


def crate(name, folder, out, env):
    """Have Cargo pack a folder as the crate it would publish."""
    env = {key: value for key, value in env.items() if key != "CARGO_NET_OFFLINE"}
    run(["cargo", "package", "--no-verify", "--allow-dirty", "--offline", "--target-dir", WORK / "packed"], folder, env)
    made, = (WORK / "packed/package").glob(f"{name}-[0-9]*.crate")
    shutil.copy(made, out)
    size = made.stat().st_size
    if size > 9_000_000:
        raise SystemExit(f"{made.name} is {size} bytes, and a registry takes 10 MB")
    return out / made.name


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("folder", type=Path, help="where to put the release")
    parser.add_argument("--again", action="store_true", help="compile only what changed since the last run")
    options = parser.parse_args()
    out = options.folder.resolve()
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    if not options.again:
        shutil.rmtree(WORK, ignore_errors=True)
    downloads = out / "downloads"
    downloads.mkdir(parents=True, exist_ok=True)
    # sdk_arrival.py keeps a folder of its own there.
    for old in [*downloads.glob("thrum-*"), *out.glob("*.crate")]:
        old.unlink()

    # The crate as a person gets it, but for the list of downloads.
    package = WORK / "thrum"
    shutil.rmtree(package, ignore_errors=True)
    freeze(package / "source")
    # An engine is a whole to the code that makes it, which compiles no version twice.
    same = contents(package / "source", "tools")
    kept = WORK / "engines.sha256"
    if not kept.is_file() or kept.read_text() != same:
        shutil.rmtree(WORK / "engines", ignore_errors=True)
    kept.write_text(same)
    for name in run(["git", "ls-files", "--cached", "--others", "--exclude-standard", "crates/sdk"], ROOT).split():
        copy(ROOT / name, package / Path(name).relative_to("crates/sdk"))
    env = account(WORK)
    compiler = run(["rustc", "-vV"], WORK, env).splitlines()
    says = [f"engine {version}", f"rust {CHANNEL}", *(f"compiler {line}" for line in compiler),
            f"downloads {DOWNLOADS.format(version=version)}"]
    (package / "release.txt").write_text("\n".join(says) + "\n")
    for manifest in [*(package / "source").rglob("Cargo.toml")]:
        manifest.rename(manifest.with_name("Cargo.toml.in"))

    # The tool, and with it the engines, by the code that compiles them on a person's Mac when they ask.
    source = WORK / "engines" / version / "source"
    shutil.rmtree(source, ignore_errors=True)
    shutil.copytree(package / "source", source)
    for manifest in [*source.rglob("Cargo.toml.in")]:
        manifest.rename(manifest.with_name("Cargo.toml"))
    print("compiling the tool", flush=True)
    run(["cargo", "build", "--release", "--locked", "--package", "thrum-cli", "--target-dir", WORK / "tool"], source, env)
    tool = WORK / "tool/release/thrum"
    game = WORK / "game"
    if not game.is_dir():
        (game / "src").mkdir(parents=True)
        (game / "src/lib.rs").write_text("use thrum::prelude::*;\n\npub fn game() -> Game {\n    Game::new(\"Release\").scene(play)\n}\n\nfn play(_: &mut Scene) {}\n")
        (game / "Cargo.toml").write_text(f'[package]\nname = "release"\nversion = "0.0.0"\nedition = "2024"\n\n[workspace]\n\n[dependencies]\nthrum = {{ path = "{package}" }}\n')
    print("compiling the engines", flush=True)
    made = json.loads(run([tool, "get", "--message-format", "json"], game, env))["engines"]

    parts = []
    def part(name, folder, archive, **how):
        pack(folder, downloads / archive, **how)
        data = (downloads / archive).read_bytes()
        parts.append(f"part {name} {len(data)} {hashlib.sha256(data).hexdigest()} {archive}")
        print(f"{archive}: {len(data) / 1e6:.1f} MB", flush=True)
    alone = WORK / "alone"
    shutil.rmtree(alone, ignore_errors=True)
    alone.mkdir()
    shutil.copy(tool, alone)
    part(f"tool-{COMPUTER}", alone, f"thrum-{version}-tool-{COMPUTER}.tar.xz", xz=True)
    for engine in map(Path, made):
        # Linked where it was tried, for this Mac.
        shutil.rmtree(engine / "live", ignore_errors=True)
        kind = engine.parent.name
        shutil.rmtree(alone)
        alone.mkdir()
        run(["cp", "-Rc", engine, alone / "all"], ROOT)
        # The macro libraries come first and apart, so that macOS scans them while the rest is on its way.
        macros = alone / "macros" / engine.name / "deps"
        macros.mkdir(parents=True)
        for library in (alone / "all/deps").glob("*.dylib"):
            library.rename(macros / library.name)
        part(f"{kind}-macros", alone / "macros", f"thrum-{version}-{kind}-macros.tar.zst")
        shutil.rmtree(alone / "macros")
        (alone / "all").rename(alone / engine.name)
        part(kind, alone, f"thrum-{version}-{kind}.tar.zst")
    with (package / "release.txt").open("a") as release:
        release.write("\n".join(parts) + "\n")

    starter = WORK / "thrum-cli"
    shutil.rmtree(starter, ignore_errors=True)
    for name in run(["git", "ls-files", "--cached", "--others", "--exclude-standard", "tools/thrum-start"], ROOT).split():
        copy(ROOT / name, starter / Path(name).relative_to("tools/thrum-start"))
    manifest = (starter / "Cargo.toml").read_text()
    (starter / "Cargo.toml").write_text(manifest.replace('name = "thrum-start"', 'name = "thrum-cli"'))
    (starter / "Cargo.lock").unlink(missing_ok=True)
    for name, folder in [("thrum", package), ("thrum-cli", starter)]:
        archive = crate(name, folder, out, env)
        print(f"{archive.name}: {archive.stat().st_size / 1e6:.2f} MB", flush=True)
    (out / "release.txt").write_text((package / "release.txt").read_text())


if __name__ == "__main__":
    main()
