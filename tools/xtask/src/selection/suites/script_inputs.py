"""Find checkout script inputs without importing or executing the suite under inspection."""

import ast
import json
import posixpath
import re
import sys
import tokenize
from collections import defaultdict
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


class CommandOperands(ast.NodeVisitor):
    """Follow argv from a launch back to source in the same Python module."""

    def __init__(self, tree):
        self.module = tree
        self.scope = tree
        self.scopes = {}
        self.parents = {}
        self.bindings = defaultdict(list)
        self.functions = {}
        self.returns = defaultdict(list)
        self.arguments = defaultdict(list)
        self.calls = []
        self.visit(tree)
        for call in self.calls:
            target = self.callee(call)
            if target is None:
                continue
            function, bound = target
            positional = function.args.posonlyargs + function.args.args
            for parameter, value in zip(positional[bound:], call.args):
                if isinstance(value, ast.Starred):
                    break
                self.arguments[function, parameter.arg].append(value)
            for keyword in call.keywords:
                if keyword.arg:
                    self.arguments[function, keyword.arg].append(keyword.value)

    def visit(self, node):
        self.scopes[node] = self.scope
        return super().visit(node)

    def body(self, node):
        outer = self.scope
        self.parents[node] = outer
        self.scope = node
        for statement in node.body:
            self.visit(statement)
        self.scope = outer

    def visit_ClassDef(self, node):
        self.body(node)

    def visit_FunctionDef(self, node):
        self.functions[self.scope, node.name] = node
        self.body(node)

    visit_AsyncFunctionDef = visit_FunctionDef

    def visit_Return(self, node):
        if node.value is not None:
            self.returns[self.scope].append(node.value)
        self.generic_visit(node)

    def visit_Assign(self, node):
        for target in node.targets:
            if isinstance(target, ast.Name):
                self.bindings[self.scope, target.id].append(node.value)
        self.generic_visit(node)

    def visit_AnnAssign(self, node):
        if isinstance(node.target, ast.Name) and node.value is not None:
            self.bindings[self.scope, node.target.id].append(node.value)
        self.generic_visit(node)

    def visit_Call(self, node):
        self.calls.append(node)
        self.generic_visit(node)

    def enclosing(self, scope):
        while scope is not None:
            if not isinstance(scope, ast.ClassDef):
                yield scope
            scope = self.parents.get(scope)

    def callee(self, call):
        scope, function = self.scopes.get(call, self.module), call.func
        if isinstance(function, ast.Name):
            for frame in self.enclosing(scope):
                if (found := self.functions.get((frame, function.id))) is not None:
                    return found, 0
        if isinstance(function, ast.Attribute):
            owner = self.parents.get(scope)
            if isinstance(owner, ast.ClassDef):
                positional = scope.args.posonlyargs + scope.args.args
                if positional and name(function.value) == positional[0].arg:
                    if (found := self.functions.get((owner, function.attr))) is not None:
                        static = any(name(decorator) == "staticmethod" for decorator in found.decorator_list)
                        return found, int(not static)
        return None

    def alternatives(self, node):
        if isinstance(node, ast.Name):
            for scope in self.enclosing(self.scopes.get(node, self.module)):
                key = scope, node.id
                assigned = self.bindings.get(key, [])
                if isinstance(scope, (ast.FunctionDef, ast.AsyncFunctionDef)):
                    parameters = scope.args.posonlyargs + scope.args.args + scope.args.kwonlyargs
                    if any(parameter.arg == node.id for parameter in parameters):
                        return [*assigned, *self.arguments[key]]
                if assigned:
                    return assigned
        if isinstance(node, ast.Call) and (target := self.callee(node)) is not None:
            return self.returns[target[0]]
        if isinstance(node, ast.IfExp):
            return [node.body, node.orelse]
        return None

    def values(self, node, seen=frozenset()):
        if node in seen:
            return
        alternatives = self.alternatives(node)
        if alternatives is None:
            yield node, seen | {node}
        else:
            for alternative in alternatives:
                yield from self.values(alternative, seen | {node})

    def sequences(self, node, seen=frozenset()):
        """Expand statically built argv while preserving unknown operand positions."""
        for value, visited in self.values(node, seen):
            if isinstance(value, (ast.List, ast.Tuple)):
                yield from self.elements(value.elts, visited)
            elif isinstance(value, ast.BinOp) and isinstance(value.op, ast.Add):
                for left in self.sequences(value.left, visited):
                    for right in self.sequences(value.right, visited):
                        yield (*left, *right)
            else:
                # Unknown expansion could contain the executable or interpreter operand.
                yield (None,)

    def elements(self, elements, seen):
        if not any(isinstance(element, ast.Starred) for element in elements):
            yield tuple(elements)
            return
        index = next(i for i, element in enumerate(elements) if isinstance(element, ast.Starred))
        for part in self.sequences(elements[index].value, seen):
            for rest in self.elements(elements[index + 1:], seen):
                yield (*elements[:index], *part, *rest)

    def scripts(self, call, paths, source):
        keywords = {kw.arg: kw.value for kw in call.keywords}
        cwd = keywords.get("cwd")
        if cwd is not None and not any(
            text(value) == "." or isinstance(value, ast.Constant) and value.value is None
            or checkout_path(value, paths, source) == Path(".")
            for value, _ in self.values(cwd)
        ):
            return
        argv = call.args[0] if call.args else keywords.get("args")
        if argv is None:
            return
        for sequence in self.sequences(argv):
            if not sequence:
                continue
            # A checkout script can be the executable, or the interpreter's
            # operand. A later filename or a Python -c payload is just data.
            program, *args = sequence
            for value, _ in self.values(program):
                if (operand := text(value)) and operand.removeprefix("./").startswith("scripts/"):
                    yield operand
                elif name(value) == "sys.executable" or (
                    operand and re.fullmatch(r"python(?:[0-9.]+)?|bash|sh|node(?:js)?", Path(operand).name)
                ):
                    for arg in args:
                        if text(arg) in {"-B", "-E", "-I", "-O", "-OO", "-S", "-s", "-u", "-v"}:
                            continue
                        for item, _ in self.values(arg):
                            if (operand := text(item)) and operand.removeprefix("./").startswith("scripts/"):
                                yield operand
                        break


def python_inputs(source, candidates):
    with tokenize.open(source) as stream:
        tree = ast.parse(stream.read(), filename=str(source))
    nodes = list(ast.walk(tree))
    commands = CommandOperands(tree)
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
            if not isinstance(node, ast.Call):
                continue
            call = name(node.func)
            if call in {"__import__", "importlib.import_module"} and node.args:
                if (dotted := text(node.args[0])) is not None:
                    absolute(dotted)
            if call in LAUNCH:
                for script in commands.scripts(node, paths, source):
                    add(script)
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
