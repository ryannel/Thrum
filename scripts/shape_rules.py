"""Count recurring code shapes and hold their first-parent historical low marks.

    python3 scripts/shape_rules.py check       every rule, over the repository
    python3 scripts/shape_rules.py tighten     record lower counts; it never grants a higher one
    python3 scripts/shape_rules.py inventory   print the counts
"""
import argparse
from collections import Counter
import io
import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib
import device_tests

from shape_matchers import (CODE, NEXTEST, RULES, SOURCE_SUFFIXES, dependency_sites, extra_test_binaries, game_names,
                            layering_sites, limit_exempt, line_of, mask, mixed_shader_operators, package_for,
                            read, rust_sites, test_edge_sites, test_flags, text_of, uncalled_scripts, unrun_benches)

BASELINE = ".config/shape-baseline.json"
PATTERNS = ".agents/skills/thrum-engineering/references/patterns.md"
ROOT = Path(__file__).resolve().parents[1]
# The one script that may wake the display or hold it awake, and what does so when it is started.
LEASES = "scripts/background_launch.py"
# Quoted in a list of arguments, or a shell's own command.
WAKES = re.compile(r"""["'](?:/usr/bin/)?caffeinate["']|^\s*(?:exec\s+)?(?:/usr/bin/)?caffeinate\s+-""", re.MULTILINE)


def git(root, *args):
    return subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True)


def owns_history(root):
    result = git(root, "rev-parse", "--show-toplevel")
    return result.returncode == 0 and Path(result.stdout.strip()).resolve() == root.resolve()


def files_in(root):
    if owns_history(root):
        result = git(root, "ls-files", "-co", "--exclude-standard", "-z")
        if result.returncode:
            raise ValueError(f"cannot inventory Git files: {result.stderr.strip()}")
        return sorted({p for p in result.stdout.split("\0") if p and (root / p).is_file()})
    return sorted(p.relative_to(root).as_posix() for p in root.rglob("*")
                  if p.is_file() and not {".git", "target", "tmp", "__pycache__"} & set(p.relative_to(root).parts))


def manifests_in(root, paths):
    """Each package's manifest, by its folder."""
    found = {}
    for path in paths:
        if path == "Cargo.toml" or path.endswith("/Cargo.toml"):
            manifest = tomllib.loads((root / path).read_text())
            if "package" in manifest:
                found[Path(path).parent] = manifest
    return found


def inventory(root, only=None):
    """The counts of every rule and their sites. `only` looks at those files alone, and leaves out the
    rules that need the whole repository."""
    paths = everything = files_in(root)
    manifests = manifests_in(root, paths)
    registry_path = root / ".config/architecture.toml"
    registry = tomllib.loads(registry_path.read_text()) if registry_path.exists() else {}
    workspace_path = root / "Cargo.toml"
    workspace = tomllib.loads(workspace_path.read_text()).get("workspace", {}).get("dependencies", {}) if workspace_path.exists() else {}
    game_name = game_names(root, registry, manifests)
    sites = {name: [] for name in RULES}
    refusals = []
    if only is None:
        sites["layering"] = list(layering_sites(root, paths))
        sites["script-caller"] = [(p, 1) for p in uncalled_scripts(root, paths)]
        sites["bench-runner"] = list(unrun_benches(root, paths, manifests))
        sites["test-binary"] = extra_test_binaries(root, paths, manifests)
        refusals += [(path, line, "test-flags", why) for path, line, why in test_flags(root, paths, manifests)]
    else:
        only = set(only)
        paths = [path for path in paths if path in only]
    if only is None or NEXTEST in only:
        sites["limit-exempt"], refused = limit_exempt(root, paths)
        refusals += [(path, line, "limit-exempt", why) for path, line, why in refused]
    changed = None if only is None or device_tests.INVENTORY in only else only
    refusals += [(path, line, device_tests.RULE, why)
                 for path, line, why in device_tests.guard(root, everything, manifests, changed)]
    for relative in paths:
        path = Path(relative)
        if not path.parts or path.parts[0] not in {"crates", "examples", "tools", "scripts"}:
            continue
        if path.parts[0] == "crates" and game_name is not None:
            source = read(root, relative) if path.suffix in SOURCE_SUFFIXES | {".toml", ".md", ".json"} else ""
            last = 0
            for match in game_name(source):
                line = line_of(source, match.start())
                if line != last:
                    sites["game-names"].append((relative, line))
                    refusals.append((relative, line, "game-names", f"game name {match[0]!r}"))
                last = line
        if path.suffix == ".rs":
            package = package_for(path, manifests)
            text = text_of(root / path)
            # Matchers resolve relative includes from the repository root.
            for rule, offset in rust_sites(root, relative, text, package, manifests.get(package), registry):
                sites[rule].append((relative, text.count("\n", 0, offset) + 1))
        if any(CODE.search(part) for part in path.parts):
            sites["history-names"].append((relative, 1))
        if path.parts[0] == "scripts" and path.suffix != ".md" and not path.stem.startswith("test_") and relative != LEASES:
            sites["display-wake"] += [(relative, line_of(source, match.start()))
                                      for source in [read(root, relative)]
                                      for match in WAKES.finditer(source)]
        if path.suffix in {".rs", ".py", ".mjs", ".js", ".sh", ".ps1", ".toml", ".html", ".wgsl", ".metal",
                           ".swift", ".c", ".h", ".cpp", ".mm", ".ts", ".tsx", ".jsx", ".kt"}:
            if path.suffix != ".rs":
                text = (root / path).read_text()
            if path.suffix == ".wgsl":
                sites["shader-brackets"] += [(relative, line_of(text, at)) for at in mixed_shader_operators(text)]
            content = mask(text) if path.suffix == ".rs" else text
            for match in re.finditer(r'["\x27]([A-Z][A-Z0-9_]*)["\x27]', content):
                if "_" in match.group(1) and CODE.search(match.group(1)):
                    sites["history-names"].append((relative, text.count("\n", 0, match.start()) + 1))
        if path.name == "Cargo.toml":
            manifest = manifests.get(path.parent, {})
            text = (root / path).read_text()
            for alias in test_edge_sites(manifest, workspace, registry):
                match = re.search(r'(?m)^\s*' + re.escape(alias) + r'\s*=', text)
                sites["test-crate-edges"].append((relative, text.count("\n", 0, match.start()) + 1 if match else 1))
            fields = [(key, manifest.get("package", {}).get(key, "")) for key in ("name", "description")]
            fields.append(("name", manifest.get("lib", {}).get("name", "")))
            for kind in ("bin", "test", "bench", "example"):
                fields.extend(("name", target.get("name", "")) for target in manifest.get(kind, []))
            for key, value in fields:
                if isinstance(value, str) and CODE.search(value):
                    offset = text.find(value)
                    if offset < 0:
                        match = re.search(r'(?m)^\s*' + key + r'\s*=', text)
                        offset = match.start() if match else 0
                    sites["history-names"].append((relative, text.count("\n", 0, offset) + 1))
            if path.parts[0] == "crates":
                for name, dependency in dependency_sites(manifest, path.parent):
                    if isinstance(dependency, dict) and dependency.get("workspace"):
                        dependency = workspace.get(name, {})
                        base = Path(".")
                    else:
                        base = path.parent
                    if isinstance(dependency, dict) and "path" in dependency:
                        destination = (root / base / dependency["path"]).resolve()
                        if destination.is_relative_to(root / "examples"):
                            match = re.search(r'(?m)^\s*' + re.escape(name) + r'\s*=', text)
                            sites["package-reach"].append((relative, text.count("\n", 0, match.start()) + 1 if match else 1))
    counts = {rule: {"version": RULES[rule][0], "files": dict(sorted(Counter(p for p, _ in sites[rule]).items()))}
              for rule in RULES}
    # Refusals ride beside the sites: no count records them, and check() fails on any.
    sites["refused"] = refusals
    return {"schema": 1, "rules": counts}, sites


def baseline_blobs(root, revisions):
    """Read the first-parent baselines in one Git process, in log order.

    A commit may have deleted the file. Keep looking back through the
    deletion, rejecting malformed or incomplete replies.
    """
    refs = [f"{revision}:{BASELINE}" for revision in revisions]
    result = subprocess.run(["git", "-C", str(root), "cat-file", "--batch"],
                            input="".join(f"{ref}\n" for ref in refs).encode(),
                            capture_output=True, check=True)
    stream = io.BytesIO(result.stdout)
    for revision, ref in zip(revisions, refs):
        header = stream.readline()
        if header == f"{ref} missing\n".encode():
            continue
        _, kind, size = header.split()
        if kind != b"blob":
            raise ValueError(f"{ref}: expected a baseline file")
        data = stream.read(int(size))
        if stream.read(1) != b"\n":
            raise ValueError(f"{ref}: incomplete Git response")
        yield revision, json.loads(data)


def history_errors(root, baseline, sites=None):
    if not owns_history(root):
        return [], "shape_rules: no Git history; tree counts only"
    # Reject shallow history rather than silently lose a rule's accepted low mark.
    if git(root, "rev-parse", "--is-shallow-repository").stdout.strip() == "true":
        return ["shape_rules: fetch full history before checking the ratchet"], ""
    revisions = git(root, "log", "--first-parent", "--format=%H", "HEAD", "--", BASELINE)
    if revisions.returncode:
        return [], "shape_rules: no committed baseline yet; registering rules"
    lows = {}
    for revision, past in baseline_blobs(root, revisions.stdout.splitlines()):
        for rule, entry in past["rules"].items():
            key = rule, entry["version"]
            total = sum(entry["files"].values())
            if key not in lows or total <= lows[key][0]:
                lows[key] = (total, entry["files"], revision)
    errors = []
    for rule, entry in baseline["rules"].items():
        low = lows.get((rule, entry["version"]))
        total = sum(entry["files"].values())
        if low and total > low[0]:
            errors.append(f"{rule}: total {total} exceeds historical low {low[0]} at {low[2]}")
            for path, count in entry["files"].items():
                if count > low[1].get(path, 0):
                    lines = [line for file, line in (sites or {}).get(rule, []) if file == path] or [1]
                    for line in added_lines(root, low[2], path, lines):
                        errors.append(f"{path}:{line}: {rule}: {count} above historical file count {low[1].get(path, 0)}; {guidance(rule)}")
    return errors, ""


def added_lines(root, revision, path, lines):
    """The site lines whose text the file did not hold at `revision`, so a refusal names what was added.

    Falls back to every site line when none is new by its text, such as a copy of an existing line.
    """
    shown = git(root, "show", f"{revision}:{path}")
    if shown.returncode:
        return lines
    before = {line.strip() for line in shown.stdout.splitlines()}
    try:
        text = (root / path).read_text(errors="ignore").splitlines()
    except OSError:
        return lines
    added = [line for line in lines if 0 < line <= len(text) and text[line - 1].strip() not in before]
    return added or lines


def guidance(rule):
    _, section, remedy = RULES[rule]
    return f"{remedy}; read {PATTERNS}#{section}"


def external_boundary(game, engine):
    """Apply package reach and test-edge rules to a detached external consumer.

    Paths between packages of the game are allowed. Paths leaving the game
    may target registered engine crates. Includes and module paths stay
    within their own game package.
    """
    registry = tomllib.loads((engine / ".config/architecture.toml").read_text())
    # An external consumer cannot be the engine's registered proving ground,
    # even if the game's package has the same name as that in-tree package.
    registry = dict(registry, boundaries={})
    manifests = {p.parent: tomllib.loads(p.read_text()) for p in game.rglob("Cargo.toml")}
    workspace_folder = game
    workspace_manifest = manifests.get(game, {})
    if "workspace" not in workspace_manifest and (game.parent / "Cargo.toml").is_file():
        workspace_folder = game.parent
        workspace_manifest = tomllib.loads((workspace_folder / "Cargo.toml").read_text())
    workspace = workspace_manifest.get("workspace", {}).get("dependencies", {})
    registered = {(engine / entry["manifest"]).resolve().parent
                  for entry in registry.get("packages", {}).values()}
    errors = []
    game_root = game.resolve()
    local_packages = {folder.resolve() for folder, manifest in manifests.items() if "package" in manifest}
    for folder, manifest in manifests.items():
        targets = [manifest.get("lib", {})]
        for kind in ("bin", "test", "bench", "example"):
            targets.extend(manifest.get(kind, []))
        build = manifest.get("package", {}).get("build")
        if isinstance(build, str):
            targets.append({"path": build})
        for target in targets:
            if "path" in target and not (folder / target["path"]).resolve().is_relative_to(game):
                errors.append(f"{folder.relative_to(game)}/Cargo.toml: package-reach: target source leaves game")
        for alias, dependency in dependency_sites(manifest, folder):
            base = folder
            if isinstance(dependency, dict) and dependency.get("workspace"):
                if alias not in workspace:
                    errors.append(f"{folder.relative_to(game)}/Cargo.toml: package-reach: unresolved workspace dependency {alias}")
                    continue
                dependency, base = workspace[alias], workspace_folder
            if isinstance(dependency, dict) and "path" in dependency:
                destination = (base / dependency["path"]).resolve()
                if destination.is_relative_to(game_root) and destination in local_packages:
                    continue
                if destination not in registered or not destination.is_relative_to((engine / "crates").resolve()):
                    errors.append(f"{folder.relative_to(game)}/Cargo.toml: package-reach: {alias} must name an engine crates package")
        for alias in test_edge_sites(manifest, workspace, registry):
            errors.append(f"{folder.relative_to(game)}/Cargo.toml: test-crate-edges: {alias}: {guidance('test-crate-edges')}")
    packages = {folder.relative_to(game): manifest for folder, manifest in manifests.items() if "package" in manifest}
    for path in game.rglob("*.rs"):
        relative = path.relative_to(game)
        package = package_for(relative, packages)
        for rule, offset in rust_sites(game, relative.as_posix(), path.read_text(), package, packages.get(package), registry):
            if rule == "package-reach":
                errors.append(f"{relative}:{path.read_text().count(chr(10), 0, offset) + 1}: {rule}: {guidance(rule)}")
    return errors


def save_baseline(path, value):
    # One file entry per line, sorted by path, for independent builders' edits.
    lines = ['{', '  "schema": 1,', '  "rules": {']
    for index, (rule, entry) in enumerate(sorted(value["rules"].items())):
        lines.extend([f'    "{rule}": {{', f'      "version": {entry["version"]},', '      "files": {'])
        for number, (name, count) in enumerate(sorted(entry["files"].items())):
            lines.append(f'        {json.dumps(name)}: {count}' + ("," if number + 1 < len(entry["files"]) else ""))
        lines.extend(['      }', '    }' + ("," if index + 1 < len(value["rules"]) else "")])
    lines.extend(['  }', '}'])
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines) + "\n")


def check_files(root, files):
    """The faults in `files` alone: a refusal, or a rule with more sites in a file than its baseline."""
    current, sites = inventory(root, files)
    baseline = json.loads((root / BASELINE).read_text())["rules"]
    errors = [f"{path}:{line}: {rule}: {why}; {guidance(rule)}" for path, line, rule, why in sites["refused"]]
    for rule, entry in current["rules"].items():
        allowed = baseline.get(rule, {}).get("files", {})
        for path, count in entry["files"].items():
            if count > allowed.get(path, 0):
                errors += [f"{path}:{line}: {rule}: {guidance(rule)}" for file, line in sites[rule] if file == path]
    return sorted(set(errors))


def check(root, rule=None, tighten=False):
    current, sites = inventory(root)
    # What a rule refuses outright, whatever the counts: a site it cannot count, or one outside its list.
    refused = [f"{relative}:{line}: {name}: {why}; {guidance(name)}"
               for relative, line, name, why in sites["refused"] if rule in (None, name)]
    path = root / BASELINE
    if not path.exists() and not tighten:
        return sorted(set(refused)) + [f"{BASELINE}: missing; initialise with shape_rules.py tighten"]
    errors, note = history_errors(root, current, sites)
    if note:
        print(note)
    # Refusals are reported beside every count error, and tighten records nothing while any stands.
    if tighten:
        errors += refused
        if not errors:
            save_baseline(path, current)
        return sorted(set(errors))
    expected = json.loads(path.read_text())
    if expected.get("schema") != 1 or expected.get("rules", {}).keys() != RULES.keys():
        return sorted(set(errors + refused)) + [f"{BASELINE}: rule registry/schema mismatch; run shape_rules.py tighten"]
    # A file the history check already refused is named once, by the lines it added.
    named = {(error.split(":", 1)[0], error.split(": ", 2)[1]) for error in errors if "above historical file count" in error}
    for name in ([rule] if rule else RULES):
        entry = expected["rules"][name]
        actual = current["rules"][name]
        if entry != actual:
            errors.append(f"{BASELINE}: {name}: counts/version differ; remove new violations or run shape_rules.py tighten after removing old ones")
            for relative, line in sites[name]:
                if (relative, name) in named:
                    continue
                if actual["files"][relative] > entry["files"].get(relative, 0):
                    errors.append(f"{relative}:{line}: {name}: {guidance(name)}")
    # Check the reviewed baseline too, so stale or inflated allowances are refused.
    if expected != current:
        extra, _ = history_errors(root, expected, sites)
        errors.extend(extra)
    return sorted(set(errors + refused))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["check", "tighten", "inventory"])
    parser.add_argument("--rule", choices=sorted(RULES))
    args = parser.parse_args()
    # Match include paths relative to ROOT, independent of the invoking directory.
    import os
    os.chdir(ROOT)
    if args.command == "inventory":
        print(json.dumps(inventory(ROOT)[0], indent=2))
        return 0
    errors = check(ROOT, args.rule, args.command == "tighten")
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"shape_rules: {args.command} passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
