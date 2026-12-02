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


class PythonSource(ast.NodeVisitor):
    """Index lexical bindings and calls without running the module."""

    def __init__(self, tree):
        self.module = tree
        self.scope = tree
        self.scopes = {}
        self.parents = {}
        self.bindings = defaultdict(list)
        self.imports = {}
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

    def visit_Import(self, node):
        for alias in node.names:
            top, *tail = alias.name.split(".")
            self.bindings[self.scope, alias.asname or top].append(alias)
            self.imports[alias] = (node, () if alias.asname else tuple(tail))

    def visit_ImportFrom(self, node):
        for alias in node.names:
            self.bindings[self.scope, alias.asname or alias.name].append(alias)
            self.imports[alias] = (node, ())

    def visit_For(self, node):
        if isinstance(node.target, ast.Name):
            # Literal inputs also cover the small batches copied into test fixtures.
            values = node.iter.elts if isinstance(node.iter, (ast.List, ast.Tuple)) else [node]
            self.bindings[self.scope, node.target.id].extend(values)
        self.generic_visit(node)

    visit_AsyncFor = visit_For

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

    def scripts(self, call, checkout, source):
        keywords = {kw.arg: kw.value for kw in call.keywords}
        cwd = keywords.get("cwd")
        if cwd is not None and not any(
            text(value) == "." or isinstance(value, ast.Constant) and value.value is None
            or Path(".") in checkout.paths(value, source)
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


def modules(base, dotted):
    parts = dotted.split(".") if dotted else []
    if not all(part.isidentifier() for part in parts):
        return
    for part in parts:
        base /= part
        yield base / "__init__.py"
    if parts:
        yield base.with_suffix(".py")


def import_bases(source, dotted, level=0):
    if level:
        if level <= len(source.parents):
            yield source.parents[level - 1]
    else:
        yield SCRIPTS
        if dotted == "scripts" or dotted.startswith("scripts."):
            yield Path(".")
        elif source.parent != SCRIPTS:
            # Executed scripts can also import from the directory of their entry point.
            yield source.parent


class Checkout:
    """Resolve checkout-rooted paths through local bindings and Python imports."""

    def __init__(self, candidates):
        self.candidates = candidates
        self.sources = {}

    def python(self, source):
        if source not in self.sources:
            with tokenize.open(source) as stream:
                tree = ast.parse(stream.read(), filename=str(source))
            self.sources[source] = PythonSource(tree)
        return self.sources[source]

    def exports(self, source, dotted, level, members, seen):
        if not members:
            return
        if len(members) > 1:
            # The next component can be a submodule or a re-export of one.
            child = ".".join(filter(None, (dotted, members[0])))
            yield from self.exports(source, child, level, members[1:], seen)
        for base in import_bases(source, dotted, level):
            module = base.joinpath(*dotted.split(".")) if dotted else base
            for path in (module / "__init__.py", module.with_suffix(".py")) if dotted else (
                module / "__init__.py",
            ):
                if str(path) not in self.candidates or not LocalPath(path).is_file():
                    continue
                code = self.python(path)
                for value in code.bindings.get((code.module, members[0]), ()):
                    yield from self.paths(value, path, seen, members[1:])

    def paths(self, node, source, seen=frozenset(), members=()):
        """Follow real path expressions, never interpreting an unanchored filename as checkout data."""
        code = self.python(source)
        for value, visited in code.values(node, seen):
            if isinstance(value, ast.Attribute):
                if value.attr == "parent" and not members:
                    for base in self.paths(value.value, source, visited):
                        yield base.parent
                yield from self.paths(value.value, source, visited, (value.attr, *members))
            elif isinstance(value, ast.alias):
                statement, prefix = code.imports[value]
                if members[:len(prefix)] != prefix:
                    continue
                if isinstance(statement, ast.Import):
                    dotted, level, exported = value.name, 0, members[len(prefix):]
                else:
                    dotted, level, exported = statement.module or "", statement.level, (value.name, *members)
                yield from self.exports(source, dotted, level, exported, visited)
            elif not members:
                if isinstance(value, ast.BinOp) and isinstance(value.op, ast.Div):
                    for child, branch in code.values(value.right, visited):
                        if (part := text(child)) is not None:
                            for base in self.paths(value.left, source, branch):
                                yield base / part
                elif isinstance(value, ast.Subscript) and isinstance(value.value, ast.Attribute):
                    if value.value.attr == "parents" and isinstance(value.slice, ast.Constant):
                        index = value.slice.value
                        for base in self.paths(value.value.value, source, visited):
                            if type(index) is int and 0 <= index < len(base.parents):
                                yield base.parents[index]
                elif isinstance(value, ast.Call):
                    if name(value.func) in {"Path", "pathlib.Path"} and len(value.args) == 1:
                        if name(value.args[0]) == "__file__":
                            yield source
                        else:
                            yield from self.paths(value.args[0], source, visited)
                    elif isinstance(value.func, ast.Attribute):
                        for base in self.paths(value.func.value, source, visited):
                            if value.func.attr in {"resolve", "absolute"} and not value.args:
                                yield base
                            if value.func.attr == "with_name" and len(value.args) == 1:
                                child = text(value.args[0])
                                if child and "/" not in child:
                                    yield base.parent / child


def python_inputs(source, checkout):
    commands = checkout.python(source)
    nodes = list(ast.walk(commands.module))
    choice_name = MODULE_CHOICES.get(str(source))
    edges = set()

    def add(path):
        path = posixpath.normpath(path)
        if path in checkout.candidates:
            edges.add(path)

    def imports(dotted, level=0):
        for base in import_bases(source, dotted, level):
            for path in modules(base, dotted):
                add(path)

    for node in nodes:
        if isinstance(node, ast.Import):
            for alias in node.names:
                imports(alias.name)
        elif isinstance(node, ast.ImportFrom):
            dotted = node.module or ""
            imports(dotted, node.level)
            for alias in node.names:
                imports(f"{dotted}.{alias.name}" if dotted else alias.name, node.level)
        elif isinstance(node, (ast.BinOp, ast.Call)):
            for path in checkout.paths(node, source):
                add(path)
            if not isinstance(node, ast.Call):
                continue
            call = name(node.func)
            if call in {"__import__", "importlib.import_module"} and node.args:
                if (dotted := text(node.args[0])) is not None:
                    imports(dotted)
            if call in LAUNCH:
                for script in commands.scripts(node, checkout, source):
                    add(script)
    if choice_name:
        bounds = commands.bindings[commands.module, choice_name]
        if len(bounds) != 1 or not isinstance(bounds[0], (ast.List, ast.Tuple)):
            raise ValueError(f"{source}: cannot resolve dynamic modules from {choice_name}")
        for value in bounds[0].elts:
            if (dotted := text(value)) is None:
                raise ValueError(f"{source}: nonliteral module in {choice_name}")
            imports(dotted)
    return edges


def inputs(path, checkout):
    source = Path(path)
    if source.suffix == ".py":
        return python_inputs(source, checkout)
    if source.suffix in {".js", ".mjs"}:
        with open(path, encoding="utf-8") as stream:
            return {dependency for _, spec in ESM.findall(stream.read())
                    if (dependency := posixpath.normpath(source.parent / spec)) in checkout.candidates}
    return set()


def closure(root, checkout, cache):
    pending, visited = [root], set()
    while pending:
        path = pending.pop()
        if path in visited:
            continue
        visited.add(path)
        if path not in cache:
            try:
                cache[path] = inputs(path, checkout)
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
    checkout = Checkout(set(candidates))
    json.dump({root: closure(root, checkout, cache) for root in roots}, sys.stdout)
