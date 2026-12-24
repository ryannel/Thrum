#!/usr/bin/env python3
"""The compiler `rust-toolchain.toml` names, for the scripts that run it, and the command that moves it.

    ./dev compiler              which compiler is named, and whether every tool here agrees
    ./dev compiler 1.101.0      name another: put it on this computer, write the file, and check
    ./dev compiler install      put the named one on this computer; `./dev` does it when it is missing

A compiler that rustup already has under another name, such as `stable`, is copied beside it instead of
downloaded. On a Mac the copy shares its blocks with the original, so it takes no room of its own.

It asks rustup by name instead of trusting the `cargo` on PATH, which may be Homebrew's.
"""
from contextlib import contextmanager
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
FILE = "rust-toolchain.toml"
VERSION = re.compile(r"\d+\.\d+\.\d+")
# Left to itself, any rustup command in a checkout, `rustup show` too, downloads a compiler it does not find.
ASKING = dict(os.environ, RUSTUP_AUTO_INSTALL="0")


def ask(*command, **options):
    """What rustup or a compiler answers, with nothing installed on the way."""
    return subprocess.run(command, capture_output=True, text=True, env=ASKING, **options)


def channel(root=ROOT):
    return tomllib.loads((root / FILE).read_text(encoding="utf-8"))["toolchain"]["channel"]


CHANNEL = channel()
CARGO = ("rustup", "run", CHANNEL, "cargo")


def rustc(root=ROOT):
    """The named compiler's own path. PATH may find another first, which builds everything again."""
    found = ask("rustup", "which", "--toolchain", channel(root), "rustc")
    if found.returncode:
        raise SystemExit(f"Rust {channel(root)} is not installed: run ./dev compiler install")
    return Path(found.stdout.strip())


# ---------------------------------------------------------------------------
# Whether the tools agree.

# A file that names a compiler of its own: `rustup run stable`, `['rustup', 'run', 'stable'`, `--toolchain 1.99.1`,
# `toolchain install stable`, `rustup default stable`, `cargo +stable`, `CHANNEL = "stable"`, and the variable that
# overrides the file, `RUSTUP_TOOLCHAIN=stable`, as a shell, YAML, Python, Rust or JavaScript sets it.
NAME = r"(?:stable|beta|nightly|\d+\.\d+(?:\.\d+)?)(?:-[\w.-]*\w)?(?![\w.]*\w)"
BETWEEN = r"[\"'\s,\[(]+"
SET = r"(?:[\"']\s*,|[\"'\]]*[ \t]*(?::?=|:-?))[ \t]*[\"']?"
NAMED = re.compile(
    rf"rustup{BETWEEN}(?:run|default|install|override{BETWEEN}set){BETWEEN}{NAME}|--toolchain(?:=|{BETWEEN}){NAME}"
    rf"|toolchain{BETWEEN}install{BETWEEN}{NAME}|\b(?:cargo|rust)[\w-]*{BETWEEN}\+{NAME}"
    rf"|(?i:toolchain){SET}{NAME}|(?i:channel\s*=\s*[\"']){NAME}")
READ = {"", ".py", ".sh", ".mjs", ".js", ".ps1", ".yml", ".yaml", ".rs", ".md", ".toml"}
# These name one on purpose: this script's own examples and tests, and records of what a past run used.
OWN = {FILE, "scripts/rust_compiler.py", "scripts/test_rust_compiler.py"}
REMEDY = ("import CHANNEL from scripts/rust_compiler.py or .mjs, run ./dev cargo, or give rustup no name inside the "
          "checkout, where it reads that file. OWN in scripts/rust_compiler.py lists the files that may name one")
RECORDS = ("docs/provenance/", "docs/plans/", "docs/design/", "tests/fixtures/", "vendor/")


def disagreements(root, paths):
    """What in the tracked files names a compiler beside the one place that should."""
    errors = []
    try:
        named = channel(root)
    except (OSError, KeyError, tomllib.TOMLDecodeError) as error:
        return [f"{FILE}: names no compiler: {error}"]
    if not VERSION.fullmatch(named):
        errors.append(f"{FILE}: channel {named!r} moves by itself; name one version with ./dev compiler <version>")
    oldest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8")).get("workspace", {}) \
        .get("package", {}).get("rust-version", "0")
    numbers = lambda version: [int(part) for part in re.findall(r"\d+", version)]
    if VERSION.fullmatch(named) and numbers(oldest) > numbers(named):
        errors.append(f"Cargo.toml: rust-version {oldest} is newer than the compiler {FILE} names, {named}")
    for path in paths:
        # A link is read where it leads.
        if path in OWN or path.startswith(RECORDS) or Path(path).suffix not in READ or (root / path).is_symlink():
            continue
        try:
            text = (root / path).read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        # The pattern is slow and few files hold a word it needs.
        words = text.lower()
        if not any(word in words for word in ("toolchain", "rustup", "channel")) \
                and not ("+" in words and ("cargo" in words or "rust" in words)):
            continue
        errors += [f"{path}:{text.count(chr(10), 0, found.start()) + 1}: `{' '.join(found[0].split())}` names a "
                   f"compiler of its own beside {FILE}: {REMEDY}" for found in NAMED.finditer(text)]
    return errors


def missing(root=ROOT):
    """What the named compiler lacks on this computer."""
    named = channel(root)
    parts = ask("rustup", "component", "list", "--installed", "--toolchain", named)
    if parts.returncode:
        return [f"Rust {named} is not installed: run ./dev compiler install"]
    errors = [f"Rust {named} has no {part}: run rustup component add --toolchain {named} {part}"
              for part in tomllib.loads((root / FILE).read_text())["toolchain"]["components"]
              if not re.search(rf"(?m)^{re.escape(part)}-", parts.stdout)]
    said = ask(rustc(root), "-V").stdout.split()[1]
    if said != named:
        errors.append(f"rustup's {named} is really {said}: run rustup toolchain uninstall {named}, "
                      "then ./dev compiler install")
    return errors


# ---------------------------------------------------------------------------
# Putting one on this computer.


def installed(home):
    """Each toolchain rustup manages, by folder."""
    folder = home / "toolchains"
    return sorted(path for path in folder.iterdir()
                  if path.is_dir() and not path.is_symlink()) if folder.is_dir() else []


@contextmanager
def alone(home):
    """Hold rustup's folder, so that checkouts which find the compiler missing at the same moment install it once."""
    if os.name == "nt":
        yield
        return
    import fcntl
    folder = os.open(home, os.O_RDONLY)
    try:
        fcntl.flock(folder, fcntl.LOCK_EX)
        yield
    finally:
        os.close(folder)


def install(version):
    """Put `version` on this computer, from a copy of it that is here, or else from the network."""
    home = Path(ask("rustup", "show", "home").stdout.strip())
    home.mkdir(parents=True, exist_ok=True)
    with alone(home):
        put(version, home)


def put(version, home):
    host = re.search(r"(?m)^Default host: (\S+)", ask("rustup", "show", cwd=home).stdout)[1]
    there = home / "toolchains" / f"{version}-{host}"
    if there.is_dir():
        print(f"Rust {version} is installed")
        return
    for other in installed(home) if sys.platform == "darwin" else []:
        program = other / "bin/rustc"
        if not program.is_file() or not other.name.endswith(host):
            continue
        said = ask(program, "-V").stdout.split()
        # `other` may be replaced while it is copied, as `stable` is by any rustup command that updates it.
        if said[1:2] == [version] and (other / "bin/cargo-clippy").exists() and (other / "bin/cargo-fmt").exists():
            print(f"Rust {version} is here as {other.name}: copying it to {there}, with nothing to download")
            staged = home / f"thrum-copy-{os.getpid()}"
            try:
                subprocess.run(["cp", "-c", "-R", "-p", other, staged], check=True)
                if ask(staged / "bin/rustc", "-V").stdout.split()[1:2] != [version]:
                    raise SystemExit(f"{other.name} changed while it was copied; run this again")
                try:
                    staged.rename(there)
                except OSError:
                    # A plain `cargo` in a folder that names this compiler has rustup put it there meanwhile.
                    if not there.is_dir():
                        raise
            finally:
                shutil.rmtree(staged, ignore_errors=True)
            return
    print(f"Rust {version} is not on this computer: downloading it through rustup, about 100 MB", flush=True)
    subprocess.run(["rustup", "toolchain", "install", version, "--profile", "minimal",
                    "--component", "clippy", "--component", "rustfmt"], check=True)


def targets(version):
    """The targets rustup has for `version`."""
    return ask("rustup", "target", "list", "--installed", "--toolchain", version).stdout.split()


def move(version):
    """Name `version` everywhere, with the targets the last one had."""
    if not VERSION.fullmatch(version):
        raise SystemExit(f"name an exact version such as 1.101.0, not {version!r}; `rustup check` names the newest")
    before = channel()
    install(version)
    if version == before:
        return
    if lacking := sorted(set(targets(before)) - set(targets(version))):
        subprocess.run(["rustup", "target", "add", "--toolchain", version, *lacking], check=True)
    file = ROOT / FILE
    file.write_text(re.sub(r'(?m)^channel = ".*"$', f'channel = "{version}"', file.read_text()))
    print(f"{FILE}: {before} -> {version}. Every checkout compiles everything once more. Run ./dev check-all, then "
          f"commit the file.\nOnce no branch names it, `rustup toolchain uninstall {before}` gives its room back.")


def main(args):
    if len(args) > 1 or args[:1] in (["--help"], ["-h"]):
        print(__doc__.strip())
        return 2 if len(args) > 1 else 0
    if args == ["install"]:
        install(channel())
        return 0
    if args:
        move(args[0])
    from shape_rules import files_in
    errors = disagreements(ROOT, files_in(ROOT)) + missing()
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"Rust {channel()}, which {FILE} names and every tool here uses: {rustc()}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
