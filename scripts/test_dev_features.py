"""What `scripts/dev_features.py` says of a manifest that turns on too little or too much."""
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

import dev_features
import repo_check
import rust_compiler


def tree(*rows):
    return dev_features.features_of("".join(f"{crate} v1.0.0 (/a/path)\t{features}\n" for crate, features in rows))


class DevFeatures(unittest.TestCase):
    def faults(self, wanted, given, depended_on=("render", "game"), packages=("render", "game", "tool")):
        return [fault.split(". Then")[0].removeprefix(f"{dev_features.MANIFEST}: ")
                for fault in dev_features.disagreements(tree(*wanted), tree(*given), depended_on, packages)]

    def test_the_same_features_everywhere_are_no_fault(self):
        crates = [("render", "counters,pinned"), ("syn", "full"), ("syn", "full,visit"), ("syn", "full (*)")]
        self.assertEqual(self.faults(crates, reversed(crates)), [])

    def test_a_feature_or_a_crate_that_only_some_builds_have_is_named(self):
        self.assertEqual(self.faults([("render", "counters,pinned")], [("render", "pinned")]),
                         ["turn on counters of render in [dependencies]"])
        self.assertEqual(self.faults([("blake3", "std")], []), ["add blake3 v1.0.0 to [dependencies], with std in [dependencies]"])
        self.assertEqual(self.faults([("render", "")], [("render", "counters")]),
                         ["leave out counters of render, which nothing else turns on"
                          ". A feature of a feature line goes in `lines`"])
        self.assertEqual(len(self.faults([("syn", "full"), ("syn", "full,visit")], [("syn", "full,visit")])), 1)

    def test_a_package_built_one_way_only_may_be_missing(self):
        self.assertEqual(self.faults([("tool", "default,play")], []), [])
        self.assertEqual(self.faults([("game", "")], []), [])
        self.assertEqual(self.faults([("game", "play")], []), ["add game v1.0.0 to [dependencies], with play in [dependencies]"])


@unittest.skipUnless(shutil.which("rustup"), "asks Cargo")
class AWholeWorkspace(unittest.TestCase):
    """The question as `scripts/repo_check.py` puts it, to Cargo itself: `game` uses `render`, nobody uses `tool`."""

    def faults(self, line, render="", lines="", tool=None):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)

            def write(path, text):
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_text(text)

            uses = f'render = {{ path = "../../render", features = [{render}] }}\n'
            if tool is not None:
                uses += f'tool = {{ path = "../../tool", features = [{tool}] }}\n'
            write("Cargo.toml", '[workspace]\nresolver = "3"\n'
                                'members = ["render", "game", "tool", "tools/dev-features"]\n')
            for name, path, rest in (
                    ("render", "render", "[features]\nprobe = []\n"),
                    ("game", "game", '[dependencies]\nrender = { path = "../render" }\n'),
                    ("tool", "tool", "[features]\nplanted = []\n"),
                    ("dev-features", "tools/dev-features", f"[dependencies]\n{uses}[features]\nlines = [{lines}]\n")):
                write(f"{path}/Cargo.toml", f'[package]\nname = "{name}"\nversion = "1.0.0"\nedition = "2024"\n{rest}')
                write(f"{path}/src/lib.rs", "")
            write(dev_features.LONG_TESTS, line)
            shutil.copy(repo_check.ROOT / "rust-toolchain.toml", root)
            subprocess.run(["rustup", "run", rust_compiler.channel(), "cargo",
                            "generate-lockfile", "--offline", "--quiet"], cwd=root, check=True)
            return [fault.split(". Then")[0].split(". A feature")[0].removeprefix(f"{dev_features.MANIFEST}: ")
                    for fault in dev_features.check(root, *repo_check.workspace_metadata(root))]

    def test_a_feature_that_only_this_package_turns_on_is_refused(self):
        line = "render features=probe it\n"
        self.assertEqual(self.faults(line, lines='"render/probe"'), [])
        extra = "of {}, which nothing else turns on"
        self.assertEqual(self.faults(line, '"probe"', '"render/probe"'), ["leave out probe " + extra.format("render")])
        self.assertEqual(self.faults("", tool='"planted"'), ["leave out planted " + extra.format("tool")])
        self.assertEqual(self.faults("tool it release\n", lines='"render/probe"'),
                         ["leave out probe " + extra.format("render")])

    def test_a_feature_line_is_built_with_its_feature_even_when_nobody_uses_its_package(self):
        line = "tool features=planted lib it\n"
        self.assertEqual(self.faults(line),
                         ["add tool v1.0.0 to [dependencies], with planted in `lines`"])
        self.assertEqual(self.faults(line, tool=""), ["turn on planted of tool in `lines`"])
        self.assertEqual(self.faults(line, tool="", lines='"tool/planted"'), [])


if __name__ == "__main__":
    unittest.main()
