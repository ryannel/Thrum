"""Dependency-free checks for the repository's documented conventions.

Markdown scope: inline local links and ATX headings/explicit HTML anchors, outside
fenced code. Remote URLs are not fetched. This is not a general Markdown parser.

    python3 scripts/repo_check.py                 every check, over the repository
    python3 scripts/repo_check.py --only PATH...  what can be judged from those files alone, in seconds
"""
import ast
from functools import cache
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib
from urllib.parse import unquote, urlsplit

import dev_features
import ledger as maturity_ledger
import rust_compiler
import shape_rules
from shape_matchers import mask, text_of
import sim2d_profile
from sdk_release_name import CAPSULE, MANIFEST, sdk_package_name as engine_package

ROOT = Path(__file__).resolve().parents[1]
LINK = re.compile(r"\[[^\]\n]*\]\(([^)\n]+)\)")
AUDIO_SOURCE_PACKAGES = {"hound", "lewton", "ogg", "rubato"}
RUNTIME_FORBIDDEN_AUTHORING_PACKAGES = AUDIO_SOURCE_PACKAGES | {
    "thrum-cook", "thrum-source", "rusqlite", "libsqlite3-sys",
    # G5 authoring closure: importers, encoders and the watcher never ship.
    "meshopt", "intel_tex_2", "astcenc-rs", "gltf", "notify",
}
SHIPPING_RUNTIME_TARGETS = (
    ("v1-game", "aarch64-apple-darwin"),
    ("v1-game", "wasm32-unknown-unknown"),
    ("v1-game-ios", "aarch64-apple-ios"),
    ("v1-game-ios", "aarch64-apple-ios-sim"),
    ("thrum-starter", "aarch64-apple-darwin"),
    ("skylark", "aarch64-apple-darwin"),
)
SDK_HEADLESS_FORBIDDEN_PACKAGES = {
    "metal", "raw-window-handle", "thrum-app", "thrum-asset-gpu", "thrum-matches",
    "thrum-network", "thrum-render", "thrum-transport", "wgpu", "wgpu-core", "wgpu-hal", "winit",
}


def prose(text):
    return re.sub(r"(?ms)^\s*(`{3,}|~{3,}).*?^\s*\1\s*$", "", text)


def anchors(text):
    text = prose(text)
    result = set(re.findall(r'<a\s+id=[\"\x27]([^\"\x27]+)', text))
    counts = {}
    for heading in re.findall(r"(?m)^#{1,6}\s+(.+?)\s*#*\s*$", text):
        name = re.sub(r"[^\w\- ]", "", heading.lower()).replace(" ", "-")
        count = counts.get(name, 0)
        counts[name] = count + 1
        result.add(name if count == 0 else f"{name}-{count}")
    return result


def check_links(root, files, known=None):
    """The dead links in `files`. A link leads to one of `known`, or by default to a tracked file."""
    errors = []
    count = 0
    if known is None and shape_rules.owns_history(root):
        known = shape_rules.git(root, "ls-files", "-z").stdout.split("\0")
    if known is not None:
        known = {path for path in known if path}
        known |= {parent.as_posix() for path in known for parent in Path(path).parents}

    # Several thousand links share a few hundred destinations. Keep this cache
    # local to the scan so a later check sees edits to a destination.
    @cache
    def headings(dest):
        return anchors(dest.read_text(encoding="utf-8"))

    for path in files:
        if path.is_relative_to(root / "vendor"):
            continue  # the page of somebody's release, whose links lead into their own repository
        for match in LINK.finditer(prose(path.read_text(encoding="utf-8"))):
            value = match[1].strip()
            if value.startswith("<"):
                value = value[1:value.index(">")]
            else:
                value = value.split(' "', 1)[0]
            url = urlsplit(value)
            if url.scheme or url.netloc:
                continue
            if url.path and Path(os.path.normpath(path.parent / unquote(url.path))).is_relative_to(root / ".orchestrate"):
                continue  # the working folder: records kept on this computer, outside git
            dest = (path.parent / unquote(url.path)).resolve() if url.path else path
            count += 1
            label = f"{path.relative_to(root)}: {value}"
            relative = dest.relative_to(root).as_posix() if dest.is_relative_to(root) else None
            if relative is None or not dest.exists() or (known is not None and relative not in known):
                errors.append(f"missing/outside local link: {label}")
            elif url.fragment and dest.suffix == ".md" and unquote(url.fragment) not in headings(dest):
                errors.append(f"missing anchor: {label}")
    return errors, count


def published_closure(packages, roots):
    """The union of all normal/build/optional/target workspace edges, never dev edges."""
    pending = list(roots)
    found = set()
    while pending:
        name = pending.pop()
        if name in found or name not in packages:
            continue
        found.add(name)
        pending.extend(dep["name"] for dep in packages[name]["dependencies"]
                       if dep.get("path") and dep.get("kind") != "dev")
    return found


def check_published_manifests(root, metadata, policy):
    release = policy.get("published_manifests")
    if release is None:
        return []
    members = set(metadata["workspace_members"])
    packages = {p["name"]: p for p in metadata["packages"] if p["id"] in members}
    published = published_closure(packages, release["roots"])
    version = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    changelog = (root / release["changelog"]).read_text()
    errors = []
    if (root / MANIFEST).is_file() and (
        not (root / CAPSULE).is_file() or (root / CAPSULE).read_text() != engine_package(root) + "\n"
    ):
        errors.append("packaged SDK name is stale: run python3 scripts/sdk_release_name.py")
    if not re.search(rf"(?m)^## {re.escape(version)}(?:\s|$)", changelog):
        errors.append(f"published workspace version has no changelog entry: {version}")
    if not set(release["roots"]) <= published:
        errors.append("published manifest roots must be registered workspace crates")
    for name in sorted(published):
        package = packages[name]
        for dep in package["dependencies"]:
            if not (dep.get("path") or dep["name"] in packages) or not ships_engine_edge(package, dep, root):
                continue
            if dep["req"] != f"={version}":
                errors.append(f"{name}: published engine dependency {dep['name']} must use ={version}")
            if dep["name"] not in published:
                errors.append(f"{name}: packaged dependency {dep['name']} is outside the release closure")
    return errors


def ships_engine_edge(package, dep, root):
    """Cargo strips path-only dev edges but retains even an explicit '*' version."""
    if not dep.get("path") or dep.get("kind") != "dev" or dep["req"] != "*":
        return True
    manifest_path = Path(package["manifest_path"])
    manifest = tomllib.loads(manifest_path.read_text())
    alias = dep.get("rename") or dep["name"]
    # Cargo normalizes cfg() in metadata. Compare the path in each scope
    # rather than assuming an exact spelling of the target expression.
    for scope in [manifest, *manifest.get("target", {}).values()]:
        spec = scope.get("dev-dependencies", {}).get(alias, {})
        base = manifest_path.parent
        if isinstance(spec, dict) and spec.get("workspace"):
            workspace = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]
            spec = workspace.get("dependencies", {}).get(alias, {})
            base = root
        if (isinstance(spec, dict) and "version" in spec and "path" in spec
                and (base / spec["path"]).resolve() == Path(dep["path"]).resolve()):
            return True
    return False


def published_external_error(name, dep, declared, exceptions, resolved):
    dependency = dep["name"]
    pin = declared["requirement"]
    if exceptions.get(dependency, "").strip():
        if dep["req"] != pin:
            return f"{name}: published external dependency must keep exact pin {pin}: {dependency}"
    elif dep["req"].startswith("="):
        return f"{name}: published external dependency must use a range: {dependency}"
    elif dep["req"] != "^" + pin.removeprefix("="):
        return f"{name}: published external dependency must start at {pin}: {dependency}"
    # Cargo matches a version without its build metadata, as in 0.25.17+spec-1.1.0.
    if pin.removeprefix("=") not in {version.partition("+")[0] for version in resolved}:
        return f"{name}: published external dependency must resolve to {pin}: {dependency}"
    return None


def check_packages(root, metadata, policy):
    errors = []
    members = set(metadata["workspace_members"])
    packages = {p["name"]: p for p in metadata["packages"] if p["id"] in members}
    configured = policy["packages"]
    if len(packages) != len(members):
        errors.append("workspace package names must be unique")
    if packages.keys() != configured.keys():
        errors.append(f"package registry mismatch: actual={sorted(packages)}, policy={sorted(configured)}")
    manifests = {str(Path(p["manifest_path"]).resolve().parent): name for name, p in packages.items()}
    boundary = policy.get("boundaries", {})
    if "external_game" in boundary or "game_manifest" in boundary:
        errors.append("games live outside this workspace; remove external_game and game_manifest from .config/architecture.toml")
    for name, entry in configured.items():
        if entry.get("role") == "game" or entry.get("game") is True or "external_game" in entry:
            errors.append(f"games live outside this workspace; workspace package cannot declare itself a game: {name}")
    external = policy.get("external_dependencies", {})
    used_external = set()
    release = policy.get("published_manifests", {})
    published = published_closure(packages, release.get("roots", []))
    exceptions = release.get("exact_exceptions", {})
    locked = tomllib.loads((root / "Cargo.lock").read_text())["package"] if published else []
    versions = {}
    locked_edges = {}
    for entry in locked:
        versions.setdefault(entry["name"], set()).add(entry["version"])
        if entry.get("source") is None:
            locked_edges[entry["name"]] = [item.split() for item in entry.get("dependencies", [])]
    for name, package in packages.items():
        if name not in configured:
            continue
        entry = configured[name]
        manifest_path = Path(package["manifest_path"]).resolve()
        if not manifest_path.is_relative_to(root.resolve()):
            errors.append(f"workspace manifest outside repository: {name}")
        if manifest_path != (root / entry["manifest"]).resolve():
            errors.append(f"unexpected manifest path: {name}")
        manifest = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
        if manifest.get("lints") != {"workspace": True}:
            errors.append(f"{name} must inherit workspace lints")
        for key in ("version", "edition", "rust-version", "publish"):
            if manifest["package"].get(key) != {"workspace": True}:
                errors.append(f"{name} must inherit package.{key}")
        allowed = set(entry["allowed_workspace_dependencies"])
        if allowed - packages.keys():
            errors.append(f"unknown dependency in policy for {name}: {sorted(allowed - packages.keys())}")
        actual_edges = set()
        # Cargo metadata preserves every declared dependency, including dev/build/target/rename.
        for dep in package["dependencies"]:
            dep_path = dep.get("path")
            if dep_path:
                dependency = manifests.get(str(Path(dep_path).resolve()))
                if dependency is None:
                    errors.append(f"{name}: path dependency outside registered workspace: {dep_path}")
                else:
                    actual_edges.add(dependency)
                    if dependency not in allowed:
                        errors.append(f"forbidden workspace dependency: {name} -> {dependency}")
            else:
                dependency = dep["name"]
                used_external.add(dependency)
                if dependency in AUDIO_SOURCE_PACKAGES and name != "thrum-cook":
                    errors.append(f"authoring-only audio dependency: {name} -> {dependency}")
                declared = external.get(dependency)
                if declared is None:
                    errors.append(f"unregistered external dependency: {name} -> {dependency}")
                    continue
                required = {"requirement", "license", "purpose", "target_cost"}
                missing = required - declared.keys()
                if missing or any(not str(declared.get(key, "")).strip() for key in required):
                    errors.append(f"incomplete external dependency policy: {dependency}: {sorted(missing)}")
                if dep.get("source") is None or not str(dep["source"]).startswith("registry+"):
                    errors.append(f"external dependency must use a pinned registry release: {dependency}")
                if name in published and not missing:
                    resolved = set()
                    for edge in locked_edges.get(name, []):
                        if edge[0] == dependency:
                            resolved.update(edge[1:2] or versions[dependency])
                    if problem := published_external_error(name, dep, declared, exceptions, resolved):
                        errors.append(problem)
                elif dep.get("req") != declared.get("requirement") or not str(dep.get("req", "")).startswith("="):
                    errors.append(f"external dependency must use declared exact version: {dependency}")
        if allowed - actual_edges:
            errors.append(f"unused workspace dependency policy for {name}: {sorted(allowed - actual_edges)}")
    if external.keys() - used_external:
        errors.append(f"unused external dependency policy: {sorted(external.keys() - used_external)}")
    return errors


def check_unused_direct_dependencies(metadata, policy):
    """Reject a direct dependency whose crate name is never referenced in package Rust source."""
    errors = []
    members = set(metadata["workspace_members"])
    for package in metadata["packages"]:
        if package["id"] not in members:
            continue
        directory = Path(package["manifest_path"]).parent
        if policy["packages"][package["name"]].get("features_only"):
            continue  # It has no code: its dependencies only turn features on.
        implicit = policy["packages"][package["name"]].get("implicit_dependencies", {})
        declared = {
            (dependency.get("rename") or dependency["name"])
            for dependency in package["dependencies"]
        }
        for name, reason in implicit.items():
            if name not in declared or not reason.strip():
                errors.append(f"invalid implicit dependency record: {package['name']} -> {name}")
        texts = [text_of(path) for path in rust_under(directory)]
        for dependency in package["dependencies"]:
            name = (dependency.get("rename") or dependency["name"]).replace("-", "_")
            if dependency["name"] in implicit:
                continue
            path_head = re.compile(rf"\b{re.escape(name)}\s*::")
            # Nearly every name is in one of the first files read, spelled plainly.
            if not any(name in text and path_head.search(text) for text in texts):
                errors.append(f"unused direct dependency: {package['name']} -> {name}")
    return errors


# The two crates a release has in a registry: the one a game names, and the one a person installs. A person's own
# Cargo compiles them, so each is in no workspace but its own.
APART = ("crates/sdk/Cargo.toml", "tools/thrum-start/Cargo.toml")


def check_crates_apart(root):
    """They say which engine they belong to, and bring no other crate."""
    errors = []
    for name in APART:
        path = root / name
        if not path.is_file():
            continue
        manifest = tomllib.loads(path.read_text())
        engine = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["package"]["version"]
        if manifest["package"]["version"] != engine:
            errors.append(f"{name}: version must be the engine's, {engine}")
        if manifest.get("workspace") != {} or manifest.keys() & {"dependencies", "build-dependencies", "features"}:
            errors.append(f"{name}: a workspace of its own, no dependencies and no features")
    return errors


def check_manifest_inventory(root, metadata):
    """Every package manifest under owned crate/tool roots joins the workspace."""
    members = set(metadata["workspace_members"])
    registered = {Path(p["manifest_path"]).resolve() for p in metadata["packages"] if p["id"] in members}
    discovered = set()
    for owned in (root / "crates", root / "tools", root / "examples"):
        if not owned.exists():
            continue
        for directory, names, files in os.walk(owned):
            names[:] = [n for n in names if n not in {"target", "target.noindex", "tmp", ".git"}]
            if "Cargo.toml" in files:
                discovered.add((Path(directory) / "Cargo.toml").resolve())
    errors = check_crates_apart(root)
    for path in sorted(discovered - registered - {(root / name).resolve() for name in APART}):
        display = path.relative_to(root.resolve()).as_posix() if path.is_relative_to(root.resolve()) else str(path)
        errors.append(f"unregistered package manifest: {display}")
    return errors


def normal_runtime_packages(root, channel, package, target, *, default_features=True):
    """Read the normal dependency closure of a package for the requested target scope."""
    label = f"{package} on {target}"
    command = [
        "rustup", "run", channel, "cargo", "tree", "--package", package,
        "--target", target, "--edges", "normal", "--prefix", "none",
        "--color", "never", "--locked", "--offline",
    ]
    if not default_features:
        command.append("--no-default-features")
    result = subprocess.run(command, cwd=root, capture_output=True, text=True, check=False)
    if result.returncode:
        raise ValueError(f"{label} runtime dependency tree failed: {result.stderr.strip()}")
    present = {line.split()[0] for line in result.stdout.splitlines() if line.strip()}
    if package not in present:
        raise ValueError(f"{label} is missing from its runtime dependency tree")
    return present


def check_shipping_runtime_closures(root, channel):
    """Keep authoring and SQLite out of each shipping game's normal dependency graph."""
    errors = []
    for package, target in SHIPPING_RUNTIME_TARGETS:
        try:
            present = normal_runtime_packages(root, channel, package, target)
        except ValueError as error:
            errors.append(str(error))
            continue
        errors.extend(
            f"{package} on {target} includes authoring package: {name}"
            for name in sorted(present & RUNTIME_FORBIDDEN_AUTHORING_PACKAGES)
        )
    return errors


def check_sdk_headless_closure(root, channel):
    """Resolve the real headless game alone, including target-specific normal edges."""
    try:
        present = normal_runtime_packages(root, channel, "skylark", "all", default_features=False)
    except ValueError as error:
        return [str(error)]
    return [f"skylark with default features off includes headless-forbidden package: {name}"
            for name in sorted(present & SDK_HEADLESS_FORBIDDEN_PACKAGES)]


def check_skills(root):
    errors = []
    for path in (root / ".agents/skills").glob("*/SKILL.md"):
        match = re.match(r"---\n(.*?)\n---", path.read_text(encoding="utf-8"), re.S)
        if not match:
            errors.append(f"missing skill metadata: {path.name}")
            continue
        fields = dict(re.findall(r"^(name|description): (.+)$", match[1], re.M))
        if fields.get("name") != path.parent.name or not fields.get("description"):
            errors.append(f"invalid skill name/description: {path.parent.name}")
    return errors


RUST_ROOTS = ("crates", "examples", "tools")
TEST_MOD = re.compile(r"(pub(\([^)]*\))?\s+)?mod\s+\w+\s*[;{]")
BARE_IGNORE = re.compile(r"#\[ignore\]")
# Size backstops count code lines: no blanks, comments or inline test modules. A note is a
# prompt to check cohesion, not an instruction to split; the limit stops unbounded growth.
# Small limits fragment coherent code, so these stay deliberately generous.
FILE_LINES = {"production": (1_000, 2_500), "test": (2_000, 4_000)}


def is_test_file(relative):
    name = relative.rsplit("/", 1)[-1]
    return (
        not f"/{relative}".count("/src/")
        or "/src/tests/" in f"/{relative}"
        or name == "tests.rs"
        or name.endswith(("_test.rs", "_tests.rs"))
    )


def code_lines(lines):
    count, skip_to_close, pending_test = 0, False, False
    for line in lines:
        stripped = line.strip()
        if skip_to_close:
            skip_to_close = line != "}"
            continue
        if stripped == "#[cfg(test)]":
            pending_test = True
            continue
        if pending_test and TEST_MOD.match(stripped) and stripped.endswith("{"):
            skip_to_close, pending_test = True, False
            continue
        if not stripped.startswith(("#[", "//")):
            pending_test = False
        if stripped and not stripped.startswith("//"):
            count += 1
    return count


def rust_under(folder):
    for directory, names, files in os.walk(folder):
        names[:] = [n for n in names if n not in {"target", "target.noindex", "tmp"}]
        yield from (Path(directory) / f for f in files if f.endswith(".rs"))


COMPILERS_NAME = re.compile(r"\bany::(\{[^}]*\b)?type_name\b")


def check_engine_names(root):
    """A save, a recording and a digest hold the names of types, and the compiler gives the engine's
    items another crate's name than a game does."""
    source = root / "crates/thrum/src"
    names = source / "names.rs"
    return [f"{path.relative_to(root).as_posix()}: use crate::names::type_name, not the compiler's"
            for path in sorted(rust_under(source))
            if path != names and COMPILERS_NAME.search(path.read_text(encoding="utf-8"))]


def rust_files(root):
    return sorted(path for base in RUST_ROOTS for path in rust_under(root / base))


def check_rust_layout(root, files):
    """Keep test code out of production items, explain skipped tests and bound file growth.

    Returns blocking errors and advisory notes.
    """
    errors, notes = [], []
    for path in files:
        relative = path.relative_to(root).as_posix()
        lines = text_of(path).splitlines()
        production = not is_test_file(relative)
        note_at, limit = FILE_LINES["production" if production else "test"]
        size = code_lines(lines)
        if size > limit:
            errors.append(f"{relative}: {size} code lines exceeds {limit}; split by responsibility")
        elif size > note_at:
            notes.append(f"{relative}: {size} code lines; check it still holds one responsibility")
        for index, line in enumerate(lines):
            stripped = line.strip()
            if BARE_IGNORE.search(stripped):
                errors.append(f"{relative}:{index + 1}: #[ignore] needs a reason; timing belongs in benches/")
            if not production or stripped != "#[cfg(test)]":
                continue
            following = next(
                (l.strip() for l in lines[index + 1:] if l.strip() and not l.strip().startswith(("#[", "//"))),
                "",
            )
            if not TEST_MOD.match(following):
                errors.append(f"{relative}:{index + 1}: #[cfg(test)] may gate only a test module, not production items")
    return errors, notes


LONG_TESTS = ".config/long-tests.txt"
REASONED_IGNORE = re.compile(r'#\[ignore\s*=\s*"((?:[^"\\]|\\.)*)"\s*\]')


def parse_main_tier_list(text):
    """Parse the long-test list into its binaries, its feature entries and its errors.

    A long-test line is `<package> <test binary>[::<module>] release|debug`. A feature line is
    `<package> features=<feature>[,<feature>...] [cpu-later] [<test binary>...]`: with no binary it covers
    every test binary of the package. Returns
    ({(package, binary)}, [(package, {feature}, {binary} or None, line)], errors).
    """
    listed, features, errors = set(), [], []
    for number, line in enumerate(text.splitlines(), 1):
        fields = line.split("#", 1)[0].split()
        if not fields:
            continue
        if len(fields) >= 2 and fields[1].startswith("features="):
            names = frozenset(name for name in fields[1].removeprefix("features=").split(",") if name)
            if not names:
                errors.append(f"{LONG_TESTS}:{number}: `features=` names no feature")
                continue
            binaries = fields[3:] if fields[2:3] == ["cpu-later"] else fields[2:]
            features.append((fields[0], names, frozenset(binaries) or None, number))
            continue
        if len(fields) != 3 or fields[2] not in {"release", "debug"}:
            errors.append(f"{LONG_TESTS}:{number}: expected `<package> <test binary>[::<module>] release|debug` "
                          "or `<package> features=<feature>[,...] [cpu-later] [<test binary>...]`")
            continue
        listed.add((fields[0], fields[1]))
    return listed, features, errors


def long_test_list(text):
    """Parse the long-test list's binaries into ({(package, binary)}, errors)."""
    listed, _, errors = parse_main_tier_list(text)
    return listed, errors


MOD_TOKEN = re.compile(r"[{}]|\bmod\s+(\w+)\s*([;{])")
MOD_FILE = re.compile(r"mod\s+\w+\s*;")
PATH_ATTRIBUTE = re.compile(r'#\[path\s*=\s*"([^"]+)"\]\s*(?:pub(?:\([^)]*\))?\s+)?$')


def module_files(root_file, module=None):
    """The root file of a test binary and every file its `mod name;` declarations reach, or with `module`
    only the files of that one module of the root.

    A declaration inside an inline module, as `mod error_types { mod lane; }`, resolves under that module's
    folder, as Rust resolves it.
    """
    seen, pending = [], [root_file]
    while pending:
        path = pending.pop()
        if path in seen or not path.is_file():
            continue
        seen.append(path)
        text = text_of(path)
        own = path.parent if path == root_file or path.name == "mod.rs" else path.parent / path.stem
        inline, depth = [], 0  # inline modules open around this point, as (depth outside, name)
        code = mask(text, strings=True)
        # Counting every brace is slow, and what follows the last declaration changes nothing.
        last = max((declared.end() for declared in MOD_FILE.finditer(code)), default=0)
        for match in MOD_TOKEN.finditer(code, 0, last):
            if match.group(0) == "{":
                depth += 1
            elif match.group(0) == "}":
                depth -= 1
                if inline and inline[-1][0] == depth:
                    inline.pop()
            elif match.group(2) == "{":
                inline.append((depth, match.group(1)))
                depth += 1
            elif module and path == root_file and module != (inline[0][1] if inline else match.group(1)):
                continue
            else:
                folder = own.joinpath(*(name for _, name in inline))
                attribute = PATH_ATTRIBUTE.search(text[max(0, match.start() - 300):match.start()])
                if attribute:
                    pending.append((path.parent / attribute.group(1)).resolve())
                else:
                    pending += [folder / f"{match.group(1)}.rs", folder / match.group(1) / "mod.rs"]
    return seen[1:] if module else seen


def check_test_files_compiled(root, metadata, modules_of=module_files):
    """Every Rust file under a package's `tests/` folder is compiled by one of its test targets, or by a
    bench or example whose files sit there.

    Cargo builds no file in `tests/` that no target declares, and says nothing, so a test file left out of
    the package's `it` target would never run.
    """
    errors = []
    members = set(metadata["workspace_members"])
    for package in metadata["packages"]:
        folder = Path(package["manifest_path"]).parent / "tests"
        if package["id"] not in members or not folder.is_dir():
            continue
        reached = set()
        for target in package["targets"]:
            if {"test", "bench", "example"} & set(target["kind"]):
                reached.update(path.resolve() for path in modules_of(Path(target["src_path"]).resolve()))
        manifest = Path(package["manifest_path"]).relative_to(root).as_posix()
        it = (folder / "it.rs").relative_to(root).as_posix()
        for path in sorted(folder.rglob("*.rs")):
            if path.resolve() in reached:
                continue
            errors.append(
                f"{path.relative_to(root).as_posix()}: no test target of {package['name']} compiles this file, so "
                f"its tests never run; declare it as `mod {path.stem};` in {it}, or in the module whose folder "
                f"holds it, or as a [[test]] in {manifest} if it has to run apart")
    return errors


def check_long_tests(root, metadata, list_text, modules_of=module_files):
    """A long test runs in a binary, or a module of one, that the long-test list names, and what it names
    holds only long tests.

    `./dev long-tests` runs every ignored test a line reaches, so a long test outside the list runs in no
    tier, and another ignored test inside it would run there unnoticed.
    """
    listed, errors = long_test_list(list_text)
    members = set(metadata["workspace_members"])
    binaries = {}  # file -> {(package, binary)}
    targets, reached = set(), set()
    for package in metadata["packages"]:
        if package["id"] not in members:
            continue
        for target in package["targets"]:
            if "test" not in target["kind"]:
                continue
            targets.add((package["name"], target["name"]))
            source = Path(target["src_path"]).resolve()
            for path in modules_of(source):
                binaries.setdefault(path, set()).add((package["name"], target["name"]))
            for name, entry in listed:
                binary, _, module = entry.partition("::")
                if module and (name, binary) == (package["name"], target["name"]):
                    for path in module_files(source, module):
                        reached.add((name, entry))
                        binaries.setdefault(path, set()).add((name, entry))
    for package, entry in sorted(listed - targets - reached):
        binary, _, module = entry.partition("::")
        errors.append(f"{LONG_TESTS}: {package} has no module {module} in its test binary {binary}"
                      if (package, binary) in targets else f"{LONG_TESTS}: {package} has no test binary {binary}")
    for path in rust_files(root):
        text = text_of(path)
        if "#[ignore" not in text:
            continue
        relative = path.relative_to(root).as_posix()
        holders = binaries.get(path.resolve(), set())
        for match in REASONED_IGNORE.finditer(text):
            line = text.count("\n", 0, match.start()) + 1
            name = re.search(r"fn\s+(\w+)", text[match.end():])
            name = name.group(1) if name else "?"
            if match.group(1).startswith("long:"):
                if len(match.group(1).removeprefix("long:").split()) < 3:
                    errors.append(f"{relative}:{line}: long test {name} says why it is long after `long:`, as the "
                                  "fault that only this length shows")
                if not holders & listed:
                    errors.append(
                        f"{relative}:{line}: long test {name} is in no test binary or module {LONG_TESTS} names, so it "
                        "runs in no command; add `<package> it::<module> release` there, or make the test fast")
            elif holders & listed:
                found = ", ".join(" ".join(pair) for pair in sorted(holders & listed))
                errors.append(
                    f"{relative}:{line}: ignored test {name} is in {found}, which {LONG_TESTS} names, so "
                    "`./dev long-tests` would run it; only a test whose reason starts `long:` may sit there")
    return errors


CFG_START = re.compile(r"\bcfg(?:_attr)?!?\s*\(")
CFG_FEATURE = re.compile(r'\bfeature\s*=\s*"([^"]+)"')
NOT_START = re.compile(r"\bnot\s*\(")


def balanced(text, start):
    """The index just past the `)` that closes the `(` before `start`."""
    depth, end = 1, start
    while end < len(text) and depth:
        depth += {"(": 1, ")": -1}.get(text[end], 0)
        end += 1
    return end


def cfg_spans(text):
    """Each `cfg`, `cfg_attr` or `cfg!` in the text as (start, end of its arguments, start of arguments)."""
    return [(m.start(), balanced(text, m.end()), m.end()) for m in CFG_START.finditer(text)]


def every_test_build(arguments):
    """Whether a `cfg` holds in every test build whatever its features: `any(..)` with a plain `test` in it."""
    start = re.match(r"\s*any\s*\(", arguments)
    if not start:
        return False
    depth, members = 0, [""]
    for letter in arguments[start.end():balanced(arguments, start.end()) - 1]:
        depth += {"(": 1, ")": -1}.get(letter, 0)
        if letter == "," and not depth:
            members.append("")
        else:
            members[-1] += letter
    return "test" in (member.strip() for member in members)


def gating_features(arguments):
    """The features a `cfg`'s arguments need on. A feature under `not(...)` only turns code off, and code
    that runs with a feature off already runs in `./dev check`, so it is left out."""
    if every_test_build(arguments):
        return []
    kept, last = [], 0
    for m in NOT_START.finditer(arguments):
        if m.start() < last:
            continue
        kept.append(arguments[last:m.start()])
        last = balanced(arguments, m.end())
    kept.append(arguments[last:])
    return CFG_FEATURE.findall("".join(kept))


def cfg_features(text, spans=None):
    """Every Cargo feature a `cfg`, `cfg_attr` or `cfg!` in the text gates on, with its line. With `spans`,
    only cfgs that start inside one of those (start, end) ranges."""
    found = []
    for start, end, arguments in cfg_spans(text):
        if spans is not None and not any(a <= start < b for a, b in spans):
            continue
        line = text.count("\n", 0, start) + 1
        found += [(line, name) for name in gating_features(text[arguments:end - 1])]
    return found


ATTRIBUTE = re.compile(r"#!?\[")
TEST_TOKEN = re.compile(r"\btest\b")
TEST_MOD = re.compile(r"\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*([;{])")


def test_code(text):
    """Where test code sits in a source file that is not itself a test file, and the modules it declares
    test-only. Returns ([(start, end)], [(module name, `#[path]` or None)]).

    Test code is a `#[cfg(...)]`-gated module whose cfg names `test` (its body, or its file), any item whose
    attributes hold `#[test]` or a cfg naming `test` (its attributes), and those attributes' cfgs.
    """
    plain = mask(text, strings=True)
    spans, files = [], []
    position = 0
    while (m := ATTRIBUTE.search(plain, position)):
        # One run of attributes, then the item they belong to.
        run_start, end = m.start(), m.start()
        attributes = []
        while (a := ATTRIBUTE.match(plain, end)) or (attributes and plain[end:end + 1].isspace()):
            if a:
                close = end + plain[end:].find("[") + 1
                depth, j = 1, close
                while j < len(plain) and depth:
                    depth += {"[": 1, "]": -1}.get(plain[j], 0)
                    j += 1
                attributes.append(plain[a.end():j - 1])
                end = j
            else:
                end += 1
        position = max(end, m.end())
        testing = any(attr.strip() == "test" or attr.strip().endswith("::test")
                      or (attr.lstrip().startswith("cfg") and TEST_TOKEN.search(attr)) for attr in attributes)
        if not testing:
            continue
        spans.append((run_start, end))
        module = TEST_MOD.match(plain, end)
        if module and any(attr.lstrip().startswith("cfg") and TEST_TOKEN.search(attr) for attr in attributes):
            if module.group(2) == "{":
                body = balanced(plain.replace("{", "(").replace("}", ")"), module.end())
                spans.append((module.end(), body))
                position = body
            else:
                path = next((re.search(r'"([^"]+)"', text[run_start:end]) for attr in attributes
                             if attr.lstrip().startswith("path")), None)
                files.append((module.group(1), path.group(1) if path else None))
    return spans, files


def workspace_features(packages):
    """The features `cargo test --workspace` turns on for each package on this Mac.

    A package's default features, and those another member turns on through a dependency that is not
    optional and not only for wasm32, with what each of them turns on in turn. A test those gate runs in
    every build already.
    """
    names = {package["name"]: package for package in packages}
    enabled = {name: set(package["features"].get("default", [])) for name, package in names.items()}
    for package in packages:
        for dependency in package["dependencies"]:
            target = dependency.get("target") or ""
            if dependency["name"] not in names or dependency["optional"] or (
                    "wasm32" in target and not target.startswith("cfg(not(")):
                continue
            enabled[dependency["name"]].update(dependency["features"])
    for name, features in enabled.items():
        pending = list(features)
        while pending:
            for implied in names[name]["features"].get(pending.pop(), []):
                if implied not in features and implied in names[name]["features"]:
                    features.add(implied)
                    pending.append(implied)
    return enabled


LIBRARY_KINDS = {"lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"}


def check_feature_tests(root, metadata, list_text, modules_of=module_files):
    """No Cargo feature takes a test out of every tier unnoticed, however the test is gated.

    A test target's `required-features`, and every feature a `cfg` gates test code on, must be covered by a
    feature line of the long-test list for that file's package: whole, or by the test binary the code builds
    into, where `lib` names the library's own tests. Test code is every file a test target reaches, every
    file of a test-only module, and in any other source file the test modules, `#[test]` items and cfgs that
    name `test`. A file several binaries share, or test code outside the library's tree and the test
    targets, is covered only by a whole entry. `./dev check` lints the listed packages with those features
    and `./dev long-tests` runs them.
    """
    _, entries, _ = parse_main_tier_list(list_text)
    members = set(metadata["workspace_members"])
    packages = [p for p in metadata["packages"] if p["id"] in members]
    names = {p["name"]: p for p in packages}
    errors = []
    for package, features, binaries, number in entries:
        if package not in names:
            errors.append(f"{LONG_TESTS}:{number}: no workspace package {package}")
            continue
        targets = {t["name"] for t in names[package]["targets"] if "test" in t["kind"]}
        if any(set(t["kind"]) & LIBRARY_KINDS for t in names[package]["targets"]):
            targets.add("lib")
        for binary in sorted((binaries or set()) - targets):
            errors.append(f"{LONG_TESTS}:{number}: {package} has no test binary {binary}")
        known = set(names[package].get("features", {}))
        for feature in sorted(f for f in features if "/" not in f and f not in known):
            errors.append(f"{LONG_TESTS}:{number}: {package} has no feature {feature}")

    always = workspace_features(packages)

    def covered(package, feature, holders):
        """One line turns on `feature` (a name or a set that must all be on together) for these holders."""
        wanted = ({feature} if isinstance(feature, str) else set(feature)) - always.get(package, set())
        if not wanted:
            return True
        for listed, features, binaries, _ in entries:
            if listed != package or not wanted <= features:
                continue
            if binaries is None or (len(holders) == 1 and holders <= binaries):
                return True
        return False

    def missing(where, package, feature, how):
        return (f"{where}: {how} feature {feature}, and no line of {LONG_TESTS} covers {package} with it, so "
                f"its tests run in no tier; add `{package} features={feature}` there, whole or with the test "
                "binary (`lib` for the library's own tests)")

    binaries, owners, library = {}, [], set()  # file -> {binary}; (package directory, name); library files
    for package in packages:
        directory = Path(package["manifest_path"]).resolve().parent
        owners.append((f"{directory}/", package["name"]))
        for target in package["targets"]:
            source = Path(target["src_path"]).resolve()
            if set(target["kind"]) & LIBRARY_KINDS:
                library.update(modules_of(source))
            if "test" not in target["kind"]:
                continue
            required = target.get("required-features", [])
            if required and not covered(package["name"], required, {target["name"]}):
                # Cargo builds the target only when every one is on, so one line must give them all.
                where = Path(package["manifest_path"]).resolve().relative_to(root).as_posix()
                errors.append(missing(f"{where} [[test]] {target['name']}", package["name"], ",".join(required),
                                      "requires"))
            for path in modules_of(source):
                binaries.setdefault(path, set()).add(target["name"])
    owners.sort(key=lambda owner: len(owner[0]), reverse=True)

    # Source files: test-only module files, then the test code inside every other file.
    sources = {path.resolve(): path for path in rust_files(root)}
    test_files, scanned = set(), {}
    for resolved, path in sources.items():
        if resolved in binaries:
            continue
        relative = path.relative_to(root).as_posix()
        if is_test_file(relative) or "/tests/" in f"/{relative}":
            test_files.add(resolved)
            continue
        text = text_of(path)
        if "test" not in text:
            continue
        spans, modules = test_code(text)
        scanned[resolved] = (text, spans)
        own = resolved.parent if resolved.name in {"lib.rs", "main.rs", "mod.rs"} else resolved.parent / resolved.stem
        for name, explicit in modules:
            roots = [(resolved.parent / explicit).resolve()] if explicit else [own / f"{name}.rs", own / name / "mod.rs"]
            for module_root in roots:
                if module_root.is_file():
                    test_files.update(modules_of(module_root))
    for resolved, path in sorted(sources.items(), key=lambda item: item[1]):
        if resolved in binaries or resolved in test_files:
            text, spans = text_of(path), None
        elif resolved in scanned and scanned[resolved][1]:
            text, spans = scanned[resolved]
        else:
            continue
        if "feature" not in text:
            continue
        package = next((name for directory, name in owners if str(resolved).startswith(directory)), None)
        if package is None:
            continue
        holders = binaries.get(resolved) or ({"lib"} if resolved in library else set())
        reported = set()
        relative = path.relative_to(root).as_posix()
        for line, feature in cfg_features(text, spans):
            if feature not in reported and not covered(package, feature, holders):
                reported.add(feature)
                errors.append(missing(f"{relative}:{line}", package, feature, "a `cfg` gates a test on"))
    return errors


# What a script may import from outside the repository.
SCRIPT_PACKAGES = {"numpy"}
IMPORT_LINE = re.compile(r"\bfrom\s+([\w.]+)\s+import\b|\bimport\s+([\w.](?:[\w., \t]|\\\n)*)")


def check_script_imports(root, files):
    """A script that imports a deleted neighbour fails only when somebody runs it, so name it here."""
    errors = []
    beside = cache(lambda folder: {other.stem for other in folder.glob("*.py")})
    for path in files:
        known = beside(path.parent) | beside(root / "scripts") | SCRIPT_PACKAGES | sys.stdlib_module_names
        text = path.read_text(encoding="utf-8")
        # Parsing them all takes a second. A line that seems to import is parsed only when it names something
        # unknown, which it may do in a string.
        names = [name for match in IMPORT_LINE.finditer(text) for name in (match[1] or match[2].replace("\\\n", "")).split(",")]
        if all(name.split()[0].split(".")[0] in known for name in names if name.strip()):
            continue
        for node in ast.walk(ast.parse(text)):
            if isinstance(node, ast.Import):
                names = [alias.name for alias in node.names]
            elif isinstance(node, ast.ImportFrom) and node.level == 0:
                names = [node.module]
            else:
                continue
            errors += [f"{path.relative_to(root)}:{node.lineno}: imports {name}, which does not exist"
                       for name in names
                       if name.split(".")[0] not in known]
    return errors


def markdown_files(root):
    result = []
    for directory, names, files in os.walk(root):
        # A nested checkout owns its own checks, including in-progress docs.
        # Worktrees use a .git file; ordinary clones use a directory.
        names[:] = [n for n in names
                    if n not in {".git", "target", "target.noindex", "tmp", "__pycache__"}
                    and not (Path(directory) / n / ".git").exists()]
        result.extend(Path(directory) / f for f in files if f.endswith(".md"))
    return sorted(result)


def tracked_scripts():
    return [ROOT / path for path in shape_rules.files_in(ROOT)
            if path.startswith("scripts/") and path.endswith(".py") and (ROOT / path).is_file()]


def workspace_metadata(root):
    """Cargo's description of the workspace's packages, and the toolchain channel that gave it."""
    # Explicit rustup avoids silently using an unrelated standalone Cargo installation.
    channel = tomllib.loads((root / "rust-toolchain.toml").read_text(encoding="utf-8"))["toolchain"]["channel"]
    output = subprocess.check_output(["rustup", "run", channel, "cargo", "metadata", "--no-deps", "--format-version", "1", "--locked", "--offline"], cwd=root, encoding="utf-8")
    return json.loads(output), channel


def check_crate_policy(root):
    """The faults of the workspace's crates: their edges, versions, releases and what the games ship."""
    policy = tomllib.loads((root / ".config/architecture.toml").read_text(encoding="utf-8"))
    errors = []
    profile_packages = sim2d_profile.profile_packages(policy["packages"])
    allowed = {"thrum-core", *profile_packages}
    for name, entry in profile_packages.items():
        errors += [f"{name}: {error}" for error in sim2d_profile.package_configuration_errors(entry, allowed)]
    metadata, channel = workspace_metadata(root)
    errors += check_packages(root, metadata, policy)
    errors += check_published_manifests(root, metadata, policy)
    errors += check_unused_direct_dependencies(metadata, policy)
    errors += check_manifest_inventory(root, metadata)
    return errors, metadata, channel


def only(paths):
    """The checks that need nothing but the named files, and the crate policy when one of them decides it.
    A path may be of a file the change deleted."""
    files = [path for path in paths if (ROOT / path).is_file()]
    markdown = [ROOT / path for path in files if path.endswith(".md")]
    errors, _ = check_links(ROOT, markdown, shape_rules.files_in(ROOT))
    errors += shape_rules.check_files(ROOT, paths)
    errors += check_skills(ROOT)
    errors += rust_compiler.disagreements(ROOT, files)
    errors += check_script_imports(ROOT, tracked_scripts())
    rust = [ROOT / path for path in files if path.endswith(".rs") and path.startswith(RUST_ROOTS)]
    errors += check_rust_layout(ROOT, rust)[0]
    if maturity_ledger.LEDGER in files:
        errors += maturity_ledger.check(ROOT)
    if any(path.endswith(("Cargo.toml", "Cargo.lock", "architecture.toml")) for path in files):
        errors += check_crate_policy(ROOT)[0]
    if any(path.endswith(dev_features.INPUTS) for path in files):
        errors += dev_features.check(ROOT, *workspace_metadata(ROOT))
    folders = {ROOT / path[:path.index("/tests/")] for path in paths if "/tests/" in path and path.endswith(".rs")}
    if folders:
        metadata, _ = workspace_metadata(ROOT)
        metadata["packages"] = [package for package in metadata["packages"]
                                if Path(package["manifest_path"]).parent in folders]
        errors += check_test_files_compiled(ROOT, metadata)
    return errors


def report(errors):
    if errors:
        print("\n".join(sorted(set(errors))), file=sys.stderr)
    return bool(errors)


def main():
    if sys.argv[1:2] == ["--only"]:
        paths = sys.argv[2:]
        if report(only(paths)):
            return 1
        print(f"Repository checks passed for {len(paths)} files.")
        return 0
    files = markdown_files(ROOT)
    errors, links = check_links(ROOT, files)
    errors += shape_rules.check(ROOT)
    errors += check_skills(ROOT)
    errors += rust_compiler.disagreements(ROOT, shape_rules.files_in(ROOT))
    errors += check_script_imports(ROOT, tracked_scripts())
    errors += check_engine_names(ROOT)
    layout_errors, notes = check_rust_layout(ROOT, rust_files(ROOT))
    errors += layout_errors
    for note in notes:
        print(f"note: {note}", file=sys.stderr)
    errors += maturity_ledger.check(ROOT)
    crate_errors, metadata, channel = check_crate_policy(ROOT)
    errors += crate_errors
    cli_profile = (ROOT / "tools/thrum-cli/support/portable-profile.toml").read_bytes()
    derive_profile = sim2d_profile.SDK_FINGERPRINT_PROFILE.read_bytes()
    if cli_profile != derive_profile or derive_profile != sim2d_profile.PROFILE.read_bytes():
        errors.append("the packaged portable profiles must match each other and the workspace profile")
    errors += check_shipping_runtime_closures(ROOT, channel)
    errors += check_sdk_headless_closure(ROOT, channel)
    errors += dev_features.check(ROOT, metadata, channel)
    long_tests = (ROOT / LONG_TESTS).read_text(encoding="utf-8")
    # These three guards inspect the same test and library roots. Share
    # their Rust module walks for this invocation only.
    modules_of = cache(module_files)
    errors += check_test_files_compiled(ROOT, metadata, modules_of)
    errors += check_long_tests(ROOT, metadata, long_tests, modules_of)
    errors += check_feature_tests(ROOT, metadata, long_tests, modules_of)
    if report(errors):
        return 1
    print(f"Repository checks passed: {len(files)} Markdown files, {links} local links, the maturity ledger's shape and crate policy.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
