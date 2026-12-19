#!/usr/bin/env python3
"""Check maker-facing navigation and optionally compile the book's Rust blocks."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile
import tomllib
import unittest

from sdk_release_name import sdk_package_name

ROOT = Path(__file__).resolve().parents[1]
BOOK = ROOT / "docs" / "sdk"
LINK = re.compile(r"!?\[[^\]\n]+\]\(([^\s)]+)\)")
BLOCK = re.compile(r"^```(\w+)\n(.*?)^```", re.M | re.S)
CHAPTERS = ["install.md", "new.md", "manifest.md", "sprites.md", "rules.md", "run.md", "multiplayer.md", "interface.md", "sound.md", "tools.md", "agent.md", "ship.md"]


def internal_links(page, text):
    return [link for link in LINK.findall(text) if _internal_link(page, link)]


def _internal_link(page, link):
    link = link.partition("#")[0]
    if not link or "://" in link:
        return bool(re.search(r"/docs/(?:plans|design)(?:/|$)", link))
    path = (page.parent / link).resolve()
    return any(path.is_relative_to(ROOT / "docs" / folder) for folder in ("plans", "design"))


class Book(unittest.TestCase):
    def test_book_links(self):
        for page in BOOK.rglob("*.md"):
            self.assertEqual(internal_links(page, page.read_text()), [], page)
        index = (BOOK / "README.md").read_text()
        self.assertEqual(
            [link for link in LINK.findall(index) if link in CHAPTERS], CHAPTERS
        )

    def test_interface_entry_and_code(self):
        guide = ROOT / "docs" / "GAME-INTERFACE.md"
        self.assertIn("(sdk/interface.md)", guide.read_text().split("\n\n")[1])
        page = (BOOK / "interface.md").read_text()
        self.assertEqual(len([1 for language, _ in BLOCK.findall(page) if language == "rust"]), 4)

    def test_sound_entry(self):
        guide = ROOT / "docs" / "SOUND.md"
        self.assertIn("(sdk/sound.md)", guide.read_text().split("\n\n")[1])

    def test_planted_links_are_refused(self):
        page = BOOK / "control.md"
        for link in ("../plans/GAME-SDK/PLAN.md", "../design/CONTRACTS.md"):
            self.assertEqual(internal_links(page, f"[planted]({link}#anchor)"), [f"{link}#anchor"])

    def test_entry_points(self):
        line = "Making your own game? Start with [Make a game with Thrum]"
        self.assertIn(f"{line}(docs/sdk/README.md).", (ROOT / "README.md").read_text())
        for name in ("SPRITE-SHEETS.md", "SPRITE-SCENES.md"):
            self.assertEqual(
                (ROOT / "docs" / name).read_text().split("\n\n")[1],
                f"{line}(sdk/README.md).",
            )


def compile_blocks():
    modules = []
    projects = {}
    for page in sorted(BOOK.rglob("*.md")):
        for index, (language, source) in enumerate(BLOCK.findall(page.read_text())):
            if language == "rust":
                name = f"{page.stem}_{index}"
                # File-labelled blocks in the same chapter belong to one example crate.
                if match := re.match(r"^// src/(lib|rules)\.rs\n", source):
                    projects.setdefault(page.stem, {})[match[1]] = source
                else:
                    modules.append(f"// {page.name}\nmod {name} {{\n{source}\n}}\n")
            elif language == "toml":
                tomllib.loads(source)
    scratch = ROOT / "tmp" / "sdk-guides"
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch) as work:
        work = Path(work)
        manifest = (
            '[workspace]\n[package]\nname="thrum-sdk-guide-tests"\nversion="0.0.0"\nedition="2024"\n'
            f'[dependencies]\nthrum={{ package={json.dumps(sdk_package_name())}, path={json.dumps(str(ROOT / "crates/thrum"))}, default-features=false, features=[\"multiplayer\", \"sound\"] }}\n'
        )
        for name, sources in projects.items():
            project = work / name
            project.mkdir()
            for filename, source in sources.items():
                (project / f"{filename}.rs").write_text("#![allow(dead_code)]\n" + source)
            manifest += f'[[test]]\nname="{name}"\npath="{name}/lib.rs"\n'
        (work / "Cargo.toml").write_text(manifest)
        (work / "src").mkdir()
        (work / "src" / "lib.rs").write_text("#![allow(dead_code)]\n" + "\n".join(modules))
        subprocess.run(["cargo", "check", "--tests", "--offline", "--target-dir", ROOT / "target",
                        "--manifest-path", work / "Cargo.toml"], cwd=ROOT, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compile", action="store_true")
    args = parser.parse_args()
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(Book)
    if not unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful():
        raise SystemExit(1)
    if args.compile:
        compile_blocks()
