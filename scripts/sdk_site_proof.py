#!/usr/bin/env python3
"""Build, scan, serve and play the book's site (GAME-SDK WP97).

  python3 scripts/sdk_site_proof.py site            (WP97.1)
  python3 scripts/sdk_site_proof.py playable-book   (WP97.2, takes the chrome lock)

`site` exports Rockfall and Skylark for the web, builds the site with scripts/sdk_site.py and
records its manifest and link scan. `playable-book` copies that built folder away, serves the
copy with a plain static server and drives it in Chrome: navigation, both widths, and both games
played inside their chapters, with page and submitted-frame (T2) captures. Records go to
.orchestrate/evidence/GAME-SDK/WP97/<mode>/, which .orchestrate/evidence/GAME-SDK/WP97/check.py
reads.
"""

import argparse
from contextlib import contextmanager
from html.parser import HTMLParser
import json
import os
from pathlib import Path
import posixpath
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from urllib.parse import urlsplit, unquote

sys.path.insert(0, str(Path(__file__).resolve().parent))
import sdk_book  # noqa: E402
import sdk_site  # noqa: E402

ROOT = sdk_site.ROOT
EVIDENCE = ROOT / ".orchestrate" / "evidence" / "GAME-SDK" / "WP97"
WORK = ROOT / "tmp" / "wp97"
SITE = WORK / "site"


def revision():
    return subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, check=True, capture_output=True,
                          text=True).stdout.strip()


def clean_tree():
    status = subprocess.run(["git", "status", "--porcelain", "--untracked-files=no"], cwd=ROOT, check=True,
                            capture_output=True, text=True).stdout
    return status.strip() == ""


def write_json(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n")


def fresh(folder):
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir(parents=True)
    return folder


# ---------------------------------------------------------------- the link scan


class Links(HTMLParser):
    ATTRIBUTES = {"a": "href", "link": "href", "script": "src", "img": "src", "iframe": "src",
                  "source": "src", "button": "data-src"}

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.links, self.ids = [], set()

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if attrs.get("id"):
            self.ids.add(attrs["id"])
        if tag == "a" and attrs.get("name"):
            self.ids.add(attrs["name"])
        wanted = self.ATTRIBUTES.get(tag)
        if wanted and attrs.get(wanted) is not None:
            self.links.append((tag, attrs[wanted]))


def parse(page):
    parser = Links()
    parser.feed(page.read_text(errors="replace"))
    return parser


def scan(site):
    """Every link of every built page: inside the folder and arriving, or another website's."""
    site = Path(site).resolve()
    pages = sorted(site.rglob("*.html"))
    parsed = {page.relative_to(site).as_posix(): parse(page) for page in pages}
    external, broken, outside, missing_anchor = {}, [], [], []
    internal = scripted = 0
    urls = set()
    checkout = str(ROOT)
    for name, parser in parsed.items():
        for tag, link in parser.links:
            parts = urlsplit(link)
            if parts.scheme in ("http", "https", "mailto"):
                external.setdefault(f"{parts.scheme}://{parts.netloc}" if parts.netloc else link, set()).add(name)
                urls.add(link)
                continue
            # Inline URLs carry their content and point at no file: rustdoc's javascript:void(0)
            # buttons and the pages' empty data: icon.
            if parts.scheme in ("javascript", "data"):
                scripted += 1
                continue
            if parts.scheme or link.startswith(("/", "\\")) or checkout in link:
                outside.append({"page": name, "link": link})
                continue
            if not parts.path:
                target = name
            else:
                target = posixpath.normpath(posixpath.join(posixpath.dirname(name), unquote(parts.path)))
            if target.startswith("../") or target == "..":
                outside.append({"page": name, "link": link})
                continue
            internal += 1
            path = site / target
            if path.is_dir():
                path = path / "index.html"
                target = posixpath.join(target, "index.html")
            if not path.is_file():
                broken.append({"page": name, "link": link})
                continue
            fragment = parts.fragment
            # Rustdoc's source pages take line ranges (#12-40) that its script resolves.
            if fragment and target in parsed and not re.fullmatch(r"\d+(-\d+)?", fragment):
                if not {fragment, unquote(fragment)} & parsed[target].ids:
                    missing_anchor.append({"page": name, "link": link})
    return {
        "pages": len(pages),
        "internal_links": internal,
        "inline_urls": scripted,
        "external": {site_: sorted(where)[:5] + ([f"... {len(where) - 5} more"] if len(where) > 5 else [])
                     for site_, where in sorted(external.items())},
        "external_urls": sorted(urls),
        "outside": outside,
        "broken": broken,
        "missing_anchor": missing_anchor,
    }


def leaks(site):
    """Files that name this checkout or the home folder: what a built page must never point at."""
    marks = [os.fsencode(ROOT), os.fsencode(Path.home())]
    found = {}
    for path in sorted(Path(site).rglob("*")):
        if path.is_file():
            data = path.read_bytes()
            hits = [mark.decode() for mark in marks if mark in data]
            if hits:
                found[path.relative_to(site).as_posix()] = hits
    return found


# ---------------------------------------------------------------- site (WP97.1)


def site(output):
    log = (output / "build.log").open("w")
    exports = WORK / "exports"
    fresh(exports)
    started = time.monotonic()
    made = {name: sdk_site.export(name, exports / name, log) for name in sdk_site.GAMES}
    files = sdk_site.build(SITE, made, log)
    log.close()
    built_seconds = round(time.monotonic() - started, 1)
    write_json(output / "manifest.json", files)
    by_path = {entry["path"]: entry for entry in files}

    chapters = sdk_book.chapter_files()
    for chapter in chapters:
        page = chapter[:-3] + ".html"
        assert page in by_path, f"missing page {page}"
        assert (SITE / chapter).read_bytes() == (sdk_book.BOOK / chapter).read_bytes(), chapter
    for name in ("llms.txt", "llms-full.txt"):
        assert (SITE / name).read_bytes() == (sdk_book.BOOK / name).read_bytes(), f"{name} differs"
    linked = re.findall(r"\]\(([a-z0-9-]+\.md)\)", (SITE / "llms.txt").read_text())
    assert linked == chapters, (linked, chapters)
    assert all((SITE / file).is_file() for file in linked)
    engine = [path for path in by_path if Path(path).stem in {Path(p).stem for p in sdk_book.ENGINE_PAGES}
              and "/" not in path]
    assert not engine, f"engine pages in the site: {engine}"
    reference = f"{sdk_site.REFERENCE}/{sdk_site.sdk_crate()}/index.html"
    assert reference in by_path, reference
    for name, game in sdk_site.GAMES.items():
        assert f"games/{name}/index.html" in by_path and f"games/{name}/game_bg.wasm" in by_path, name
        assert f'data-src="games/{name}/index.html"' in (SITE / (game["chapter"][:-3] + ".html")).read_text()

    links = scan(SITE)
    write_json(output / "links.json", links)
    assert not links["outside"], links["outside"][:10]
    assert not links["broken"], links["broken"][:10]
    assert not links["missing_anchor"], links["missing_anchor"][:10]
    leaked = leaks(SITE)
    write_json(output / "leaks.json", leaked)
    pages_leaking = [path for path in leaked if path.endswith((".html", ".md", ".txt", ".css", ".js"))]
    assert not pages_leaking, pages_leaking

    record = {
        "pass": True, "mode": "site", "revision": revision(), "clean_tree": clean_tree(),
        "built_seconds": built_seconds, "files": len(files), "bytes": sum(entry["bytes"] for entry in files),
        "chapters": chapters,
        "pages": [entry["path"] for entry in files if entry["path"].endswith(".html")
                  and not entry["path"].startswith((sdk_site.REFERENCE + "/", "games/"))],
        "reference_pages": sum(1 for entry in files if entry["path"].startswith(sdk_site.REFERENCE + "/")
                               and entry["path"].endswith(".html")),
        "games": {name: {"chapter": game["chapter"], "bytes": sum(entry["bytes"] for entry in files
                                                                    if entry["path"].startswith(f"games/{name}/"))}
                  for name, game in sdk_site.GAMES.items()},
        "llms": {name: by_path[name]["sha256"] for name in ("llms.txt", "llms-full.txt")},
        "links": {key: links[key] if isinstance(links[key], int) else len(links[key])
                  for key in ("pages", "internal_links", "external", "outside", "broken", "missing_anchor")},
        "external_sites": sorted(links["external"]),
        "binary_files_naming_checkout": sorted(leaked),
    }
    write_json(output / "pass.json", record)
    return record


# ---------------------------------------------------------------- playable-book (WP97.2)


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def listening(port):
    try:
        socket.create_connection(("127.0.0.1", port), timeout=1).close()
        return True
    except OSError:
        return False


@contextmanager
def served(folder, log):
    """A plain static file server of the folder."""
    port = free_port()
    with log.open("w") as sink:
        server = subprocess.Popen([sys.executable, "-m", "http.server", str(port), "--bind", "127.0.0.1",
                                   "--directory", folder], stdout=sink, stderr=subprocess.STDOUT)
    try:
        end = time.monotonic() + 10
        while not listening(port):
            assert time.monotonic() < end and server.poll() is None, "static server did not start"
            time.sleep(0.05)
        yield f"http://127.0.0.1:{port}/"
    finally:
        server.terminate()
        server.wait(timeout=10)


def playable_book(output):
    built = json.loads((EVIDENCE / "site" / "pass.json").read_text())
    assert built["revision"] == revision(), "build the site at this revision first: sdk_site_proof.py site"
    assert (SITE / "index.html").is_file(), SITE
    with tempfile.TemporaryDirectory(prefix="thrum-wp97-") as scratch:
        # An isolated copy: no path back to the checkout, served from a folder of its own.
        copy = Path(scratch) / "book"
        shutil.copytree(SITE, copy)
        assert sdk_site.manifest(copy) == json.loads((EVIDENCE / "site" / "manifest.json").read_text()), \
            "the copy differs from the recorded build"
        server_log = output / "static-server.log"
        with served(copy, server_log) as url:
            profile = Path(scratch) / "chrome"
            pages = [chapter[:-3] + ".html" for chapter in sdk_book.chapter_files()]
            plan = {
                "url": url, "output": str(output), "profile": str(profile), "chapters": pages,
                "titles": [title for _, title, _ in sdk_book.chapters()],
                "reference": f"{sdk_site.REFERENCE}/{sdk_site.sdk_crate()}/index.html",
                "games": {name: {"page": game["chapter"][:-3] + ".html", "keys": GAME_KEYS[name]}
                          for name, game in sdk_site.GAMES.items()},
                "long": "input.html",
            }
            write_json(output / "plan.json", plan)
            with (output / "driver.log").open("w") as log:
                result = subprocess.run(["node", ROOT / "scripts" / "sdk_site_browser.mjs", output / "plan.json"],
                                        cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, timeout=1500)
            assert result.returncode == 0, f"Chrome driver failed: {output / 'driver.log'}"
    report = json.loads((output / "browser.json").read_text())
    rgba_pictures(output)
    requests = served_requests(server_log)
    failed = [row for row in requests if row[1] not in (200, 304) and row[0] != "/favicon.ico"]
    assert not failed, failed[:10]
    report["requests"] = {"count": len(requests), "failed": failed}
    verify_play(report)
    record = {"pass": True, "mode": "playable-book", "revision": revision(), "clean_tree": clean_tree(),
              "site_revision": built["revision"], **report}
    write_json(output / "pass.json", record)
    return record


# Keys each game answers, and the one that moves its player to the right.
GAME_KEYS = {"rockfall": {"right": "KeyD", "left": "KeyA", "other": ["ArrowRight", "ArrowLeft"]},
             "skylark": {"right": "KeyD", "left": "KeyA", "jump": "Space", "other": ["ArrowRight"]}}


def verify_play(report):
    assert report["webgpu"]["feature_status"] == "enabled", report["webgpu"]
    for name in sdk_site.GAMES:
        game = report["games"][name]
        assert game["adapter"] and not game["adapter"].get("isFallbackAdapter"), game["adapter"]
        assert game["ticks_after"] > game["ticks_before"], game
        assert game["moved_right"], game
        assert game["submitted_frame"]["sampled_colours"] > 4, game["submitted_frame"]
        assert "jump" not in game or game["jump"]["rose"], game["jump"]
        assert game["page_scroll_during_keys"] == 0, game
        assert game["after_scroll_past"]["ticks_advanced"] and game["after_scroll_past"]["page_usable"], game
    nav = report["navigation"]
    assert all(step["ok"] for step in nav["steps"]), [step for step in nav["steps"] if not step["ok"]]
    for width in ("1440", "390"):
        overflow = report["widths"][width]
        assert not overflow["overflowing"], overflow["overflowing"]


def served_requests(log):
    found = []
    for line in log.read_text().splitlines():
        if match := re.search(r'"GET (\S+) HTTP/[\d.]+" (\d{3})', line):
            found.append((match[1], int(match[2])))
    return found


def rgba_pictures(output):
    """The driver keeps submitted frames as raw RGBA beside their size; store them as PNGs."""
    import struct
    import zlib
    for raw in sorted(output.glob("*.rgba")):
        meta = json.loads(raw.with_suffix(".rgba.json").read_text())
        width, height = int(meta["width"]), int(meta["height"])
        data = raw.read_bytes()
        rows = b"".join(b"\x00" + data[y * width * 4:(y + 1) * width * 4] for y in range(height))

        def chunk(kind, body):
            return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
        png = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
               + chunk(b"IDAT", zlib.compress(rows, 6)) + chunk(b"IEND", b""))
        raw.with_suffix(".png").write_bytes(png)
        raw.unlink()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("mode", choices=("site", "playable-book"))
    args = parser.parse_args()
    output = fresh(EVIDENCE / args.mode)
    record = site(output) if args.mode == "site" else playable_book(output)
    print(json.dumps({key: record[key] for key in record if key in ("pass", "mode", "revision", "files", "links",
                                                                       "navigation", "widths")}, indent=2))


if __name__ == "__main__":
    main()
