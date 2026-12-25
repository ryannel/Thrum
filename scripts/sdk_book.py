#!/usr/bin/env python3
"""The game maker's book in docs/sdk: its chapters, the SDK and tool surface it must name, and
the generated llms.txt and llms-full.txt an agent reads through `thrum docs`."""

import argparse
from functools import cache
import json
from pathlib import Path
import re
import subprocess
import tomllib

import sdk_surface
from sdk_release_name import sdk_package_name

ROOT = Path(__file__).resolve().parents[1]
BOOK = ROOT / "docs" / "sdk"
# Pages in the book's folder that teach engine crates. They are the engine's reference, not
# chapters: the contents, llms.txt and llms-full.txt leave them out.
ENGINE_PAGES = ("rain.md", "water.md")
# Files in the book's folder that are not pages.
BOOK_FILES = ("README.md", "llms.txt", "llms-full.txt", "reference-only.toml")
# The features whose public names the book teaches. `pinned-metal` and `default` add none.
FEATURES = ("play", "ui", "sound", "multiplayer", "dev")
TITLE = "Thrum"
SUMMARY = (
    "Thrum is a Rust game engine. A game is a Rust crate that depends on the `thrum` SDK and is "
    "built, run, checked, tested and shipped with the `thrum` command, on the Mac, in Chrome and "
    "on the iPhone simulator, alone or as a multiplayer match. These chapters teach making a "
    "game in the order a game is made; each links its Markdown. The installed tool prints this "
    "file with `thrum docs`. `thrum docs <name>` answers shortly about a chapter (its file name "
    "without `.md`), an SDK item, an error code, a command or a tool, `thrum docs <chapter> --full` "
    "prints a whole chapter, `thrum docs --search <words>` searches, and `thrum docs --full` prints "
    "every chapter and then the SDK reference, all as they stood at the commit the tool was built "
    "from. `thrum describe` lists what this Thrum can do and what it cannot."
)
CONTENTS = re.compile(r"^- \[([^\]]+)\]\(([a-z0-9-]+\.md)\): (.+)$", re.M)


def chapters():
    """The chapters the contents page lists, in order, as (file, title, line)."""
    return [(file, title, line) for title, file, line in CONTENTS.findall((BOOK / "README.md").read_text())]


def chapter_files():
    return [file for file, _, _ in chapters()]


def reference_only():
    """The names the reference alone carries, by kind, each with its reason."""
    return tomllib.loads((BOOK / "reference-only.toml").read_text())


# ---------------------------------------------------------------------------
# The SDK's public surface, read from its rustdoc output.


@cache
def sdk_document():
    return sdk_surface.document(sdk_package_name(), features=("--features", ",".join(FEATURES)))


def _hidden(entry):
    return any("hidden" in json.dumps(attribute) for attribute in entry.get("attrs", []))


def _kind(entry):
    return next(iter(entry["inner"]))


def public_items(document):
    """Each public item a game can name, by its shortest path: [(path, item id)].

    Items whose name starts with `__` or that are `#[doc(hidden)]` are the macros' plumbing, not
    names a game writes. A derive macro shares its trait's name and is one name with it.
    """
    entries = {int(key): value for key, value in document["index"].items()}
    found = {}

    def walk(module_id, prefix):
        for child in entries[module_id]["inner"]["module"]["items"]:
            entry = entries.get(child)
            if not entry or entry["visibility"] != "public" or _hidden(entry):
                continue
            kind, payload = next(iter(entry["inner"].items()))
            name = payload["name"] if kind == "use" else entry["name"]
            if not name or name.startswith("__") or (kind == "use" and payload["is_glob"]):
                continue
            target = payload["id"] if kind == "use" else child
            target_entry = entries.get(target)
            if target_entry is not None and _kind(target_entry) == "module":
                walk(target, f"{prefix}{name}::")
                continue
            if target is None or (target_entry is not None and _hidden(target_entry)):
                continue
            path = prefix + name
            if target not in found or len(path.split("::")) < len(found[target][0].split("::")):
                found[target] = (path, child)

    walk(document["root"], "")
    return sorted(((path, item, export) for item, (path, export) in found.items()),
                  key=lambda row: (row[0], row[1]))


def public_names(document):
    """The names a chapter must teach: each public item's last path segment."""
    return {path.rsplit("::", 1)[-1] for path, _, _ in public_items(document)}


# ---------------------------------------------------------------------------
# The tool's surface, read from the tool itself.


def tool_surface(lines=()):
    """The tool's commands, flags, templates, chapters and MCP schemas, and why it refuses each
    of `lines` (argument lists without the leading `thrum`)."""
    # With the features that `./dev quick` builds with, so that the engine is not compiled again for this.
    built = subprocess.run(
        ["cargo", "build", "--quiet", "--locked", "--offline", "-p", "thrum-cli", "-p", "dev-features",
         "--features", "dev-features/lines", "--example", "book_surface",
         "--message-format=json-render-diagnostics"],
        cwd=ROOT, text=True, check=True, stdout=subprocess.PIPE,
    )
    program = next(event["executable"] for event in map(json.loads, built.stdout.splitlines())
                   if event.get("executable") and event["target"]["name"] == "book_surface")
    result = subprocess.run([program], cwd=ROOT, input=json.dumps([list(line) for line in lines]), text=True,
                            check=True, stdout=subprocess.PIPE)
    return json.loads(result.stdout)


# ---------------------------------------------------------------------------
# Rendering the reference from rustdoc JSON.


class Renderer:
    def __init__(self, document):
        self.entries = {int(key): value for key, value in document["index"].items()}
        self.paths = {int(key): value for key, value in document["paths"].items()}
        self.public = {item for _, item, _ in public_items(document)}

    def path(self, value):
        name = value["path"].rsplit("::", 1)[-1]
        return name + self.args(value.get("args"))

    def args(self, args):
        if not args:
            return ""
        if "angle_bracketed" in args:
            body = args["angle_bracketed"]
            parts = [self.arg(arg) for arg in body["args"]]
            for constraint in body["constraints"]:
                binding = constraint["binding"]
                name = constraint["name"] + self.args(constraint.get("args"))
                if "equality" in binding:
                    term = binding["equality"]
                    parts.append(f"{name} = {self.type(term['type']) if 'type' in term else term}")
                else:
                    parts.append(f"{name}: {self.bounds(binding['constraint'])}")
            return f"<{', '.join(parts)}>" if parts else ""
        if "parenthesized" in args:
            body = args["parenthesized"]
            output = f" -> {self.type(body['output'])}" if body["output"] else ""
            return f"({', '.join(self.type(t) for t in body['inputs'])}){output}"
        return ""

    def arg(self, arg):
        if arg == "infer":
            return "_"
        if "type" in arg:
            return self.type(arg["type"])
        if "lifetime" in arg:
            return arg["lifetime"]
        return str(arg.get("const", {}).get("expr", "_"))

    def type(self, value):
        if value is None:
            return "()"
        if isinstance(value, str):
            return value
        kind, body = next(iter(value.items()))
        match kind:
            case "resolved_path":
                return self.path(body)
            case "generic" | "primitive":
                return body
            case "borrowed_ref":
                lifetime = f"{body['lifetime']} " if body["lifetime"] else ""
                mutable = "mut " if body["is_mutable"] else ""
                return f"&{lifetime}{mutable}{self.type(body['type'])}"
            case "raw_pointer":
                return f"*{'mut' if body['is_mutable'] else 'const'} {self.type(body['type'])}"
            case "tuple":
                inner = ", ".join(self.type(t) for t in body)
                return f"({inner},)" if len(body) == 1 else f"({inner})"
            case "slice":
                return f"[{self.type(body)}]"
            case "array":
                return f"[{self.type(body['type'])}; {body['len']}]"
            case "impl_trait":
                return f"impl {self.bounds(body)}"
            case "dyn_trait":
                traits = " + ".join(self.path(t["trait"]) for t in body["traits"])
                return f"dyn {traits}" + (f" + {body['lifetime']}" if body["lifetime"] else "")
            case "qualified_path":
                name = body["name"] + self.args(body.get("args"))
                if body["trait"] is None:
                    return f"{self.type(body['self_type'])}::{name}"
                return f"<{self.type(body['self_type'])} as {self.path(body['trait'])}>::{name}"
            case "function_pointer":
                return "fn" + self.signature(body["sig"])
            case "pat":
                return self.type(body["type"])
        return "_"

    def bounds(self, bounds):
        parts = []
        for bound in bounds:
            if "trait_bound" in bound:
                trait = bound["trait_bound"]
                maybe = "?" if trait["modifier"] == "maybe" else ""
                parts.append(maybe + self.path(trait["trait"]))
            elif "outlives" in bound:
                parts.append(bound["outlives"])
            elif "use" in bound:
                parts.append(f"use<{', '.join(map(str, bound['use']))}>")
        return " + ".join(parts)

    def generics(self, generics):
        params = []
        for param in generics["params"]:
            kind, body = next(iter(param["kind"].items()))
            if kind == "type":
                if body["is_synthetic"]:
                    continue
                bounds = f": {self.bounds(body['bounds'])}" if body["bounds"] else ""
                default = f" = {self.type(body['default'])}" if body["default"] else ""
                params.append(f"{param['name']}{bounds}{default}")
            elif kind == "lifetime":
                outlives = f": {' + '.join(body['outlives'])}" if body["outlives"] else ""
                params.append(f"{param['name']}{outlives}")
            else:
                params.append(f"const {param['name']}: {self.type(body['type'])}")
        return f"<{', '.join(params)}>" if params else ""

    def where(self, generics):
        clauses = []
        for predicate in generics["where_predicates"]:
            if "bound_predicate" in predicate:
                body = predicate["bound_predicate"]
                clauses.append(f"{self.type(body['type'])}: {self.bounds(body['bounds'])}")
            elif "lifetime_predicate" in predicate:
                body = predicate["lifetime_predicate"]
                clauses.append(f"{body['lifetime']}: {' + '.join(body['outlives'])}")
        return f" where {', '.join(clauses)}" if clauses else ""

    def signature(self, sig):
        inputs = []
        for name, value in sig["inputs"]:
            if name == "self":
                if value == {"generic": "Self"}:
                    inputs.append("self")
                elif value.get("borrowed_ref", {}).get("type") == {"generic": "Self"}:
                    reference = value["borrowed_ref"]
                    lifetime = f"{reference['lifetime']} " if reference["lifetime"] else ""
                    inputs.append(f"&{lifetime}{'mut ' if reference['is_mutable'] else ''}self")
                else:
                    inputs.append(f"self: {self.type(value)}")
            else:
                inputs.append(f"{name}: {self.type(value)}")
        output = f" -> {self.type(sig['output'])}" if sig["output"] is not None else ""
        return f"({', '.join(inputs)}){output}"

    def function(self, name, body, visibility="pub "):
        header = body["header"]
        qualifiers = "".join(word for flag, word in (("is_const", "const "), ("is_async", "async "),
                                                       ("is_unsafe", "unsafe ")) if header[flag])
        generics = body["generics"]
        return (f"{visibility}{qualifiers}fn {name}{self.generics(generics)}"
                f"{self.signature(body['sig'])}{self.where(generics)}")

    def fields(self, ids):
        lines = []
        for field in ids:
            entry = self.entries.get(field) if field is not None else None
            if entry and entry["visibility"] == "public" and not _hidden(entry):
                lines.append(f"    pub {entry['name']}: {self.type(entry['inner']['struct_field'])},")
        return lines

    def declaration(self, name, entry):
        kind, body = next(iter(entry["inner"].items()))
        match kind:
            case "struct":
                head = f"pub struct {name}{self.generics(body['generics'])}"
                shape = body["kind"]
                if shape == "unit":
                    return head + ";"
                if "tuple" in shape:
                    parts = []
                    for field in shape["tuple"]:
                        field_entry = self.entries.get(field) if field is not None else None
                        if field_entry and field_entry["visibility"] == "public":
                            parts.append(f"pub {self.type(field_entry['inner']['struct_field'])}")
                        else:
                            parts.append("_")
                    return f"{head}({', '.join(parts)});"
                lines = self.fields(shape["plain"]["fields"])
                if shape["plain"]["has_stripped_fields"] or len(lines) < len(shape["plain"]["fields"]):
                    lines.append("    /* private fields */")
                return "\n".join([head + " {", *lines, "}"]) if lines else head + " { /* private fields */ }"
            case "enum":
                lines = [f"pub enum {name}{self.generics(body['generics'])} {{"]
                for variant in body["variants"]:
                    lines.append(f"    {self.variant(self.entries[variant])},")
                return "\n".join([*lines, "}"])
            case "trait":
                bounds = f": {self.bounds(body['bounds'])}" if body["bounds"] else ""
                return f"pub trait {name}{self.generics(body['generics'])}{bounds}"
            case "function":
                return self.function(name, body)
            case "type_alias":
                return f"pub type {name}{self.generics(body['generics'])} = {self.type(body['type'])};"
            case "constant":
                return f"pub const {name}: {self.type(body['type'])} = {body['const']['expr']};"
            case "static":
                return f"pub static {name}: {self.type(body['type'])};"
            case "macro":
                return f"macro_rules! {name} {{ ... }}"
            case "proc_macro":
                helpers = f" with attributes {', '.join(body['helpers'])}" if body["helpers"] else ""
                return f"#[derive({name})]{helpers}" if body["kind"] == "derive" else f"#[{name}]"
        return f"{kind} {name}"

    def variant(self, entry):
        shape = entry["inner"]["variant"]["kind"]
        if shape == "plain":
            return entry["name"]
        if "tuple" in shape:
            parts = [self.type(self.entries[field]["inner"]["struct_field"]) if field is not None
                     else "_" for field in shape["tuple"]]
            return f"{entry['name']}({', '.join(parts)})"
        fields = [f"{self.entries[field]['name']}: {self.type(self.entries[field]['inner']['struct_field'])}"
                  for field in shape["struct"]["fields"]]
        return f"{entry['name']} {{ {', '.join(fields)} }}"

    def members(self, entry):
        """The public methods, associated items and implemented traits of a type or trait."""
        kind, body = next(iter(entry["inner"].items()))
        members, traits = [], set()
        if kind == "trait":
            for child in body["items"]:
                members.append((self.entries[child], ""))
            return members, traits
        for impl_id in body.get("impls", []):
            impl = self.entries[impl_id]["inner"]["impl"]
            if impl["is_synthetic"] or impl["blanket_impl"] is not None:
                continue
            if impl["trait"] is not None:
                trait = impl["trait"]
                if self.paths.get(trait["id"], {}).get("crate_id") != 0 or trait["id"] in self.public:
                    traits.add(self.path(trait))
                continue
            for child in impl["items"]:
                member = self.entries.get(child)
                if member and member["visibility"] == "public" and not _hidden(member) \
                        and not member["name"].startswith("__"):
                    members.append((member, "pub "))
        return members, traits

    def member(self, entry, visibility):
        kind, body = next(iter(entry["inner"].items()))
        match kind:
            case "function":
                return self.function(entry["name"], body, visibility)
            case "assoc_const":
                return f"{visibility}const {entry['name']}: {self.type(body['type'])}"
            case "assoc_type":
                bounds = f": {self.bounds(body['bounds'])}" if body.get("bounds") else ""
                return f"type {entry['name']}{bounds}"
        return entry["name"]


def _docs(text):
    """A doc comment as a reader sees it: rustdoc's hidden example lines dropped, examples marked
    as Rust, and its headings moved below the reference's own."""
    out, fence = [], None
    for line in (text or "").strip().splitlines():
        stripped = line.strip()
        if stripped.startswith("```"):
            if fence is None:
                language = stripped[3:].split(",")[0].strip()
                fence = language in ("", "rust", "standalone_crate", "no_run", "should_panic", "compile_fail", "ignore")
                line = line.replace(stripped, "```rust") if fence else line
            else:
                fence = None
        elif fence and (stripped == "#" or stripped.startswith("# ")):
            continue
        elif fence is None:
            line = re.sub(r"^(#+) ", lambda m: "#" * min(len(m[1]) + 3, 6) + " ", line)
        out.append(line)
    return "\n".join(out)


def reference(document):
    """Each public item's signature, doc comment and example, then its members'."""
    renderer = Renderer(document)
    out = ["# Reference", "",
           f"Every public item of the `thrum` SDK with the features {', '.join(FEATURES)}, "
           "by name, with its signature and documentation.", ""]
    for path, item, export in public_items(document):
        name = path.rsplit("::", 1)[-1]
        entry = renderer.entries.get(item)
        if entry is None:
            # An item of another crate, such as a derive macro: its re-export carries the docs.
            entry = renderer.entries[export]
            kind = renderer.paths.get(item, {}).get("kind")
            declaration = f"#[derive({name})]" if kind == "proc_derive" else f"pub use {name};"
        else:
            declaration = renderer.declaration(name, entry)
        out += [f"## `thrum::{path}`", "", "```rust", declaration, "```", ""]
        if docs := _docs(entry["docs"]):
            out += [docs, ""]
        if _kind(entry) in {"struct", "enum", "trait", "union"}:
            members, traits = renderer.members(entry)
            if traits:
                out += ["Implements " + ", ".join(f"`{name}`" for name in sorted(traits)) + ".", ""]
            for member, visibility in members:
                out += [f"### `{path}::{member['name']}`", "", "```rust",
                        renderer.member(member, visibility), "```", ""]
                if docs := _docs(member["docs"]):
                    out += [docs, ""]
    return "\n".join(out).rstrip() + "\n"


# ---------------------------------------------------------------------------
# llms.txt and llms-full.txt.


def llms_index(contents=None):
    contents = chapters() if contents is None else contents
    lines = [f"# {TITLE}", "", f"> {SUMMARY}", "", "## Chapters", ""]
    lines += [f"- [{title}]({file}): {line}" for file, title, line in contents]
    return "\n".join(lines) + "\n"


def llms_full(document=None, pages=None):
    """Every chapter in the book's order, then the reference."""
    if pages is None:
        pages = [(BOOK / file).read_text() for file in chapter_files()]
    parts = [f"# {TITLE}\n\n> {SUMMARY}\n"]
    parts += [page.rstrip() + "\n" for page in pages]
    parts.append(reference(sdk_document() if document is None else document))
    return "\n".join(parts)


def generated():
    return {"llms.txt": llms_index(), "llms-full.txt": llms_full()}


def stale(fresh=None):
    """The generated files that differ from a fresh generation."""
    fresh = generated() if fresh is None else fresh
    return [name for name, text in fresh.items()
            if not (BOOK / name).is_file() or (BOOK / name).read_text() != text]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["write", "check", "sizes"])
    command = parser.parse_args().command
    if command == "write":
        for name, text in generated().items():
            (BOOK / name).write_text(text)
            print(f"wrote docs/sdk/{name}")
    elif command == "check":
        if names := stale():
            parser.exit(1, f"stale: {', '.join(names)}. Run python3 scripts/sdk_book.py write\n")
        print("llms.txt and llms-full.txt are fresh")
    else:
        for name in ("llms.txt", "llms-full.txt"):
            data = (BOOK / name).read_bytes()
            print(f"docs/sdk/{name}: {len(data)} bytes, {data.count(b'\n')} lines")


if __name__ == "__main__":
    main()
