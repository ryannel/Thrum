"""Drive rust-analyzer as an editor does, over the language server protocol."""

import json
from pathlib import Path
import subprocess
import threading
import time


class Editor:
    """An editor with a game's folder open. Files are written by `change` and `save`."""

    def __init__(self, analyzer, game, env):
        self.game = Path(game).resolve()
        self.answers, self.found, self.settled, self.version = {}, {}, False, 1
        self.asked, self.sending = 0, threading.Lock()
        self.process = subprocess.Popen([str(analyzer)], cwd=self.game, env=env, stdin=subprocess.PIPE,
                                        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        threading.Thread(target=self._read, daemon=True).start()
        able = {"window": {"workDoneProgress": True}, "experimental": {"serverStatusNotification": True},
                "workspace": {"didChangeWatchedFiles": {"dynamicRegistration": True}},
                "textDocument": {"synchronization": {"didSave": True}, "hover": {"contentFormat": ["markdown"]}}}
        self.ask("initialize", {"processId": None, "rootUri": self.game.as_uri(), "capabilities": able,
                                "workspaceFolders": [{"uri": self.game.as_uri(), "name": "game"}]})
        self.tell("initialized", {})

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.process.kill()
        self.process.wait()

    def _send(self, message):
        body = json.dumps({"jsonrpc": "2.0", **message}).encode()
        with self.sending:
            self.process.stdin.write(b"Content-Length: %d\r\n\r\n%b" % (len(body), body))
            self.process.stdin.flush()

    def _read(self):
        while True:
            size = 0
            while line := self.process.stdout.readline().strip():
                if line.lower().startswith(b"content-length:"):
                    size = int(line.split(b":")[1])
            if not size:
                return
            message = json.loads(self.process.stdout.read(size))
            method = message.get("method")
            if method is None:
                self.answers[message["id"]] = message
            elif "id" in message:
                # It asks for settings, and to be told of changed files, which `changed` does.
                self._send({"id": message["id"], "result": None})
            elif method == "textDocument/publishDiagnostics":
                self.found[message["params"]["uri"]] = message["params"]["diagnostics"]
            elif method == "experimental/serverStatus":
                self.settled = message["params"]["quiescent"]

    def tell(self, method, params):
        self._send({"method": method, "params": params})

    def ask(self, method, params, seconds=120):
        self.asked += 1
        number = self.asked
        self._send({"id": number, "method": method, "params": params})
        answer = self.wait(lambda: self.answers.pop(number, None), seconds, method)
        # A question that a change overtook is asked again.
        if answer.get("error", {}).get("code") in (-32801, -32802):
            return self.ask(method, params, seconds)
        if "error" in answer:
            raise RuntimeError(f"{method}: {answer['error']}")
        return answer["result"]

    def wait(self, ready, seconds, what):
        """The first answer of `ready` that is not empty."""
        end = time.time() + seconds
        while not (answer := ready()):
            if time.time() > end or self.process.poll() is not None:
                raise TimeoutError(f"rust-analyzer never came to: {what}")
            time.sleep(0.02)
        return answer

    def uri(self, name):
        return (self.game / name).as_uri()

    def open(self, name):
        text = (self.game / name).read_text()
        self.tell("textDocument/didOpen", {"textDocument": {
            "uri": self.uri(name), "languageId": "rust", "version": self.version, "text": text}})

    def save(self, name, text):
        self.version += 1
        (self.game / name).write_text(text)
        self.tell("textDocument/didChange", {"textDocument": {"uri": self.uri(name), "version": self.version},
                                             "contentChanges": [{"text": text}]})
        self.tell("textDocument/didSave", {"textDocument": {"uri": self.uri(name)}})

    def changed(self, *names):
        """Say that files changed on the disk, as an editor's watcher does."""
        self.tell("workspace/didChangeWatchedFiles", {"changes": [{"uri": self.uri(n), "type": 2} for n in names]})

    def at(self, name, word, into=1):
        """Where a word first stands in a file."""
        text = (self.game / name).read_text()
        offset = text.index(word) + into
        line = text.count("\n", 0, offset)
        return {"textDocument": {"uri": self.uri(name)},
                "position": {"line": line, "character": offset - (text.rfind("\n", 0, offset) + 1)}}

    def explains(self, name, word):
        hover = self.ask("textDocument/hover", self.at(name, word))
        return hover["contents"]["value"] if hover else ""

    def opens(self, name, word):
        """The file that says what a word is, which "go to definition" opens."""
        places = self.ask("textDocument/definition", self.at(name, word))
        return Path(places[0].get("targetUri") or places[0]["uri"]).as_posix().removeprefix("file:") if places else ""

    def mistakes(self, name, source=None):
        return [found["message"] for found in self.found.get(self.uri(name), [])
                if source is None or found.get("source") == source]
