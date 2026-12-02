"""Find checkout script inputs by name without importing or executing a suite."""

import ast
import json
import re
import sys
import tokenize
from collections import defaultdict
from pathlib import Path, PurePosixPath

SCRIPTS = PurePosixPath("scripts")


def modules(base, dotted):
    """Include package initializers as well as a possible final module."""
    if not dotted:
        return
    for part in dotted.split("."):
        base /= part
        yield str(base / "__init__.py")
    yield str(base.with_suffix(".py"))


def imports(source, tree):
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            names = [alias.name for alias in node.names]
        elif isinstance(node, ast.ImportFrom):
            dotted = node.module or ""
            names = [dotted]
            names.extend(".".join(filter(None, (dotted, alias.name)))
                         for alias in node.names if alias.name != "*")
        else:
            continue
        level = node.level if isinstance(node, ast.ImportFrom) else 0
        for dotted in names:
            if level:
                if level <= len(source.parents):
                    base = source.parents[level - 1]
                    if dotted:
                        yield from modules(base, dotted)
                    else:
                        yield str(base / "__init__.py")
            else:
                yield from modules(SCRIPTS, dotted)
                yield from modules(source.parent, dotted)
                if dotted == "scripts" or dotted.startswith("scripts."):
                    yield from modules(PurePosixPath("."), dotted)


class ScriptInputs:
    def __init__(self, candidates, declared):
        self.candidates = set(candidates)
        self.declared = declared
        self.links = {}
        self.by_name = defaultdict(set)
        for path in self.candidates:
            self.by_name[PurePosixPath(path).name].add(path)
        # Match complete filename spellings, not prefixes of longer filenames.
        # Ambiguous basenames deliberately link to every matching checkout file.
        names = "|".join(re.escape(name) for name in sorted(self.by_name, key=lambda n: (-len(n), n)))
        self.spelling = re.compile(r"(?<![\w.-])(?:" + names + r")(?![\w-]|\.+[\w-])") if names else None

    def read_links(self, path):
        source = PurePosixPath(path)
        edges = set(self.declared.get(path, ()))
        try:
            if source.suffix == ".py":
                with tokenize.open(path) as stream:
                    text = stream.read()
                edges.update(self.candidates.intersection(imports(source, ast.parse(text, filename=path))))
            else:
                data = Path(path).read_bytes()
                if b"\0" in data:  # Binary inputs are leaves, not source.
                    return edges
                text = data.decode("utf-8")
        except FileNotFoundError:
            # A deleted input remains in the closure and matches its changed path.
            return edges
        except (OSError, SyntaxError, UnicodeError, LookupError, ValueError):
            return None  # The suite's inputs are not established.
        if self.spelling is not None:
            for name in self.spelling.findall(text):
                edges.update(self.by_name[name])
        return edges

    def closure(self, root):
        pending, visited = [root], set()
        while pending:
            path = pending.pop()
            if path in visited:
                continue
            visited.add(path)
            if path not in self.links:
                self.links[path] = self.read_links(path)
            edges = self.links[path]
            if edges is None:
                return None
            pending.extend(edges - visited)
        return sorted(visited)


if __name__ == "__main__":
    candidates, roots, declared = json.load(sys.stdin)
    scripts = ScriptInputs(candidates, declared)
    json.dump({root: scripts.closure(root) for root in roots}, sys.stdout)
