"""Find checkout script inputs without importing or executing the suite under inspection."""

import ast
import json
import posixpath
import re
import sys
import tokenize
from pathlib import Path as LocalPath, PurePosixPath as Path

SCRIPTS = Path("scripts")
LAUNCH = {f"subprocess.{method}" for method in ("run", "Popen", "call", "check_call", "check_output")}
# The matrix runner passes these source-owned choices through argparse to import_module.
MODULE_CHOICES = {"scripts/exact_baselines_native.py": "MATRICES"}
# ESM relative specifiers, not arbitrary strings in JS source.
ESM = re.compile(
    r"""^\s*(?:import\s*(?:[^;'"]*?\bfrom\s*)?|export\s+[^;'"]*?\bfrom\s*)"""
    r"""(['"])(\.{1,2}/[^'"]+)\1""",
    re.MULTILINE,
)


def text(node):
    return node.value if isinstance(node, ast.Constant) and isinstance(node.value, str) else None


def name(node):
    if isinstance(node, ast.Name):
        return node.id
    if isinstance(node, ast.Attribute):
        owner = name(node.value)
        return f"{owner}.{node.attr}" if owner else None
    return None


def checkout_path(node, paths, source):
    """Recognize path expressions anchored in this checkout, not scratch fixture strings."""
    if isinstance(node, ast.Name):
        return paths.get(node.id)
    if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Div):
        base, child = checkout_path(node.left, paths, source), text(node.right)
        if base is not None and child is not None:
            return base / child
    if isinstance(node, ast.Attribute) and node.attr == "parent":
        base = checkout_path(node.value, paths, source)
        return None if base is None else base.parent
    if isinstance(node, ast.Subscript) and isinstance(node.value, ast.Attribute):
        if node.value.attr == "parents" and isinstance(node.slice, ast.Constant):
            index = node.slice.value
            base = checkout_path(node.value.value, paths, source)
            if base is not None and type(index) is int and 0 <= index < len(base.parents):
                return base.parents[index]
    if isinstance(node, ast.Call):
        if name(node.func) in {"Path", "pathlib.Path"} and len(node.args) == 1:
            if name(node.args[0]) == "__file__":
                return source
            return checkout_path(node.args[0], paths, source)
        if isinstance(node.func, ast.Attribute):
            base = checkout_path(node.func.value, paths, source)
            if base is not None:
                if node.func.attr in {"resolve", "absolute"} and not node.args:
                    return base
                if node.func.attr == "with_name" and len(node.args) == 1:
                    child = text(node.args[0])
                    if child and "/" not in child:
                        return base.parent / child
    return None


def python_inputs(source, candidates):
    with tokenize.open(source) as stream:
        nodes = list(ast.walk(ast.parse(stream.read(), filename=str(source))))
    paths = {}
    choices = None
    choice_name = MODULE_CHOICES.get(str(source))
    # Repository roots and fixed paths are established by module-level bindings.
    # Do not let a scratch path named 'root' stand in for the checkout.
    for node in nodes[0].body:
        if isinstance(node, ast.Assign):
            path = checkout_path(node.value, paths, source)
            for target in node.targets:
                if isinstance(target, ast.Name):
                    paths[target.id] = path
                    if choice_name == target.id and isinstance(node.value, (ast.List, ast.Tuple)):
                        choices = [text(value) for value in node.value.elts]

    edges = set()

    def add(path):
        if path is not None:
            path = posixpath.normpath(path)
            if path in candidates:
                edges.add(path)

    def module(base, dotted):
        parts = dotted.split(".") if dotted else []
        if not all(part.isidentifier() for part in parts):
            return
        for part in parts:
            base /= part
            add(base / "__init__.py")
        if parts:
            add(base.with_suffix(".py"))

    def absolute(dotted):
        module(SCRIPTS, dotted)
        if dotted == "scripts" or dotted.startswith("scripts."):
            module(Path("."), dotted)
        elif source.parent != SCRIPTS:
            # Executed scripts can also import from the directory of their entry point.
            module(source.parent, dotted)

    for node in nodes:
        if isinstance(node, ast.Import):
            for alias in node.names:
                absolute(alias.name)
        elif isinstance(node, ast.ImportFrom):
            dotted = node.module or ""
            if node.level:
                if node.level > len(source.parents):
                    continue
                base = source.parents[node.level - 1]
                resolve = lambda value: module(base, value)
            else:
                resolve = absolute
            resolve(dotted)
            for alias in node.names:
                resolve(f"{dotted}.{alias.name}" if dotted else alias.name)
        elif isinstance(node, (ast.BinOp, ast.Call)):
            add(checkout_path(node, paths, source))
            if not isinstance(node, ast.Call) or not node.args:
                continue
            call = name(node.func)
            if call in {"__import__", "importlib.import_module"}:
                if (dotted := text(node.args[0])) is not None:
                    absolute(dotted)
            if call in LAUNCH:
                argv = node.args[0]
                cwd = next((kw.value for kw in node.keywords if kw.arg == "cwd"), None)
                if isinstance(argv, (ast.List, ast.Tuple)) and (
                    cwd is None or checkout_path(cwd, paths, source) == Path(".")
                ):
                    # Only the program or interpreter's script operand, never fixture arguments.
                    for arg in argv.elts[:2]:
                        if (operand := text(arg)) and operand.startswith("scripts/"):
                            add(operand)
    if choice_name:
        if choices is None or any(dotted is None for dotted in choices):
            raise ValueError(f"{source}: cannot resolve dynamic modules from {choice_name}")
        for dotted in choices:
            absolute(dotted)
    return edges


def inputs(path, candidates):
    source = Path(path)
    if source.suffix == ".py":
        return python_inputs(source, candidates)
    if source.suffix in {".js", ".mjs"}:
        with open(path, encoding="utf-8") as stream:
            return {dependency for _, spec in ESM.findall(stream.read())
                    if (dependency := posixpath.normpath(source.parent / spec)) in candidates}
    return set()


def closure(root, candidates, cache):
    pending, visited = [root], set()
    while pending:
        path = pending.pop()
        if path in visited:
            continue
        visited.add(path)
        if path not in cache:
            try:
                cache[path] = inputs(path, candidates)
            except (OSError, SyntaxError, UnicodeError, LookupError, ValueError):
                cache[path] = None
        if cache[path] is None:
            # Keep deleted files as inputs, but no longer follow them. An error in
            # an extant source leaves the suite's inputs unestablished.
            if not LocalPath(path).exists():
                continue
            return None
        pending.extend(cache[path])
    return sorted(visited)


if __name__ == "__main__":
    candidates, roots = json.load(sys.stdin)
    cache = {}
    candidates = set(candidates)
    json.dump({root: closure(root, candidates, cache) for root in roots}, sys.stdout)
