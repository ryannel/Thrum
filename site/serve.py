#!/usr/bin/env python3
"""Serve the built site on this Mac the way GitHub Pages does.

    python3 site/serve.py [--folder target/site] [--port 8000] [--rate BYTES_A_SECOND]

Capitals matter, text and programs go out as gzip, a file may be kept for ten minutes, a folder needs its slash,
a page may leave out `.html`, and what is missing is answered with 404.html. No header is the site's own.
`--rate` makes every answer as slow as a slow line.
"""
import argparse
import gzip
import hashlib
from functools import cache
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import sys
import time
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
TYPES = {
    ".html": "text/html; charset=utf-8", ".css": "text/css; charset=utf-8", ".js": "application/javascript; charset=utf-8",
    ".mjs": "application/javascript; charset=utf-8", ".json": "application/json; charset=utf-8",
    ".txt": "text/plain; charset=utf-8", ".md": "text/markdown; charset=utf-8", ".wasm": "application/wasm",
    ".xml": "application/xml", ".svg": "image/svg+xml", ".webp": "image/webp", ".jpg": "image/jpeg", ".png": "image/png",
    ".mp4": "video/mp4", ".woff2": "font/woff2", ".zip": "application/zip",
}
# What is packed already. A file of no known kind, such as those of a game's store, goes out packed.
AS_IT_IS = {".webp", ".jpg", ".png", ".mp4", ".woff2", ".zip"}


def exists(folder, parts):
    """The file these names lead to, with their capitals as written, or None."""
    here = folder
    for part in parts:
        if part in (".", "..") or not here.is_dir() or part not in names(here):
            return None
        here /= part
    return here


@cache
def names(folder):
    return frozenset(path.name for path in folder.iterdir())


@cache
def body(path):
    raw = path.read_bytes()
    return raw, None if path.suffix in AS_IT_IS else gzip.compress(raw, 6, mtime=0)


class Page(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    folder, rate, log = None, None, None

    def do_HEAD(self):
        self.do_GET()

    def do_GET(self):
        path = unquote(urlsplit(self.path).path)
        parts = [part for part in path.split("/") if part]
        file, status = exists(self.folder, parts), 200
        if file and file.is_dir():
            if not path.endswith("/"):
                self.send_response(301)
                self.send_header("Location", urlsplit(self.path).path + "/")
                self.send_header("Content-Length", "0")
                return self.end_headers()
            file = exists(self.folder, [*parts, "index.html"])
        elif not file and parts and not path.endswith("/"):
            file = exists(self.folder, [*parts[:-1], parts[-1] + ".html"])
        if not file:
            file, status = exists(self.folder, ["404.html"]), 404
        if not file:
            return self.send_error(404)
        raw, packed = body(file)
        tag = f'W/"{hashlib.sha256(raw).hexdigest()[:20]}"'
        if status == 200 and self.headers.get("If-None-Match") == tag:
            self.send_response(304)
            self.send_header("ETag", tag)
            self.send_header("Content-Length", "0")
            return self.end_headers()
        first, last = 0, len(raw) - 1
        asked = self.headers.get("Range", "")
        if status == 200 and packed is None and asked.startswith("bytes=") and "," not in asked:
            left, _, right = asked[6:].partition("-")
            first, last = (int(left), int(right) if right else last) if left else (max(0, len(raw) - int(right)), last)
            status = 206
        packs = packed is not None and "gzip" in self.headers.get("Accept-Encoding", "")
        answer = packed if packs else raw[first:last + 1]
        self.send_response(status)
        self.send_header("Content-Type", TYPES.get(file.suffix, "application/octet-stream"))
        self.send_header("Content-Length", str(len(answer)))
        self.send_header("Cache-Control", "max-age=600")
        self.send_header("ETag", tag)
        self.send_header("Accept-Ranges", "bytes")
        if status == 206:
            self.send_header("Content-Range", f"bytes {first}-{last}/{len(raw)}")
        if packs:
            self.send_header("Content-Encoding", "gzip")
        self.send_header("Vary", "Accept-Encoding")
        self.end_headers()
        if self.command == "HEAD":
            return
        step = max(1, self.rate // 20) if self.rate else len(answer) or 1
        try:
            for at in range(0, len(answer), step):
                self.wfile.write(answer[at:at + step])
                if self.rate:
                    time.sleep(0.05)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def log_message(self, form, *words):
        if self.log:
            super().log_message(form, *words)


class Server(ThreadingHTTPServer):
    def handle_error(self, request, client_address):
        """A browser that hangs up in the middle, as one does when its page is left, is no error."""
        if not isinstance(sys.exc_info()[1], ConnectionError):
            super().handle_error(request, client_address)


def server(folder, port=0, rate=None, log=False):
    kind = type("Site", (Page,), {"folder": Path(folder).resolve(), "rate": rate, "log": log})
    return Server(("127.0.0.1", port), kind)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--folder", type=Path, default=ROOT / "target/site")
    parser.add_argument("--port", type=int, default=8000)
    parser.add_argument("--rate", type=int)
    parser.add_argument("--log", action="store_true")
    args = parser.parse_args()
    if not args.folder.is_dir():
        parser.error(f"{args.folder} is no folder. Build one first: python3 site/build.py")
    here = server(args.folder, args.port, args.rate, args.log)
    print(f"http://localhost:{here.server_address[1]}/", flush=True)
    try:
        here.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
