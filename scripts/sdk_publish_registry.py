"""Loopback sparse Cargo registry for SDK packaging proofs.

The registry serves engine archives made by Cargo and exact released archives
from Cargo's existing crates.io cache. It never accepts a publish request.
Beside it are the files that a release has its crates fetch.
"""

from contextlib import contextmanager
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import tarfile
import threading
import time
import tomllib

CRATES_IO = "https://github.com/rust-lang/crates.io-index"


def crates_cache(cargo_home):
    registries = cargo_home / "registry"
    # Cargo's sparse crates.io index. Ignore custom registries in the maker's cache.
    for index in sorted((registries / "index").glob("index.crates.io-*")):
        archives = registries / "cache" / index.name
        if archives.is_dir():
            return index / ".cache", archives
    raise RuntimeError("Cargo's sparse crates.io cache is missing")


def index_path(name):
    if len(name) < 3:
        return f"{len(name)}/{name}"
    if len(name) == 3:
        return f"3/{name[0]}/{name}"
    return f"{name[:2]}/{name[2:4]}/{name}"


def package_index(archive, release_index=None):
    with tarfile.open(archive, "r:gz") as tar:
        manifest = tomllib.loads(tar.extractfile(f"{archive.stem}/Cargo.toml").read().decode())
    package = manifest["package"]
    deps = []
    for target, scope in [(None, manifest), *manifest.get("target", {}).items()]:
        for section, kind in [("dependencies", "normal"), ("build-dependencies", "build"),
                              ("dev-dependencies", "dev")]:
            for alias, dependency in scope.get(section, {}).items():
                if isinstance(dependency, str):
                    dependency = {"version": dependency}
                name = dependency.get("package", alias)
                deps.append({
                    "name": alias, "package": dependency.get("package"),
                    "req": dependency["version"], "kind": kind, "target": target,
                    "default_features": dependency.get("default-features", True),
                    "features": dependency.get("features", []), "optional": dependency.get("optional", False),
                    "registry": (release_index if name.startswith("thrum-") else CRATES_IO)
                    if release_index else None,
                })
    return {
        "name": package["name"], "vers": package["version"], "deps": deps,
        "cksum": hashlib.sha256(archive.read_bytes()).hexdigest(),
        "features": {}, "features2": manifest.get("features", {}), "v": 2,
        "yanked": False, "rust_version": package.get("rust-version"), "links": package.get("links"),
    }


class Downloads:
    """A folder of files to fetch, and what may happen to one on its way."""

    def __init__(self, folder):
        self.folder = folder
        # A part of a name, and "damaged" or "stopped" for what happens to that file.
        self.fault = None
        # When the last byte of each file left.
        self.sent = {}

    def send(self, handler, name):
        file = self.folder / name
        if ".." in name or not file.is_file():
            handler.send_error(404)
            return
        size = file.stat().st_size
        fault = self.fault[1] if self.fault and self.fault[0] in name else None
        handler.send_response(200)
        handler.send_header("Content-Length", str(size))
        handler.end_headers()
        left = size // 2 if fault == "stopped" else size
        with file.open("rb") as data:
            while left and (block := data.read(min(left, 1 << 20))):
                left -= len(block)
                if fault == "damaged" and not left:
                    block = block[:-1] + bytes([block[-1] ^ 1])
                handler.wfile.write(block)
        if fault == "stopped":
            handler.close_connection = True
            return
        self.sent[name] = time.time()


@contextmanager
def serve(cargo_home, archives_folder, version, port=0, downloads=None):
    index_cache, archive_cache = crates_cache(cargo_home)

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, _format, *_args):
            pass

        def do_GET(self):
            if downloads and self.path.startswith("/downloads/"):
                downloads.send(self, self.path.removeprefix("/downloads/"))
                return
            data = self.payload()
            if data is None:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def payload(self):
            route = self.path.strip("/").split("/")
            if len(route) < 2 or route[0] not in ("package", "release"):
                return None
            staging = route[0] == "package"
            if route[1:] == ["config.json"]:
                return json.dumps({"dl": f"http://127.0.0.1:{self.server.server_port}/{route[0]}/api/{{crate}}/{{version}}"}).encode()
            if len(route) == 4 and route[1] == "api":
                name, release = route[2:]
                file = archives_folder / f"{name}-{release}.crate"
                if not file.is_file() and staging:
                    file = archive_cache / file.name
                return file.read_bytes() if file.is_file() else None
            name = route[-1]
            if "/".join(route[1:]) != index_path(name):
                return None
            file = archives_folder / f"{name}-{version}.crate"
            if file.is_file():
                release_index = None if staging else f"sparse+http://127.0.0.1:{self.server.server_port}/release/"
                return (json.dumps(package_index(file, release_index)) + "\n").encode()
            cached = index_cache / index_path(name)
            if staging and cached.is_file():
                return b"\n".join(line for line in cached.read_bytes().split(b"\0")
                                  if line.startswith(b'{"name"')) + b"\n"
            return None

    with ThreadingHTTPServer(("127.0.0.1", port), Handler) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield f"sparse+http://127.0.0.1:{server.server_port}"
        finally:
            server.shutdown()
            thread.join()
