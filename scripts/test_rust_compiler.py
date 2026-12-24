#!/usr/bin/env python3
"""One place names the compiler: a second name is refused, and the one that is named comes from this computer when it
is here under another name."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import redirect_stdout
import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import rust_compiler

SHIM = Path(__file__).with_name("child_fixture_exec.sh").resolve()


def program(path, body):
    """A script to start as a program, through one that macOS has scanned."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.symlink_to(SHIM)
    Path(f"{path}.body").write_text(f"#!{sys.executable}\nimport os, sys\n{body}\n")


class Names(unittest.TestCase):
    def tree(self, files, channel="1.100.1"):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        root = Path(folder.name)
        files = {"Cargo.toml": '[workspace.package]\nrust-version = "1.99.1"\n',
                 "rust-toolchain.toml": f'[toolchain]\nchannel = "{channel}"\n', **files}
        for name, text in files.items():
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_text(text)
        return rust_compiler.disagreements(root, sorted(files))

    def test_a_second_name_is_refused_however_it_is_written(self):
        for name, text in (
            ("scripts/a.py", '["rustup", "run", "stable", "cargo"]'),
            ("scripts/b.mjs", "execFileSync('rustup', ['run', 'stable', 'cargo'])"),
            ("scripts/c.mjs", "execFileSync('rustup',['which','--toolchain','stable','rustc'])"),
            ("scripts/d.sh", "rustup which rustc --toolchain 1.99.1"),
            ("scripts/e.py", 'CARGO_CHANNEL = "stable"'),
            ("dev", 'exec rustup run stable cargo run -- "$@"'),
            ("docs/GUIDE.md", "Run `cargo +nightly build`."),
            (".github/workflows/ci.yml", "run: rustup toolchain install stable --profile minimal"),
            ("tools/cli/src/rules.rs", '.args(["which", "--toolchain", "stable", "rustc"])'),
            ("scripts/f.sh", 'RUSTUP_TOOLCHAIN="stable" cargo build --release'),
            ("scripts/f.sh", "RUSTUP_TOOLCHAIN=stable cargo build"),
            ("scripts/f.sh", "export RUSTUP_TOOLCHAIN=1.99.1"),
            ("scripts/f.sh", "RUSTUP_TOOLCHAIN=stable-aarch64-apple-darwin cargo build"),
            ("scripts/f.sh", 'rustup run "${RUSTUP_TOOLCHAIN:-stable}" cargo'),
            ("scripts/f.sh", "rustup default stable"),
            ("scripts/f.sh", "rustup override set stable"),
            (".github/workflows/ci.yml", "RUSTUP_TOOLCHAIN: stable"),
            ("scripts/g.py", 'TOOLCHAIN = "stable"'),
            ("scripts/g.py", "env['RUSTUP_TOOLCHAIN'] = 'stable'"),
            ("scripts/g.py", 'env = {"RUSTUP_TOOLCHAIN": "stable"}'),
            ("scripts/g.py", '["cargo", "+stable", "build"]'),
            ("tools/cli/src/rules.rs", '.env("RUSTUP_TOOLCHAIN", "stable")'),
            ("dev.ps1", '$env:RUSTUP_TOOLCHAIN = "stable"'),
        ):
            found = self.tree({name: f"first line\n{text}\n"})
            self.assertEqual(len(found), 1, f"{text}: {found}")
            self.assertIn(f"{name}:2: ", found[0])
        for text in ('["rustup", "run", CHANNEL, "cargo"]', "rustup which rustc", "rustup target add wasm32",
                     'rustup run "$channel" cargo', "--toolchain Metal", "a stable toolchain",
                     'env["RUSTUP_TOOLCHAIN"] = CHANNEL', 'RUSTUP_TOOLCHAIN="$channel" cargo build',
                     "run ./dev compiler 1.101.0"):
            self.assertEqual(self.tree({"scripts/a.py": text}), [], text)

    def test_a_channel_that_moves_and_an_older_compiler_are_refused(self):
        self.assertIn("moves by itself", self.tree({}, "stable")[0])
        self.assertIn("moves by itself", self.tree({}, "1.100")[0])
        self.assertIn("rust-version 1.99.1 is newer", self.tree({}, "1.98.0")[0])

    def test_the_repository_agrees(self):
        from shape_rules import files_in
        self.assertEqual(rust_compiler.disagreements(rust_compiler.ROOT, files_in(rust_compiler.ROOT)), [])


@unittest.skipUnless(sys.platform == "darwin", "a copy shares its blocks on a Mac alone")
class Install(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name).resolve()
        self.asked = self.home / "asked"
        self.said = io.StringIO()
        stable = self.home / "toolchains/stable-host"
        program(stable / "bin/rustc", "print('rustc 1.100.1 (20ddd0171 2026-11-25)')")
        for tool in ("cargo-clippy", "cargo-fmt"):
            (stable / "bin" / tool).touch()
        program(self.home / "tools/rustup", f"""
if sys.argv[1:] == ['show', 'home']: print({str(self.home)!r})
elif sys.argv[1:] == ['show']: print('Default host: host')
elif os.environ.get('RUSTUP_AUTO_INSTALL') == '0': sys.exit('it was only asked')
else:
    open({str(self.asked)!r}, 'a').write(' '.join(sys.argv[1:4]) + chr(10))
    os.mkdir({str(self.home / "toolchains")!r} + '/' + sys.argv[3] + '-host')""")
        path = f"{self.home / 'tools'}{os.pathsep}{os.environ['PATH']}"
        for changed in (patch.dict(os.environ, PATH=path), patch.dict(rust_compiler.ASKING, PATH=path),
                        redirect_stdout(self.said)):
            changed.__enter__()
            self.addCleanup(changed.__exit__, None, None, None)

    def here(self):
        return sorted(path.name for path in (self.home / "toolchains").iterdir())

    def test_a_compiler_under_another_name_is_copied_and_any_other_downloaded(self):
        rust_compiler.install("1.100.1")
        self.assertTrue((self.home / "toolchains/1.100.1-host/bin/rustc").exists(), self.said.getvalue())
        self.assertFalse(self.asked.exists())
        rust_compiler.install("1.100.1")
        self.assertIn("1.100.1 is installed", self.said.getvalue())
        rust_compiler.install("1.101.0")
        self.assertEqual(self.asked.read_text(), "toolchain install 1.101.0\n")
        self.assertEqual(self.here(), ["1.100.1-host", "1.101.0-host", "stable-host"])

    def test_checkouts_that_miss_it_at_once_install_it_once(self):
        for version in ("1.100.1", "1.101.0"):
            with ThreadPoolExecutor(3) as pool:
                list(pool.map(rust_compiler.install, [version] * 3))
            self.assertEqual(self.said.getvalue().count(f"Rust {version} is installed"), 2, self.said.getvalue())
        self.assertEqual(self.asked.read_text(), "toolchain install 1.101.0\n")
        self.assertEqual(self.here(), ["1.100.1-host", "1.101.0-host", "stable-host"])

    def test_one_that_rustup_puts_there_during_the_copy_is_kept(self):
        run = subprocess.run

        def beaten(command, **options):
            if command[0] == "cp":
                (self.home / "toolchains/1.100.1-host/bin").mkdir(parents=True)
            return run(command, **options)

        with patch.object(rust_compiler.subprocess, "run", beaten):
            rust_compiler.install("1.100.1")
        self.assertEqual(self.here(), ["1.100.1-host", "stable-host"])
        self.assertEqual(list(self.home.glob("thrum-copy-*")), [])


if __name__ == "__main__":
    unittest.main()
