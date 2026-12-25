#!/usr/bin/env python3
"""Keep the game maker's book in docs/sdk matched to the SDK and the tool as they are.

Book: the book is the chapters its contents page lists and stands on its own.
Coverage: every public name, command, flag, MCP tool and argument, template and feature is
taught in a chapter or on the reference-only list; each command line parses, each MCP call
validates and no chapter names an engine crate. `--compile` compiles every Rust block, and
`--programs` runs each one that has a main, as `./dev slow book` does.
`--text` runs the checks that only read files, in a moment and with nothing built.
Llms: llms.txt and llms-full.txt are fresh, and each template's AGENTS.md sends an agent to them.
"""
import argparse
import copy
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import tempfile
import tomllib
import unittest

import sdk_book
from sdk_book import BOOK, ROOT
from sdk_release_name import sdk_package_name

LINK = re.compile(r"!?\[[^\]\n]+\]\(([^\s)]+)\)")
BLOCK = re.compile(r"^```(\w*)\n(.*?)^```", re.M | re.S)
INLINE = re.compile(r"(?<!`)`([^`\n]+)`(?!`)")
ENTRY = "Making your own game? Start with [Make a game with Thrum]"
# The engine's own guides beneath the SDK and the match service's operator guide.
ENGINE_GUIDES = ("SPRITE-SHEETS.md", "SPRITE-SCENES.md", "GAME-INTERFACE.md", "SOUND.md", "SESSION.md",
                 "SIM2D-RULES.md", "TRANSPORT.md", "MATCH-HOSTING.md")
REPOSITORY = re.compile(r"github\.com/ryannel/thrum(?:\.git)?/(?:blob|tree|raw)/", re.I)


def pages():
    """Each chapter's file name and text, in the book's order."""
    return [(name, (BOOK / name).read_text()) for name in sdk_book.chapter_files()]


def prose(text):
    """A page's text with its code blocks removed."""
    return BLOCK.sub("", text)


# ---------------------------------------------------------------------------
# The book stands on its own.


def outside_links(page, text, chapters):
    """Links from a chapter to anything outside the book's chapters."""
    found = []
    for link in LINK.findall(text):
        target = link.partition("#")[0]
        if "://" in target or target.startswith("mailto:"):
            if REPOSITORY.search(target):
                found.append(link)
            continue
        if not target:
            continue
        path = (page.parent / target).resolve()
        if path.parent != BOOK.resolve() or (path.name not in chapters and path.name != "README.md"):
            found.append(link)
    return found


def unplaced_pages(names, chapters):
    """Files in the book's folder that are neither a chapter, an engine page nor a book file."""
    return [f"docs/sdk/{name} is neither a chapter nor an engine page: list it in the contents of "
            "docs/sdk/README.md or add it to ENGINE_PAGES in scripts/sdk_book.py"
            for name in sorted(names)
            if name not in chapters and name not in sdk_book.ENGINE_PAGES
            and name not in sdk_book.BOOK_FILES]


class Book(unittest.TestCase):
    def test_standalone_book(self):
        chapters = sdk_book.chapter_files()
        self.assertTrue(chapters, "docs/sdk/README.md lists no chapters")
        self.assertEqual(len(chapters), len(set(chapters)), "a chapter is listed twice")
        for name, text in pages():
            self.assertEqual(outside_links(BOOK / name, text, chapters), [],
                             f"docs/sdk/{name} links outside the book")
        self.assertEqual(outside_links(BOOK / "README.md", (BOOK / "README.md").read_text(), chapters),
                         [], "the contents link outside the book")
        self.assertEqual(unplaced_pages([p.name for p in BOOK.iterdir()], chapters), [])
        for engine in sdk_book.ENGINE_PAGES:
            self.assertTrue((BOOK / engine).is_file(), f"engine page {engine} is gone: remove it from ENGINE_PAGES")
            self.assertNotIn(engine, chapters)
            for generated in ("llms.txt", "llms-full.txt"):
                self.assertNotIn(f"({engine})", (BOOK / generated).read_text())
        # Planted controls: a link into the plans, into the designs, and to a repository path.
        page = BOOK / "planted.md"
        for link in ("../plans/GAME-SDK/PLAN.md", "../design/CONTRACTS.md",
                     "../../crates/thrum/src/lib.rs", "water.md",
                     "https://github.com/ryannel/Thrum/blob/main/docs/plans/VISION.md"):
            self.assertEqual(outside_links(page, f"[planted]({link}#anchor)", chapters), [f"{link}#anchor"])
        self.assertEqual(outside_links(page, "[next](install.md#top) [web](https://llmstxt.org/)", chapters), [])
        self.assertEqual(unplaced_pages(["stray.md"], chapters), [
            "docs/sdk/stray.md is neither a chapter nor an engine page: list it in the contents of "
            "docs/sdk/README.md or add it to ENGINE_PAGES in scripts/sdk_book.py"])
        # Each engine guide sends a game maker to the book, and the README sends one to it alone.
        for name in ENGINE_GUIDES:
            self.assertEqual((ROOT / "docs" / name).read_text().split("\n\n")[1],
                             f"{ENTRY}(sdk/README.md).", f"docs/{name} must open with the book's line")
        readme = (ROOT / "README.md").read_text()
        self.assertIn(f"{ENTRY}(docs/sdk/README.md).", readme)
        self.assertEqual([link for link in LINK.findall(readme) if "docs/sdk/" in link],
                         ["docs/sdk/README.md"], "README.md sends a game maker to the book alone")
        self.assertEqual(len(re.findall(r"your own game|game maker", readme, re.I)), 1,
                         "README.md has one path for a game maker")

    def test_landing_dust_reads_the_platformer_templates_event(self):
        # The effects chapter tells a reader to copy landing_dust into a platformer game.
        chapter = (BOOK / "effects.md").read_text()
        copied = chapter[chapter.index("fn landing_dust("):].split("\n}\n", 1)[0]
        rules = (ROOT / "tools/thrum-cli/templates/platformer/src/rules.rs").read_text()
        landed = re.search(r"pub struct Landed \{\n(.*?)^\}", rules, re.M | re.S)[1]
        read = set(re.findall(r"\bevent\.(\w+)", copied))
        self.assertTrue(read)
        self.assertLessEqual(read, set(re.findall(r"^    pub (\w+):", landed, re.M)))

    def test_interface_and_sound_chapters(self):
        for name, count in (("interface.md", 11), ("menus.md", 11)):
            chapter = (BOOK / name).read_text()
            rust = [1 for language, _ in BLOCK.findall(chapter) if language == "rust"]
            self.assertEqual(len(rust), count, name)
        self.assertIn("sound.md", sdk_book.chapter_files())


# ---------------------------------------------------------------------------
# Coverage of the SDK and the tool.


def taught(text, name):
    return re.search(rf"(?<![\w-]){re.escape(name)}(?![\w-])", text) is not None


FENCE = re.compile(r"^```[^\n]*\n(.*?)^```", re.M | re.S)


def code_text(text):
    """Only what a chapter writes as code: fenced blocks and inline code spans. A name counts as
    taught only where it is written as code, so a public name that is also an English word, such as
    the verb "Filter", cannot pass on prose."""
    blocks = FENCE.findall(text)
    prose = FENCE.sub("", text)
    return "\n".join(blocks + re.findall(r"`([^`\n]+)`", prose))


def untaught(names, text, listed, kind, check=taught):
    """Names no chapter teaches and the reference-only list leaves out, and listed names the
    surface lacks."""
    errors = [f"{kind} {name} is in no chapter: teach it in a chapter of docs/sdk, or list it in "
              f"[{kind}] of docs/sdk/reference-only.toml with a reason"
              for name in sorted(names) if name not in listed and not check(text, name)]
    errors += [f"[{kind}] {name} in docs/sdk/reference-only.toml names nothing the SDK or tool has: "
               "remove it" for name in sorted(set(listed) - set(names))]
    errors += [f"[{kind}] {name} in docs/sdk/reference-only.toml has no reason"
               for name, reason in listed.items() if not str(reason).strip()]
    return errors


def tool_terms(surface):
    """The tool's surface as the names a chapter teaches, by kind."""
    commands = [f"thrum {name}" for name in surface["commands"]]
    flags = sorted({f"{name} {flag}" for name, flags in surface["commands"].items() for flag in flags
                    if flag != "--help"} | {f"thrum {flag}" for flag in surface["global"]})
    mcp = sorted({tool["name"] for tool in surface["mcp"]}
                 | {f"{tool['name']}.{argument}" for tool in surface["mcp"]
                    for argument in tool["inputSchema"]["properties"]})
    return commands, flags, mcp


def flag_taught(text, term):
    """`run --scene` is taught by `--scene` in a chapter; `thrum --version` by itself."""
    command, flag = term.split(" ", 1)
    return taught(text, flag) and (command == "thrum" or taught(text, f"thrum {command}"))


def mcp_taught(text, term):
    tool, _, argument = term.partition(".")
    return f"`{tool}`" in text and (not argument or re.search(rf"[`\"]{argument}\??[`\"]", text) is not None)


def command_lines(name, text):
    """Each `thrum` command line of a chapter's shell blocks, and each inline `thrum` command."""
    blocks, inline = [], []
    for language, source in BLOCK.findall(text):
        if language in ("sh", "console", "bash", "shell"):
            for line in source.splitlines():
                line = line.strip().removeprefix("$ ")
                if line.startswith("thrum "):
                    blocks.append((name, line))
    for span in INLINE.findall(prose(text)):
        if span.startswith("thrum ") and not span.startswith("thrum::"):
            inline.append((name, span))
    return blocks, inline


def command_errors(lines, inline, surface):
    """The full lines the tool refuses, and inline commands that name a missing command or flag."""
    errors = [f"docs/sdk/{page}: `{line}` is refused: {refusal}"
              for (page, line), refusal in zip(lines, surface["refusals"]) if refusal]
    for page, span in inline:
        words = shlex.split(span.replace("<", "").replace(">", ""))[1:]
        command = words[0] if words else ""
        if command.startswith("-"):
            unknown = [word for word in words if word.startswith("-") and word not in surface["global"]]
        elif command not in surface["commands"]:
            errors.append(f"docs/sdk/{page}: `{span}` names no thrum command")
            continue
        else:
            flags = surface["commands"][command]
            unknown = [word for word in words[1:] if word.startswith("--")
                       and word.split("=")[0] not in flags]
        errors += [f"docs/sdk/{page}: `{span}` names {word}, which thrum {command} does not take"
                   for word in unknown]
    return errors


def tokens(line):
    return shlex.split(re.sub(r"<([^>]*)>", r"\1", line))[1:]


def schema_errors(value, schema, where):
    errors = []
    kind = schema.get("type")
    types = {"string": str, "boolean": bool, "object": dict, "array": list}
    if kind == "integer" and (not isinstance(value, int) or isinstance(value, bool)):
        return [f"{where} must be an integer"]
    if kind == "number" and (not isinstance(value, (int, float)) or isinstance(value, bool)):
        return [f"{where} must be a number"]
    if kind in types and not isinstance(value, types[kind]):
        return [f"{where} must be {'an' if kind[0] in 'aeiou' else 'a'} {kind}"]
    if "enum" in schema and value not in schema["enum"]:
        errors.append(f"{where} must be one of {schema['enum']}")
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        if value < schema.get("minimum", value) or value > schema.get("maximum", value):
            errors.append(f"{where} is out of range")
    if isinstance(value, list):
        if not schema.get("minItems", 0) <= len(value) <= schema.get("maxItems", len(value)):
            errors.append(f"{where} has the wrong number of items")
        for index, item in enumerate(value):
            errors += schema_errors(item, schema.get("items", {}), f"{where}[{index}]")
    if isinstance(value, dict):
        properties = schema.get("properties", {})
        for key, item in value.items():
            if key in properties:
                errors += schema_errors(item, properties[key], f"{where}.{key}")
            elif schema.get("additionalProperties") is False:
                errors.append(f"{where} has unknown argument {key}")
        errors += [f"{where} lacks required argument {key}" for key in schema.get("required", [])
                   if key not in value]
    return errors


def nested_schemas(schema):
    """The object schemas inside a tool's arguments, such as one action of `experiment`."""
    for prop in schema.get("properties", {}).values():
        for inner in (prop, prop.get("items", {})):
            if inner.get("type") == "object" and inner.get("properties"):
                yield inner
                yield from nested_schemas(inner)


def sentences(paragraph):
    """A paragraph's sentences, never split inside a code span."""
    spans = []
    hidden = re.sub(r"`[^`]*`", lambda m: spans.append(m[0]) or f"\0{len(spans) - 1}\0", paragraph)
    for sentence in re.split(r"(?<=[.!?:])\s+", hidden):
        yield re.sub(r"\0(\d+)\0", lambda m: spans[int(m[1])], sentence)


def mcp_calls(name, text, tools):
    """Each JSON object a chapter shows, with the MCP tool it is given to.

    A chapter writes an MCP call as the tool in backticks and then its arguments in backticks in
    the same sentence, as in: call `start` with `{"target":"offscreen"}`. A JSON block takes the
    last tool its preceding paragraph names.
    """
    calls = []
    last = None
    for paragraph in re.split(r"\n\s*\n", text):
        stripped = paragraph.strip()
        if stripped.startswith("```"):
            fenced = BLOCK.match(stripped + "\n")
            if fenced and fenced[1] == "json":
                calls.append((name, last, fenced[2]))
            continue
        last = None
        for sentence in sentences(paragraph):
            tool = None
            for match in re.finditer(r"`(\{[^`]*\})`|`([a-z_]+)`", sentence):
                if match[2] in tools:
                    tool = last = match[2]
                elif match[1]:
                    calls.append((name, tool, match[1]))
    return calls


def mcp_errors(calls, tools):
    errors = []
    for page, tool, source in calls:
        try:
            value = json.loads(source)
        except json.JSONDecodeError as error:
            errors.append(f"docs/sdk/{page}: `{source}` is not JSON: {error}")
            continue
        if tool is None:
            errors.append(f"docs/sdk/{page}: `{source}` names no MCP tool: write the tool in backticks "
                          "before its arguments in the same sentence")
            continue
        schema = tools[tool]
        found = schema_errors(value, schema, tool)
        if found and any(not schema_errors(value, inner, tool) for inner in nested_schemas(schema)):
            continue
        errors += [f"docs/sdk/{page}: `{source}`: {error}" for error in found]
    return errors


def engine_crates():
    """The crates a game never names. An example is no part of the engine, and has a word for its name."""
    metadata = json.loads(subprocess.run(
        ["cargo", "metadata", "--locked", "--offline", "--no-deps", "--format-version", "1"],
        cwd=ROOT, text=True, check=True, stdout=subprocess.PIPE).stdout)
    allowed = {sdk_package_name(), "thrum-cli"}
    names = {package["name"] for package in metadata["packages"]
             if "examples" not in Path(package["manifest_path"]).relative_to(ROOT).parts} - allowed
    return sorted(names | {name.replace("-", "_") for name in names})


def crate_errors(name, text, crates):
    return [f"docs/sdk/{name} names the engine crate {crate}: a chapter names only the SDK and the tool"
            for crate in crates if taught(text, crate)]


class Coverage(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.pages = pages()
        cls.text = "\n".join(text for _, text in cls.pages)
        cls.code = code_text(cls.text)
        cls.listed = sdk_book.reference_only()
        cls.lines, cls.inline = [], []
        for name, text in cls.pages:
            blocks, inline = command_lines(name, text)
            cls.lines += blocks
            cls.inline += inline
        cls.surface = sdk_book.tool_surface([tokens(line) for _, line in cls.lines])
        cls.tools = {tool["name"]: tool["inputSchema"] for tool in cls.surface["mcp"]}

    def test_sdk_names_are_taught(self):
        names = sdk_book.public_names(sdk_book.sdk_document())
        self.assertEqual(untaught(names, self.code, self.listed.get("names", {}), "names"), [])

    def test_tool_is_taught(self):
        commands, flags, mcp = tool_terms(self.surface)
        errors = untaught(commands, self.text, self.listed.get("commands", {}), "commands")
        errors += untaught(flags, self.text, self.listed.get("flags", {}), "flags", flag_taught)
        errors += untaught(mcp, self.text, self.listed.get("mcp", {}), "mcp", mcp_taught)
        templates = self.surface["templates"]
        errors += [f"template {name} is in no chapter: name it with thrum new --template"
                   for name in templates if f"--template {name}" not in self.text]
        self.assertEqual(sorted(self.surface["chapters"]), sorted(Path(f).stem for f in sdk_book.chapter_files()),
                         "the tool was built from another book: rebuild thrum-cli")
        self.assertEqual(errors, [])

    def test_command_lines_parse(self):
        self.assertGreater(len(self.lines), 10)
        self.assertEqual(command_errors(self.lines, self.inline, self.surface), [])

    def test_mcp_calls_validate(self):
        calls = [call for name, text in self.pages for call in mcp_calls(name, text, self.tools)]
        self.assertGreater(len(calls), 5)
        self.assertEqual(mcp_errors(calls, self.tools), [])

    def test_error_codes_are_explained(self):
        # Every code the SDK or the tool can refuse with has a row in the errors chapter. A derive's
        # compile error starts with its code.
        codes = set()
        for folder in ("crates/thrum/src", "crates/thrum-derive/src", "crates/thrum-cook/src/sheet",
                       "tools/thrum-cli/src"):
            for source in (ROOT / folder).rglob("*.rs"):
                codes |= set(re.findall(r'"(T\d{4})[":]', source.read_text()))
        explained = set(re.findall(r"^\| (T\d{4}) \|", (BOOK / "errors.md").read_text(), re.M))
        self.assertGreater(len(codes), 50)
        self.assertEqual(sorted(codes - explained), [], "add a row for each code to docs/sdk/errors.md")
        self.assertEqual(sorted(explained - codes), [], "docs/sdk/errors.md explains a code the SDK no longer has")

    def test_no_engine_crates(self):
        crates = engine_crates()
        self.assertIn("thrum-sim2d", crates)
        self.assertEqual([error for name, text in self.pages for error in crate_errors(name, text, crates)], [])

    def test_planted_controls(self):
        # A public item added to the SDK that no chapter names.
        names = sdk_book.public_names(sdk_book.sdk_document()) | {"PlantedItem"}
        self.assertIn("names PlantedItem is in no chapter", "\n".join(
            untaught(names, self.code, self.listed.get("names", {}), "names")))
        # A public name written only as an English word in prose is not taught.
        prose = self.text + "\nPlantedWord the list by prefab.\n"
        self.assertIn("names PlantedWord is in no chapter", "\n".join(
            untaught(names | {"PlantedWord"}, code_text(prose), self.listed.get("names", {}), "names")))
        self.assertEqual(untaught({"PlantedWord"}, code_text(prose + "`PlantedWord`\n"), {}, "names"), [])
        self.assertIn("[names] GoneItem in docs/sdk/reference-only.toml names nothing", "\n".join(
            untaught(names, self.text, {"GoneItem": "planted"}, "names")))
        # A compiled block that uses a type the SDK no longer has.
        with self.assertRaises(CompileFailure) as failure:
            compile_blocks([("planted.md", "```rust\nfn planted(_: thrum::PlantedGoneType) {}\n```\n")])
        self.assertIn("docs/sdk/planted.md", str(failure.exception))
        self.assertIn("PlantedGoneType", str(failure.exception))
        # A command line with an unknown flag.
        lines, inline = command_lines("planted.md", "```sh\nthrum run --mac --planted-flag\n```\n"
                                      "Run `thrum check --planted-inline`.\n")
        surface = sdk_book.tool_surface([tokens(line) for _, line in lines])
        errors = command_errors(lines, inline, surface)
        self.assertEqual(len(errors), 2, errors)
        self.assertIn("docs/sdk/planted.md: `thrum run --mac --planted-flag` is refused", errors[0])
        self.assertIn("--planted-inline", errors[1])
        # An MCP call with an unknown argument.
        calls = mcp_calls("planted.md", 'Call `start` with `{"target":"offscreen","planted":1}`.', self.tools)
        self.assertEqual(mcp_errors(calls, self.tools),
                         ['docs/sdk/planted.md: `{"target":"offscreen","planted":1}`: start has unknown argument planted'])
        # An engine crate named in a chapter.
        self.assertTrue(crate_errors("planted.md", "use thrum_sim2d::Body;", engine_crates()))
        self.assertFalse(crate_errors("planted.md", "They walk through a town.", engine_crates()))


# ---------------------------------------------------------------------------
# llms.txt and llms-full.txt.


class Llms(unittest.TestCase):
    def test_fresh(self):
        self.assertEqual(sdk_book.stale(), [], "run python3 scripts/sdk_book.py write and commit the result")

    def test_index_follows_the_convention(self):
        index = (BOOK / "llms.txt").read_text().splitlines()
        self.assertEqual(index[0], f"# {sdk_book.TITLE}")
        self.assertTrue(index[2].startswith("> ") and index[3] == "")
        entries = [line for line in index if line.startswith("- [")]
        self.assertEqual([re.search(r"\]\(([^)]+)\)", line)[1] for line in entries], sdk_book.chapter_files())
        self.assertTrue(all(re.fullmatch(r"- \[[^\]]+\]\([a-z0-9-]+\.md\): \S.*", line) for line in entries))
        full = (BOOK / "llms-full.txt").read_text()
        offsets = [full.index((BOOK / name).read_text().rstrip()) for name in sdk_book.chapter_files()]
        self.assertEqual(offsets, sorted(offsets))
        self.assertLess(offsets[-1], full.index("\n# Reference\n"))

    def test_planted_controls(self):
        document = sdk_book.sdk_document()
        fresh = sdk_book.generated()
        self.assertEqual(sdk_book.stale(fresh), [])
        # An edited chapter.
        edited = [text for _, text in pages()]
        edited[0] += "\nA planted sentence.\n"
        self.assertEqual(sdk_book.stale({"llms-full.txt": sdk_book.llms_full(document, edited)}), ["llms-full.txt"])
        contents = sdk_book.chapters()
        contents[0] = (contents[0][0], contents[0][1], "A planted description.")
        self.assertEqual(sdk_book.stale({"llms.txt": sdk_book.llms_index(contents)}), ["llms.txt"])
        # A renamed public item and a changed doc comment.
        for change in ("rename", "docs"):
            planted = copy.deepcopy(document)
            entry = next(value for value in planted["index"].values()
                         if value["name"] == "Game" and "struct" in value["inner"] and not value["crate_id"])
            if change == "rename":
                for value in planted["index"].values():
                    if value["inner"].get("use", {}).get("name") == "Game":
                        value["inner"]["use"]["name"] = "PlantedGame"
                entry["name"] = "PlantedGame"
                needle = "thrum::PlantedGame"
            else:
                entry["docs"] = "A planted doc comment."
                needle = "A planted doc comment."
            text = sdk_book.llms_full(planted)
            self.assertIn(needle, text)
            self.assertEqual(sdk_book.stale({"llms-full.txt": text}), ["llms-full.txt"], change)

    def test_template_agents_open_with_the_book(self):
        text = (ROOT / "tools/thrum-cli/templates/AGENTS.md").read_text()
        opening = text.split("\n\n", 2)[1]
        self.assertIn("`thrum docs`", opening)
        positions = [text.index(f"`thrum {command}") for command in ("docs", "check", "mcp")]
        self.assertEqual(positions, sorted(positions), "AGENTS.md names thrum docs, then thrum check, then thrum mcp")


# ---------------------------------------------------------------------------
# Compiling every Rust block.


class CompileFailure(Exception):
    pass


PROGRAM = re.compile(r"^fn main\(\)", re.M)
# Put after a block that is a whole program, inside its module.
RUNS = "\n#[test]\nfn the_program_runs() -> impl std::process::Termination {\n    main()\n}\n"


def compile_blocks(chapter_pages=None, run=False, programs=False):
    """Compile each chapter's Rust blocks against the SDK at HEAD with the book's features.

    With `run`, run the blocks' tests instead of only compiling them, and print their output.
    With `programs`, run each block that has a main, and nothing else.

    A block labelled `// src/lib.rs` or `// src/rules.rs` joins its chapter's example crate. A
    failure names the page of each block the compiler refused.
    """
    chapter_pages = pages() if chapter_pages is None else chapter_pages
    modules, projects, places = [], {}, []
    line = 2
    for name, text in chapter_pages:
        stem = Path(name).stem.replace("-", "_")
        for index, (language, source) in enumerate(BLOCK.findall(text)):
            if language == "rust":
                if programs and not PROGRAM.search(source):
                    continue
                if match := re.match(r"^// src/(lib|rules)\.rs\n", source):
                    projects.setdefault(stem, {})[match[1]] = (name, source)
                else:
                    if "mod art;" in source:
                        catalog = ROOT / "tests" / "fixtures" / "sdk-guides" / stem / "art.rs"
                        source = source.replace("mod art;", f'#[path = "{catalog}"] mod art;')
                    source += RUNS if programs else ""
                    module = f"// {name}\nmod {stem}_{index} {{\n{source}\n}}\n"
                    places.append((line, line + module.count("\n"), name))
                    line += module.count("\n") + 1
                    modules.append(module)
            elif language == "toml":
                tomllib.loads(source)
    if programs and not modules:
        raise CompileFailure("no Rust block of the book has a main: is a program written another way now?")
    scratch = ROOT / "tmp" / "sdk-guides"
    scratch.mkdir(parents=True, exist_ok=True)
    features = json.dumps(list(sdk_book.FEATURES))
    with tempfile.TemporaryDirectory(dir=scratch) as work:
        work = Path(work)
        manifest = (
            '[workspace]\n[package]\nname="thrum-sdk-guide-tests"\nversion="0.0.0"\nedition="2024"\n'
            f'[dependencies]\nthrum={{ package={json.dumps(sdk_package_name())}, '
            f'path={json.dumps(str(ROOT / "crates/thrum"))}, default-features=false, features={features} }}\n'
        )
        for stem, sources in projects.items():
            project = work / stem
            project.mkdir()
            for filename, (_, source) in sources.items():
                (project / f"{filename}.rs").write_text("#![allow(dead_code)]\n" + source)
            manifest += f'[[test]]\nname="{stem}"\npath="{stem}/lib.rs"\n'
        (work / "Cargo.toml").write_text(manifest)
        (work / "src").mkdir()
        (work / "src" / "lib.rs").write_text("#![allow(dead_code)]\n" + "\n".join(modules))
        command = (["cargo", "test", "--offline"] if run or programs else
                   ["cargo", "check", "--tests", "--offline", "--message-format", "short"])
        target = os.environ.get("CARGO_TARGET_DIR", ROOT / "target")
        result = subprocess.run(
            command + ["--target-dir", target, "--manifest-path", work / "Cargo.toml"],
            cwd=ROOT, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        if run or programs:
            print(result.stdout)
        if result.returncode:
            errors = []
            for found in re.finditer(r"^(\S+?):(\d+):\d+: (error.*)$", result.stdout, re.M):
                file, at, message = found[1], int(found[2]), found[3]
                page = next((name for start, end, name in places if start <= at <= end), None)
                if page is None:
                    page = next((name for stem, sources in projects.items()
                                 for filename, (name, _) in sources.items()
                                 if file.endswith(f"{stem}/{filename}.rs")), file)
                errors.append(f"docs/sdk/{page}: {message}")
            what = "does not compile against the SDK" if errors or not programs else "does not run"
            raise CompileFailure(f"a Rust block in the book {what}:\n"
                                 + "\n".join(errors or [result.stdout[-4000:]]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compile", action="store_true", help="also compile every Rust block")
    parser.add_argument("--text", action="store_true", help="run only the checks that read files and build nothing")
    parser.add_argument("--page", action="append", default=[],
                        help="compile just this chapter's blocks and list the SDK names no chapter teaches yet")
    parser.add_argument("--programs", action="store_true", help="run each of the book's blocks that has a main")
    parser.add_argument("--run", action="append", default=[], metavar="PAGE",
                        help="run this chapter's blocks as tests, exactly as the page prints them")
    args = parser.parse_args()
    if args.run or args.programs:
        try:
            if args.programs:
                compile_blocks(programs=True)
            else:
                compile_blocks([(name, (BOOK / name).read_text()) for name in args.run], run=True)
        except CompileFailure as failure:
            raise SystemExit(str(failure))
        raise SystemExit(0)
    if args.page:
        try:
            compile_blocks([(name, (BOOK / name).read_text()) for name in args.page])
        except CompileFailure as failure:
            raise SystemExit(str(failure))
        text = "\n".join(text for _, text in pages())
        names = sdk_book.public_names(sdk_book.sdk_document())
        print("compiled; names no chapter teaches yet:",
              " ".join(sorted(name for name in names if not taught(code_text(text), name))))
        raise SystemExit(0)
    loader = unittest.defaultTestLoader
    suite = unittest.TestSuite(loader.loadTestsFromTestCase(case)
                               for case in ((Book,) if args.text else (Book, Coverage, Llms)))
    if not unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful():
        raise SystemExit(1)
    if args.compile:
        try:
            compile_blocks()
        except CompileFailure as failure:
            raise SystemExit(str(failure))
