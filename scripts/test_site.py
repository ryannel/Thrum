"""The website's builder and the server that stands in for GitHub Pages, with stand-ins for the exported games."""
from contextlib import redirect_stdout
import http.client
from importlib import import_module
import io
import json
from pathlib import Path
import shutil
import sys
import tempfile
import threading
import tomllib
import unittest

SITE = Path(__file__).resolve().parents[1] / "site"
sys.path.insert(0, str(SITE))
build, serve = import_module("build"), import_module("serve")


def stand_ins(folder):
    for game in tomllib.loads((SITE / "games.toml").read_text())["game"]:
        here = folder / game["slug"]
        here.mkdir(parents=True)
        page = {"sizes": "sizes.json"}
        (here / "index.html").write_text(f'<script id="release" type="application/json">{json.dumps(page)}</script>')
        (here / "sizes.json").write_text(json.dumps({"start": {"game_bg.wasm": 4_000}}))
        if "demo" in game:
            (here / "source.zip").write_bytes(b"PK")
        (here / "game_bg.wasm").write_bytes(b"\0asm" * 1_000)


def built(folder):
    return {path.relative_to(folder).as_posix(): path.read_bytes() for path in folder.rglob("*") if path.is_file()}


class SiteTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.scratch = tempfile.TemporaryDirectory()
        cls.work = Path(cls.scratch.name)
        stand_ins(cls.work / "games")
        cls.links = build.build(cls.work / "site", cls.work / "games")

    @classmethod
    def tearDownClass(cls):
        cls.scratch.cleanup()

    def test_the_same_input_gives_the_same_bytes(self):
        build.build(self.work / "again", self.work / "games")
        self.assertEqual(built(self.work / "site"), built(self.work / "again"))

    def test_only_an_empty_folder_or_an_earlier_site_is_written_over(self):
        with tempfile.TemporaryDirectory() as scratch:
            folder = Path(scratch) / "somebody's"
            kept = folder / "keep/file.txt"
            kept.parent.mkdir(parents=True)
            kept.write_text("mine")
            with self.assertRaisesRegex(SystemExit, "already holds something"):
                build.build(folder, self.work / "games")
            self.assertEqual(built(folder), {"keep/file.txt": b"mine"})
            shutil.rmtree(folder / "keep")
            build.build(folder, self.work / "games")
            (folder / "stale.html").write_text("from before")
            build.build(folder, self.work / "games")
            self.assertEqual(built(folder), built(self.work / "site"))
            # A site that somebody keeps in Git has a history beside it.
            (folder / ".git").mkdir()
            with self.assertRaisesRegex(SystemExit, "already holds something"):
                build.build(folder, self.work / "games")
            self.assertEqual([path.name for path in Path(scratch).iterdir()], [folder.name])

    def test_every_chapter_has_a_page_and_a_place_in_the_search(self):
        chapters = {file[:-3] + ".html" for file, _, _ in build.sdk_book.chapters()}
        self.assertLessEqual(chapters, {path.name for path in (self.work / "site/book").iterdir()})
        index = json.loads((self.work / "site/book/search.json").read_text())
        self.assertEqual(chapters, {section[0] for section in index})
        self.assertGreater(self.links, 1_000)

    def test_a_dead_link_and_a_file_of_another_site_stop_the_build(self):
        with tempfile.TemporaryDirectory() as scratch:
            page = Path(scratch) / "index.html"
            (Path(scratch) / "Here.html").write_text('<h2 id="there">')
            for text, said in [('<a href="here.html">', "no here.html"), ('<a href="Here.html#gone">', "no such place"),
                               ('<img src="https://example.com/a.png">', "from another site"),
                               ('<img src="Here.html" srcset="gone.webp 800w">', "no gone.webp")]:
                page.write_text(text)
                with self.assertRaisesRegex(SystemExit, said):
                    build.check(Path(scratch))
            page.write_text('<a href="Here.html#there"><a href="https://example.com/">')
            build.check(Path(scratch))

    def test_a_game_that_was_not_exported_is_named(self):
        with tempfile.TemporaryDirectory() as empty:
            with self.assertRaisesRegex(SystemExit, "site/games.py coast"):
                build.games(Path(empty))
            with redirect_stdout(io.StringIO()) as told:
                self.assertEqual(build.games(Path(empty), some=True), [])
            self.assertIn("coast", told.getvalue())

    def test_the_server_answers_as_github_pages_does(self):
        server = serve.server(self.work / "site")
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)

        def ask(path, **headers):
            line = http.client.HTTPConnection(*server.server_address)
            line.request("GET", path, headers={name.replace("_", "-"): value for name, value in headers.items()})
            answer = line.getresponse()
            body = answer.read()
            line.close()
            return answer, body

        answer, body = ask("/games/rollaway/game_bg.wasm", accept_encoding="gzip, br")
        self.assertEqual((answer.status, answer.getheader("content-type")), (200, "application/wasm"))
        self.assertEqual(answer.getheader("content-encoding"), "gzip")
        self.assertLess(len(body), 1_000)
        self.assertEqual(ask("/play")[0].getheader("location"), "/play/")
        self.assertEqual(ask("/book/rules")[0].status, 200)
        self.assertEqual(ask("/style.css", if_none_match=ask("/style.css")[0].getheader("etag"))[0].status, 304)
        for missing in ("/Play/", "/book/Rules.html", "/../facts.toml", "/nothing/at/all"):
            answer, body = ask(missing)
            self.assertEqual(answer.status, 404, missing)
            self.assertIn(b"nothing at this address", body)
        self.assertFalse([name for name, _ in answer.getheaders() if name.lower().startswith("cross-origin")])


if __name__ == "__main__":
    unittest.main()
