#!/usr/bin/env python3
"""Play a person who installs a release of the SDK, from an empty account on this Mac.

    python3 scripts/sdk_release.py tmp/release
    python3 scripts/sdk_arrival.py tmp/release start             # with the right Rust there
    python3 scripts/sdk_arrival.py tmp/release start --other     # with only another Rust there
    python3 scripts/sdk_arrival.py tmp/release editor            # rust-analyzer in every template
    python3 scripts/sdk_arrival.py tmp/release faults            # a damaged file, a stopped download, a full disk
    python3 scripts/sdk_arrival.py tmp/release source --other    # an engine compiled here for another Rust

The registry, the downloads and Rust itself come from this Mac over the loopback. The account has a home of its own
and nothing in it. A new game draws a picture, for which this takes its turn on the GPU by itself."""

import argparse
from contextlib import contextmanager
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
import tomllib

import device_lock
import rust_analyzer
from rust_compiler import CHANNEL
from sdk_publish_registry import Downloads, serve

ROOT = Path(__file__).resolve().parents[1]
COMPUTER = "aarch64-apple-darwin"
# A Rust that this Mac has and no release was compiled with.
OTHER = "1.99.1"


def say(text):
    print(f"{time.strftime('%H:%M:%S')}  load {os.getloadavg()[0]:4.0f}  {text}", flush=True)


class Account:
    """A person's account with nothing in it, and the commands they type."""

    def __init__(self, folder, address, rustup_home, extra=None):
        self.home = folder
        cargo = folder / ".cargo"
        cargo.mkdir(parents=True)
        # Everything a person types is as it will be. Only where crates.io is differs.
        (cargo / "config.toml").write_text(
            f'[source.crates-io]\nreplace-with = "loopback"\n\n[source.loopback]\nregistry = "{address}/package/"\n')
        rustup = Path(shutil.which("rustup")).parent
        self.env = {"HOME": str(folder), "RUSTUP_HOME": str(rustup_home), "TMPDIR": str(folder / "tmp"),
                    "PATH": f"{cargo}/bin:{rustup}:/usr/bin:/bin:/usr/sbin:/sbin",
                    "THRUM_DOWNLOADS": address.removeprefix("sparse+") + "/downloads", **(extra or {})}
        if jobs := os.environ.get("CARGO_BUILD_JOBS"):
            self.env["CARGO_BUILD_JOBS"] = jobs
        (folder / "tmp").mkdir()

    @property
    def thrum(self):
        return Path(self.env.get("THRUM_HOME", self.home / ".thrum"))

    def type(self, line, folder=None, fails=False, **env):
        started = time.time()
        done = subprocess.run(line, shell=True, cwd=folder or self.home, env={**self.env, **env}, text=True,
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        say(f"$ {line}   {time.time() - started:.1f} s")
        if bool(done.returncode) != fails:
            raise SystemExit(f"it ended with {done.returncode}\n{done.stdout}")
        return done.stdout


@contextmanager
def drawing(timed=False):
    """Hold the GPU for commands that draw, beside others that do, or alone for one that is timed. A lock around this
    script is enough for both."""
    files = []
    try:
        for name in device_lock.DEVICES if timed and not device_lock.held() else ["gpu"]:
            if name not in device_lock.held():
                taken = device_lock.take(name, 3600, timed, device_lock.TURN if name == "gpu" else None)
                if taken is None:
                    sys.exit(device_lock.UNJUDGED)
                files += taken
        yield
    finally:
        for file in files:
            file.close()


@contextmanager
def person(release, other=False, extra=None):
    """An empty account beside a server that has the release."""
    downloads = Downloads(release / "downloads")
    version = re.match(r"engine (.+)", (release / "release.txt").read_text())[1]
    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    with tempfile.TemporaryDirectory(prefix="thrum-account-", dir="/private/tmp") as folder:
        folder = Path(folder)
        with serve(cargo_home, release, version, downloads=downloads) as address:
            rustup_home, more = own_rustup(), dict(extra or {})
            if other:
                rustup_home = folder / "rustup"
                more["RUSTUP_DIST_SERVER"] = address.removeprefix("sparse+") + "/downloads/rust"
                rust_mirror(release / "downloads/rust", more["RUSTUP_DIST_SERVER"])
                another_rust(rustup_home)
            try:
                yield Account(folder / "home", address, rustup_home, more), downloads, version
            finally:
                # What a command left running behind it, which is under this folder's own name.
                while subprocess.run(["pkill", "-f", str(folder)], check=False).returncode == 0:
                    time.sleep(0.2)


def own_rustup():
    return Path(os.environ.get("RUSTUP_HOME", Path.home() / ".rustup"))


def another_rust(home):
    """An own folder for rustup that has one Rust, and not the right one."""
    (home / "toolchains").mkdir(parents=True)
    name = f"{OTHER}-{COMPUTER}"
    subprocess.run(["cp", "-Rc", own_rustup() / "toolchains" / name, home / "toolchains"], check=True)
    (home / "settings.toml").write_text(f'version = "12"\ndefault_toolchain = "{name}"\n\n[overrides]\n')


def rust_mirror(folder, address):
    """What Rust's own server has of the release's compiler, packed again from the one on this Mac."""
    rust = own_rustup() / "toolchains" / f"{CHANNEL}-{COMPUTER}"
    manifest = (rust / "lib/rustlib/multirust-channel-manifest.toml").read_text()
    packages = tomllib.loads(manifest)["pkg"]
    dist = folder / "dist"
    if not dist.is_dir():
        say(f"packing Rust {CHANNEL} as its server has it, once")
        dist.mkdir(parents=True)
        for package in ["rustc", "cargo", "rust-std", "clippy-preview", "rustfmt-preview", "rust-src"]:
            target = "*" if package == "rust-src" else COMPUTER
            component = package if target == "*" else f"{package}-{target}"
            name = f"{component}-{CHANNEL}"
            # The folder inside carries the target for the standard library alone.
            inner = component if package == "rust-std" else package
            with subprocess.Popen(["xz", "-6", "-T0", "-c"], stdin=subprocess.PIPE,
                                  stdout=(dist / f"{name}.tar.xz").open("wb")) as xz:
                with tarfile.open(fileobj=xz.stdin, mode="w|") as tar:
                    def text(path, value):
                        entry = tarfile.TarInfo(f"{name}/{path}")
                        entry.size = len(value)
                        tar.addfile(entry, io.BytesIO(value.encode()))
                    listed = (rust / f"lib/rustlib/manifest-{component}").read_text()
                    files = [line.split(":", 1)[1] for line in listed.splitlines()]
                    for parent in sorted({str(parent) for path in files for parent in Path(inner, path).parents}):
                        entry = tarfile.TarInfo(f"{name}/{parent}")
                        entry.type, entry.mode = tarfile.DIRTYPE, 0o755
                        tar.addfile(entry)
                    text("rust-installer-version", "3")
                    text("components", inner + "\n")
                    text(f"{inner}/manifest.in", listed)
                    for path in files:
                        tar.add(rust / path, f"{name}/{inner}/{path}")
    kept = ['manifest-version = "2"', f'date = "{tomllib.loads(manifest)["date"]}"']
    for package, says in packages.items():
        # A package that this Mac has no use for still needs its table of targets.
        kept += [f"[pkg.{package}]", f'version = {json.dumps(says["version"])}', f"[pkg.{package}.target]"]
        for target, what in says.get("target", {}).items():
            if target not in (COMPUTER, "*"):
                continue
            component = package if target == "*" else f"{package}-{target}"
            file = dist / f"{component}-{CHANNEL}.tar.xz"
            here = file.is_file()
            kept += [f'[pkg.{package}.target."{target}"]', f"available = {str(here or package == 'rust').lower()}"]
            if here:
                digest = hashlib.sha256(file.read_bytes()).hexdigest()
                url = f"{address}/dist/{file.name}"
                kept += [f'url = "{url}"', f'hash = "{digest}"', f'xz_url = "{url}"', f'xz_hash = "{digest}"']
            elif package == "rust":
                kept += ['url = ""', 'hash = ""']
            for role in ("components", "extensions"):
                for part in what.get(role, []):
                    if part["target"] in (COMPUTER, "*"):
                        kept += [f'[[pkg.{package}.target."{target}".{role}]]', f'pkg = "{part["pkg"]}"',
                                 f'target = "{part["target"]}"']
    whole = tomllib.loads(manifest)
    kept.append("[renames]")
    kept += [f'{name} = {{ to = "{where["to"]}" }}' for name, where in whole["renames"].items()]
    kept.append("[profiles]")
    kept += [f"{name} = {json.dumps(parts)}" for name, parts in whole["profiles"].items()]
    said = "\n".join(kept) + "\n"
    channel = dist / f"channel-rust-{CHANNEL}.toml"
    channel.write_text(said)
    digest = hashlib.sha256(said.encode()).hexdigest()
    channel.with_name(channel.name + ".sha256").write_text(f"{digest}  {channel.name}\n")


def no_engine_compiled(account, version, *games):
    """Nothing here compiled any crate of the engine."""
    assert not (account.thrum / version / "built").exists()
    for game in games:
        made = [file.name for file in (game / "target").rglob("lib*.rlib")]
        assert not [name for name in made if "thrum_" in name or "wgpu" in name], made


def start(release, other):
    """From nothing to a picture, and what a person does next."""
    with person(release, other) as (account, downloads, version):
        account.type("cargo install thrum-cli")
        with drawing(timed=True):
            started = time.time()
            print(account.type("thrum new starboard"))
        game = account.home / "starboard"
        picture = game / "target/first.png"
        drawn = picture.stat().st_mtime
        engine = next(when for name, when in downloads.sent.items() if name.endswith("-dev.tar.zst"))
        rust = max((when for name, when in downloads.sent.items() if name.startswith("rust/")), default=engine)
        say(f"the picture came {drawn - started:.1f} s after the command, {drawn - engine:.1f} s after the engine's last "
            f"byte and {drawn - max(engine, rust):.1f} s after the last byte of all")
        kept = release / f"first-{'other' if other else 'right'}.png"
        shutil.copy(picture, kept)
        print(account.type("thrum check", game))
        account.type("cargo test --quiet", game)
        # The engine for players came by itself meanwhile, or comes now.
        account.type("thrum get", game)
        account.type("cargo build --release --quiet", game)
        account.type("thrum export --mac", game)
        for file in (game / "export").rglob("*"):
            named = file.is_file() and re.search(rb"/(Users|private/tmp)/[^/\0]+/[^\0]{0,80}", file.read_bytes())
            assert not named, f"{file} names a folder of this Mac: {named[0]}"
        no_engine_compiled(account, version, game)
        if analyzer().is_file():
            nothing_wrong(account, game)
        used = subprocess.run(["du", "-sh", account.thrum], capture_output=True, text=True).stdout.split()[0]
        say(f"~/.thrum has {used}")
        offline = {"THRUM_DOWNLOADS": "/nowhere", "CARGO_HTTP_PROXY": "http://127.0.0.1:9"}
        with drawing():
            account.type("thrum new second --template 3d", **offline)
        account.type("thrum check", account.home / "second", **offline)
        no_engine_compiled(account, version, account.home / "second")
        say("no crate of the engine was compiled, and the second game needed no network")


def analyzer():
    return own_rustup() / "toolchains" / f"{CHANNEL}-{COMPUTER}" / "bin/rust-analyzer"


def nothing_wrong(account, game):
    """rust-analyzer reads the whole game and finds no mistake."""
    said = account.type(f"{analyzer()} diagnostics .", game)
    assert "scan complete" in said and "\nat crate" not in said, said


def editor(release):
    """An editor knows the engine in every template, and after `cargo add`."""
    if not analyzer().is_file():
        raise SystemExit(f"rust-analyzer is not here: rustup component add rust-analyzer --toolchain {CHANNEL}")
    with person(release) as (account, _, version):
        account.type("cargo install thrum-cli")
        templates = ["2d", "platformer", "top-down", "3d", "3d-empty", "first-person", "stealth", "multiplayer"]
        with drawing():
            for template in templates:
                account.type(f"thrum new game-{template} --template {template}")
        for template in templates:
            nothing_wrong(account, account.home / f"game-{template}")
        in_an_editor(account, version, account.home / "game-2d")
        say("no crate of the engine was compiled")


def in_an_editor(account, version, game):
    """What somebody sees who opens a game, makes a mistake and adds two crates."""
    whole_game = (game / "src/lib.rs").read_text()
    (game / "src/lib.rs").write_text(whole_game + "\npub fn wrong() -> u32 {\n    \"word\"\n}\n")
    assert "expected u32" in account.type(f"{analyzer()} diagnostics .", game, fails=True)
    (game / "src/lib.rs").write_text(whole_game)
    # Not every crate of a game uses the engine.
    lib, rules, tables = "src/lib.rs", "src/rules.rs", "tables/src/lib.rs"
    (game / tables).parent.mkdir(parents=True)
    (game / tables).write_text("pub fn springs() -> u8 {\n    7\n}\n")
    (game / "tables/Cargo.toml").write_text('[package]\nname = "tables"\nversion = "0.1.0"\nedition = "2024"\n')
    account.type("cargo add --path tables", game)
    account.type("thrum check", game)
    with rust_analyzer.Editor(analyzer(), game, account.env) as open_game:
        for name in (lib, rules, tables):
            open_game.open(name)
        open_game.wait(lambda: open_game.settled, 120, "a game that is read")

        def knows_the_engine():
            explained, place = open_game.explains(rules, "Sprite::"), open_game.opens(rules, "Sprite::")
            assert "pub struct Sprite" in explained and "---" in explained, explained
            assert place.startswith(f"{account.thrum.resolve()}/{version}/source/crates/thrum/"), place
            return explained.split("---")[-1].strip().splitlines()[0], place
        say("Sprite is explained and opened: {}  {}".format(*knows_the_engine()))

        for name, right, wrong in [(lib, "Color::", "Colour::"), (tables, "7", '"seven"')]:
            text = (game / name).read_text()
            started = time.time()
            open_game.save(name, text.replace(right, wrong))
            open_game.wait(lambda: open_game.mistakes(name, "rustc"), 120, "the compiler's words")
            say(f"a mistake saved in {name} shows after {time.time() - started:.1f} s: "
                f"{open_game.mistakes(name, 'rustc')[0]!r}")
            open_game.save(name, text)
            open_game.wait(lambda: not open_game.mistakes(name, "rustc"), 120, "no mistake")
        text = (game / lib).read_text()

        account.type("cargo add serde --features derive", game)
        account.type("cargo add rand", game)
        started = time.time()
        open_game.save(lib, text + "\n#[derive(serde::Serialize)]\npub struct Note {\n    pub text: String,\n}\n\n"
                       "pub fn dice() -> u32 {\n    rand::random_range(1..=6)\n}\n")
        described = game / "rust-project.json"
        seen = [described.stat().st_mtime]

        def watched(ready):
            """What an editor's watcher does beside it: it tells of the description that was written."""
            def look():
                written = described.stat().st_mtime
                if written != seen[0]:
                    seen[0] = written
                    open_game.changed(described.name)
                return ready()
            return look
        open_game.wait(watched(lambda: "/rand-" in open_game.opens(lib, "random_range")), 120, "the added crate")
        say(f"an added crate is known {time.time() - started:.1f} s after the save")
        open_game.wait(watched(lambda: '"macros"' in described.read_text()), 300, "the added crate's macros")
        say(f"and its macros after {time.time() - started:.1f} s")
        knows_the_engine()
    nothing_wrong(account, game)
    no_engine_compiled(account, version, game)


def whole(account, version):
    """What is in the version's folder is whole, and what was on its way is gone."""
    folder = account.thrum / version
    parts = sorted(path.name for path in (folder / "parts").iterdir()) if (folder / "parts").is_dir() else []
    coming = [path.name for path in (folder / "incoming").iterdir() if path.is_dir()]
    return parts, coming


def faults(release):
    computer = f"{COMPUTER}-dev"
    with person(release) as (account, downloads, version):
        account.type("cargo install thrum-cli")
        for name, file in [("tool", "-tool-"), ("macros", "-dev-macros."), ("dev", "-dev.")]:
            for fault, words in [("damaged", "is not what"), ("stopped", "could not download")]:
                downloads.fault = (file, fault)
                said = account.type(f"thrum new {name}-{fault}", fails=True)
                assert words in said, said
                assert whole(account, version) == ([], []), whole(account, version)
                assert name != "tool" or not (account.thrum / version / "tool").exists()
                print(said)
            downloads.fault = None
        # Killed in the middle, it leaves what the next command sweeps away.
        downloads.fault = ("-dev.", "stopped")
        game = account.home / "dev-stopped"
        running = subprocess.Popen(["thrum", "check"], cwd=game, env=account.env, stderr=subprocess.DEVNULL)
        coming = account.thrum / version / "incoming" / computer
        while not coming.is_dir():
            time.sleep(0.01)
        running.kill()
        running.wait()
        say(f"killed in the middle: {whole(account, version)}")
        assert whole(account, version)[0] == []
        downloads.fault = None
        account.type("thrum check", game)
        assert whole(account, version) == ([computer], []), whole(account, version)
        say("the next command brought it whole")
    disk = Path(tempfile.mkdtemp(prefix="thrum-disk-", dir="/private/tmp"))
    try:
        subprocess.run(["hdiutil", "create", "-quiet", "-size", "400m", "-fs", "APFS", "-volname", "small", disk / "small.dmg"], check=True)
        subprocess.run(["hdiutil", "attach", "-quiet", "-nobrowse", "-mountpoint", disk / "small", disk / "small.dmg"], check=True)
        with person(release, extra={"THRUM_HOME": str(disk / "small/thrum")}) as (account, _, version):
            account.type("cargo install thrum-cli")
            said = account.type("thrum new cramped", fails=True)
            assert whole(account, version) == ([], []), whole(account, version)
            print(said)
            say("a full disk left nothing half installed")
    finally:
        subprocess.run(["hdiutil", "detach", "-quiet", "-force", disk / "small"], check=False)
        shutil.rmtree(disk)


def source(release, other):
    """Without a compiled engine for this Rust, Cargo says what to write, and that compiles one for every game."""
    with person(release, other) as (account, _, version):
        account.type("cargo install thrum-cli")
        account.type("thrum new starboard", THRUM_BUILD="source")
        game = account.home / "starboard"
        assert not whole(account, version)[0], "an engine arrived that nobody asked for"
        rust = OTHER if other else CHANNEL
        toolchain = (game / "rust-toolchain.toml").read_text().replace(CHANNEL, rust)
        (game / "rust-toolchain.toml").write_text(re.sub(r"components = .*\n", "", toolchain))
        said = account.type("cargo build", game, fails=True)
        print(said)
        assert "THRUM_BUILD=source" in said
        print(account.type("thrum check", game, fails=True))
        account.type("cargo build", game, THRUM_BUILD="source")
        account.type("cargo test --quiet", game)
        account.type("thrum check", game)
        say(f"every command after it found the engine for Rust {rust}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("release", type=Path, help="the folder that sdk_release.py wrote")
    parser.add_argument("case", choices=["start", "editor", "faults", "source"])
    parser.add_argument("--other", action="store_true", help=f"the account has only Rust {OTHER}")
    options = parser.parse_args()
    # Stopped, it still deletes the account.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    release = options.release.resolve()
    if options.case in ("editor", "faults"):
        {"editor": editor, "faults": faults}[options.case](release)
    else:
        {"start": start, "source": source}[options.case](release, options.other)
    print("passed", file=sys.stderr)


if __name__ == "__main__":
    main()
