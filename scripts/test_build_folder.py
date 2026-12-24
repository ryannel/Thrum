"""The build folder stays out of Spotlight's sight, its incremental state within a cap, and holds no old objects."""

import fcntl
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

import build_folder


@unittest.skipUnless(sys.platform == "darwin", "only a Mac has Spotlight")
class SpotlightTest(unittest.TestCase):
    """`target` is a link to a folder whose name Spotlight passes over."""

    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.target, self.hidden = self.root / "target", self.root / "target.noindex"

    def hide(self):
        for _ in range(2):  # The second run has nothing to do.
            build_folder.hide_from_spotlight(self.target)

    def test_a_fresh_checkout_builds_through_the_link(self):
        self.hide()
        (self.target / "debug").mkdir()
        self.assertEqual(os.readlink(self.target), "target.noindex")
        self.assertTrue((self.hidden / "debug").is_dir())

    def test_a_folder_moves_with_what_a_build_holds_open(self):
        self.target.mkdir()
        with (self.target / "object").open("w") as held:
            self.hide()
            held.write("built")
        self.assertEqual(os.readlink(self.target), "target.noindex")
        self.assertFalse(self.hidden.is_symlink())
        self.assertEqual((self.target / "object").read_text(), "built")

    def test_a_link_the_owner_made_stays(self):
        elsewhere = self.root / "elsewhere"
        elsewhere.mkdir()
        self.target.symlink_to(elsewhere)
        self.hide()
        self.assertEqual(os.readlink(self.target), str(elsewhere))
        self.assertFalse(self.hidden.exists())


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
        return build_folder.tidy(self.target, 250_000, self.now + now)

    def test_the_crates_built_longest_ago_go_first(self):
        oldest, middle, newest = self.crate("a", 30), self.crate("b", 20, "wasm32/debug"), self.crate("c", 10)
        self.assertGreater(self.bound(), 100_000)
        self.assertEqual([oldest.exists(), middle.exists(), newest.exists()], [False, True, True])

    def test_it_looks_once_an_hour(self):
        self.assertEqual(self.bound(), 0)
        crates = [self.crate(name, age) for name, age in (("a", 30), ("b", 20), ("c", 10))]
        self.assertEqual(self.bound(60), 0)
        self.assertGreater(self.bound(build_folder.EVERY + 1), 0)
        self.assertEqual([crate.exists() for crate in crates], [False, True, True])

    def test_a_running_build_keeps_its_state(self):
        crates = [self.crate(name, age) for name, age in (("a", 30), ("b", 20), ("c", 10))]
        with (self.target / "debug/.cargo-lock").open() as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            self.assertEqual(self.bound(), 0)
        self.assertTrue(all(crate.exists() for crate in crates))
        self.assertGreater(self.bound(), 0)

    def test_a_checkout_with_no_builds_is_left_alone(self):
        self.assertEqual(build_folder.tidy(self.root / "none", 0, self.now), 0)
        self.assertFalse((self.root / "none").exists())

    def test_the_objects_of_earlier_builds_go(self):
        out = self.target / "debug/build/game/0123456789abcdef/out"
        out.mkdir(parents=True)

        def build(name, made, same=None):
            """One build of two parts, of which `same` did not change since that build."""
            for part, age in (("one", made), ("two", made)):
                path = out / f"game-0123.{part}.{name}.rcgu.o"
                if same and part == "two":
                    os.link(out / f"game-0123.{part}.{same}.rcgu.o", path)
                else:
                    path.write_bytes(b"x" * 5_000)
                    os.utime(path, (self.now + age, self.now + age))

        build("first", 0)
        build("second", 10, same="first")
        (out / "game-0123").write_bytes(b"program")
        whole = out / "game-0123.game.4567-cgu.00.rcgu.o"
        whole.write_bytes(b"y" * 5_000)
        os.utime(whole, (self.now + 5, self.now + 5))
        other = out / "game_test-89ab.one.first.rcgu.o"
        other.write_bytes(b"z")
        self.assertGreater(self.bound(), 5_000)
        names = {path.name for path in out.iterdir()}
        self.assertEqual(names, {"game-0123", "game-0123.one.second.rcgu.o", "game-0123.two.second.rcgu.o", other.name})


if __name__ == "__main__":
    unittest.main()
