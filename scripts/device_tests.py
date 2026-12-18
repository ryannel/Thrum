"""Workspace test inventory, independent of touched packages and test-name conventions.

`discover OUT` lists the real harnesses without running tests. `verify OUT`
compares a collection against the checked-in classifications. The merge's
shape guard uses a cheaper source cross-check and the same classification.
"""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
import tomllib

from shape_matchers import mask, main_tier_lines, test_targets

ROOT = Path(__file__).resolve().parents[1]
INVENTORY = ".config/device-tests.tsv"
PATHS = ".config/device-test-paths.tsv"
CUTS = ".config/device-test-cuts.tsv"
RULE = "device-tests"
DRAW_BINARY = "v1-game::cooked_assets_gpu"
DRAW_TESTS = ".config/draw-probe-tests.txt"
OTHER_TARGET = "target:"


def draw_tests(root):
    path = root / DRAW_TESTS
    if not path.is_file():
        return set()
    names = [name for row in path.read_text().splitlines() if (name := row.split("#", 1)[0].strip())]
    if not names or len(set(names)) != len(names):
        raise ValueError(f"{DRAW_TESTS}: expected a nonempty list of distinct cases")
    return set(names)


# The project's spelled-out test attributes. This is a lint, not Rust
# expansion or cfg evaluation. Discover/verify reconciles expanded harnesses.
ATTR_CONTENT = r"[^\[\]]*"
ATTR = r"#\s*\[(" + ATTR_CONTENT + r")\]\s*"
GPU_MACRO = r"(?:\bthrum_test_support::)?\bmacos_gpu_test!\s*\{\s*"
# A bare function without attributes cannot be a test. Start only at
# an attribute or the explicit device macro.
ITEM = re.compile(r"(" + GPU_MACRO + r"|(?=#))((?:#\s*\[" + ATTR_CONTENT
                  + r"\]\s*)*)(?:pub(?:\s*\([^)]*\))?\s+)?(?:async\s+)?\bfn\s+(\w+)\s*\(")
TEST = re.compile(r"(?:\w+::)*(?:test|wasm_bindgen_test)(?:\s*\(.*\))?", re.S)
LONG = re.compile(r'#\s*\[\s*ignore\s*=\s*"long:')


def is_test_attribute(attribute):
    attribute = attribute.strip()
    if TEST.fullmatch(attribute):
        return True
    conditional = re.fullmatch(r"cfg_attr\s*\((.*)\)", attribute, re.S)
    if conditional is None:
        return False
    # In cfg_attr, only the comma-separated attributes after the condition
    # can declare a test. In cfg(any(feature = "...", test)), test is a predicate.
    fields, start, depth = [], 0, 0
    body = conditional[1]
    for index, character in enumerate(body):
        if character == "(":
            depth += 1
        elif character == ")":
            depth -= 1
        elif character == "," and depth == 0:
            fields.append(body[start:index])
            start = index + 1
    fields.append(body[start:])
    return any(map(is_test_attribute, fields[1:]))


def declarations(root, paths):
    """Test anchors indexed by (source path, function), with line and ignore kind."""
    found = {}
    for path in paths:
        if not path.endswith(".rs") or not path.startswith(("crates/", "examples/", "tools/")):
            continue
        source = (root / path).read_text()
        if "test" not in source or ("#[" not in source and "macos_gpu_test!" not in source):
            continue
        code = mask(source, strings=True)
        for match in ITEM.finditer(code):
            gpu_macro, attrs, name = match.groups()
            if not gpu_macro and not any(map(is_test_attribute, re.findall(ATTR, attrs))):
                continue
            key = path, name
            line = source.count("\n", 0, match.start(3)) + 1
            ignored = any(re.match(r"\s*ignore\b", attr) for attr in re.findall(ATTR, attrs))
            kind = "long" if LONG.search(source[match.start():match.start(3)]) else "ignored" if ignored else ""
            if key in found:
                raise ValueError(f"{path}:{line}: duplicate test anchor {name}")
            found[key] = line, kind
    return found


def configurations(root):
    """Build configurations and their selections, from the runner's main-tier list."""
    configs = {
        "workspace": (["--workspace"], None, None),
        "draw-probe": (["-p", "v1-game", "--features", "draw-probe", "--test",
                        "cooked_assets_gpu"], None, draw_tests(root)),
    }
    for _, (package, kind, *rest) in main_tier_lines(root, [".config/long-tests.txt"]):
        args = ["-p", package]
        names = None
        ignored = None
        if kind.startswith("features="):
            features = kind.split("=", 1)[1]
            name = f"feature:{package}:{features}"
            args += ["--features", features]
            if not rest:
                args += ["--tests"]
            for target in rest:
                args += ["--lib"] if target == "lib" else ["--test", target]
        elif kind == "not-run":
            target, feature_arg, _ = rest
            features = feature_arg.split("=", 1)[1]
            name = f"manual:{package}:{features}:{target}"
            args += ["--features", features, "--test", target]
        else:
            profile, = rest
            name = f"long:{package}:{kind}:{profile}"
            args += ["--test", kind]
            if profile == "release":
                args += ["--release"]
            ignored = True
        if name in configs:
            raise ValueError(f"duplicate test inventory configuration {name}")
        configs[name] = args, ignored, names
    return configs


def rows(root, path, size):
    for line, text in enumerate((root / path).read_text().splitlines(), 1):
        if not text or text.startswith("#"):
            continue
        fields = text.split("\t")
        if len(fields) != size or any(not field or field != field.strip() for field in fields):
            raise ValueError(f"{path}:{line}: expected {size} tab-separated fields")
        yield line, fields


def load(root):
    """Map (configuration, target, case) to (device required, anchor, row)."""
    entries = {}
    for line, (binary, case, requirement, variants, source) in rows(root, INVENTORY, 5):
        if requirement not in {"cpu", "device"} or not re.fullmatch(r"[\w:/-]+", binary):
            raise ValueError(f"{INVENTORY}:{line}: invalid binary or requirement")
        for variant in variants.split(", "):
            key = variant, binary, case
            if key in entries:
                raise ValueError(f"{INVENTORY}:{line}: ambiguous classification for {' '.join(key)}")
            entries[key] = requirement == "device", (source, case.rsplit("::", 1)[-1]), line
    return entries


def sdk_fixtures(root):
    """The CPU cases for which Nextest runs a separate SDK build.

    Understand the SDK's package-and-test filters, including a union of
    tests. An unfamiliar filter only costs time: keep it in both tiers.
    """
    profiles = tomllib.loads((root / ".config/nextest.toml").read_text())["profile"]
    cases = select(load(root), "workspace", device=False)
    fixtures = set()
    for block in profiles["default"].get("scripts", []):
        if block.get("setup") not in ("sdk-dev-fixtures", "sdk-match-dev-fixture"):
            continue
        expression = block.get("filter", "")
        match = re.fullmatch(r"package\(([\w-]+)\)\s*&\s*(.+)", expression)
        tests = match[2] if match else ""
        if tests.startswith("(") and tests.endswith(")"):
            tests = tests[1:-1]
        term = r"test\(/([^/]+)/\)"
        if not match or not re.fullmatch(rf"{term}(?:\s*\|\s*{term})*", tests):
            print(f"Keeping unfamiliar SDK setup in merge: {expression}", file=sys.stderr)
            continue
        try:
            patterns = [re.compile(pattern) for pattern in re.findall(term, tests)]
        except re.error:
            print(f"Keeping unfamiliar SDK regex in merge: {expression}", file=sys.stderr)
            continue
        for binary, case in cases:
            if binary.partition("::")[0] == match[1] and any(p.search(case) for p in patterns):
                fixtures.add(f"{binary} {case}")
    return sorted(fixtures)


def compare(entries, suites):
    """Check both directions before a consumer selects any cases."""
    expected = {key for key in entries if not key[0].startswith(OTHER_TARGET)}
    return ([f"missing classification: {' '.join(key)}" for key in sorted(suites - expected)]
            + [f"stale classification: {' '.join(key)}" for key in sorted(expected - suites)])


def select(entries, variant, *, device):
    return {key[1:] for key, entry in entries.items() if key[0] == variant and entry[0] == device}


def cuts(root, paths, entries):
    """The case cuts, as {(binary, case): record}, and the refusals of their records.

    A record is the rows of the cut list that share a binary and a cut case. Its cases count
    as the one device case they replaced; a refused record counts each case.
    """
    if CUTS not in paths:
        return {}, []
    records, errors = {}, []
    for line, (binary, cut, item, case) in rows(root, CUTS, 4):
        record = records.setdefault((binary, cut), {"item": item, "line": line, "cases": []})
        if record["item"] != item:
            errors.append((CUTS, line, f"cut of {binary} {cut} names two items"))
        record["cases"].append((case, line))
    device = {key[1:] for key, entry in entries.items() if entry[0]}
    long = {key[1:] for key, entry in entries.items() if entry[0] and key[0].startswith("long:")}
    registered = {key[1:] for key in entries}
    plans = {}
    seen, counted = {}, {}
    for (binary, cut), record in records.items():
        line, label = record["line"], f"cut of {binary} {cut}"
        refused = []
        names = [case for case, _ in record["cases"]]
        if len(set(names)) < 2:
            refused.append(f"{label} lists fewer than two cases")
        if (binary, cut) in registered:
            refused.append(f"{label}: the cut case is still registered in {binary}")
        for case, case_line in record["cases"]:
            if (binary, case) not in device:
                refused.append(f"{label}: {case} is not a registered device case of {binary}")
            elif (binary, case) not in long:
                refused.append(f"{label}: {case} is not a long test of a main-tier binary")
            other = seen.setdefault((binary, case), (binary, cut))
            if other != (binary, cut) or names.count(case) > 1:
                refused.append(f"{label}: {case} is in another record too")
        module, _, item_id = record["item"].partition("/")
        if module not in plans:
            done = root / "docs/plans" / module / "DONE.json"
            plans[module] = json.loads(done.read_text()) if module and done.is_file() else {}
        found = [item for work_package in plans[module].get("work_packages", [])
                 for item in work_package.get("items", []) if item.get("id") == item_id]
        if not item_id or not found:
            refused.append(f"{label}: item {record['item']} is in no done-when file under docs/plans")
        elif not any(item.get("ask") for item in found):
            refused.append(f"{label}: item {record['item']} has no ask")
        errors += [(CUTS, line, why) for why in dict.fromkeys(refused)]
        if not refused:
            counted.update({(binary, case): (binary, cut) for case in names})
    return counted, errors


def guard(root, paths, manifests):
    """Check the registry against source without compiling anything at merge."""
    if INVENTORY not in paths:
        if "ORCHESTRATE.md" in paths and ".config/architecture.toml" in paths:
            return [], [(INVENTORY, 1, "workspace test inventory is missing")]
        return [], []  # Detached shape fixtures need not be full workspaces.
    sites, errors = [], []
    try:
        sources = declarations(root, paths)
        configs = configurations(root)
        draw_cases = configs["draw-probe"][2]
        entries = load(root)
        cut_of, refused = cuts(root, paths, entries)
        errors += refused
        used, counted = set(), set()
        packages = {folder: manifest["package"]["name"] for folder, manifest in manifests.items()}
        targets = {f"{package}::{binary}" for package, binary, *_ in test_targets(root, paths, manifests)}
        for (variant, binary, case), (device, anchor, line) in entries.items():
            package = binary.split("::", 1)[0]
            base = variant.removeprefix("ignored:")
            folder = next((p for p in Path(anchor[0]).parents if p in packages), None)
            label = f"{variant} {binary} {case}"
            if anchor not in sources or folder is None or packages[folder] != package:
                errors.append((INVENTORY, line, f"stale test anchor for {label}: {anchor[0]}"))
                continue
            position, kind = sources[anchor]
            used.add(anchor)
            if not variant.startswith(OTHER_TARGET):
                if base not in configs:
                    errors.append((INVENTORY, line, f"unknown test configuration {variant}"))
                elif base == "draw-probe" and (binary != DRAW_BINARY or case not in draw_cases):
                    errors.append((INVENTORY, line, f"stale draw-probe case {label}"))
                elif base not in {"workspace", "draw-probe"}:
                    args, _, _ = configs[base]
                    selected = {f"{package}::{target}" for flag, target in zip(args, args[1:])
                                if flag == "--test"}
                    if "--lib" in args:
                        selected.add(package)
                    if package != args[1] or (selected and binary not in selected):
                        errors.append((INVENTORY, line, f"case is outside its configured target: {label}"))
                if "::" in binary and "/" not in binary and binary not in targets:
                    errors.append((INVENTORY, line, f"stale integration target for {label}"))
                if ((base.startswith("long:") and kind != "long")
                    or (not base.startswith("long:") and variant.startswith("ignored:") != bool(kind))):
                    errors.append((INVENTORY, line, f"ignore classification disagrees with source for {label}"))
            # The cases of a recorded cut count as the one device case they replaced.
            key = cut_of.get((binary, case), (binary, case))
            if device and key not in counted:
                sites.append((anchor[0], position))
                counted.add(key)
        if "v1-game" in packages.values():
            if not draw_cases:
                errors.append((DRAW_TESTS, 1, "draw-probe case list is missing"))
            for case in sorted(draw_cases):
                if ("draw-probe", DRAW_BINARY, case) not in entries:
                    errors.append((INVENTORY, 1, f"missing classification for draw-probe {case}"))
        # A long declaration must have a long destination even when also listed by the workspace.
        long_anchors = {anchor for key, (_, anchor, _) in entries.items() if key[0].startswith("long:")}
        for anchor, (line, kind) in sources.items():
            if anchor not in used:
                errors.append((anchor[0], line, f"missing classification for {anchor[1]}"))
            elif kind == "long" and anchor not in long_anchors:
                errors.append((anchor[0], line, f"missing long configuration for {anchor[1]}"))
        outputs = set()
        for line, (path, destination, note) in rows(root, PATHS, 3):
            if path not in paths or (path, destination) in outputs:
                errors.append((PATHS, line, f"missing or duplicate device path {path}"))
            outputs.add((path, destination))
        script_paths = {f"target:script/{Path(path).name}" for path, _ in outputs if path.startswith("scripts/")}
        for (variant, binary, case), (_, _, line) in entries.items():
            if variant.startswith("target:script/") and variant not in script_paths:
                errors.append((INVENTORY, line, f"{binary} {case} has no registered device script: {variant}"))
    except (OSError, ValueError) as error:
        errors.append((INVENTORY, 1, str(error)))
    return sites, errors


def nextest_cases(listing, variant, only_ignored, names):
    for binary, suite in listing["rust-suites"].items():
        if suite["status"] != "listed":
            raise ValueError(f"{variant}: suite {binary} was not listed ({suite['status']})")
        for case, detail in suite["testcases"].items():
            ignored = detail["ignored"]
            if (only_ignored and not ignored) or (names is not None and case not in names):
                continue
            label = f"ignored:{variant}" if ignored and not only_ignored else variant
            yield label, binary, case


def collect(output, only):
    """Save raw Nextest lists and commands, plus pinned revision and collection times."""
    output.mkdir(parents=True, exist_ok=True)
    main_tier_env = dict(os.environ, THRUM_REQUIRE_GPU="1", CARGO_INCREMENTAL="0",
                         CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS="true")
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    for variant, (args, ignored, names) in configurations(ROOT).items():
        if only and not any(variant.startswith(prefix) for prefix in only):
            continue
        # Hex encodes arbitrary feature/binary names without using them as paths.
        path = output / variant.encode().hex()
        command = ["cargo", "nextest", "list", "--locked", "--offline",
                   "--ignore-default-filter", "--message-format", "json", *args]
        path.with_suffix(".cases").unlink(missing_ok=True)
        started = time.monotonic()
        print(f"listing {variant} on {revision}", flush=True)
        with path.with_suffix(".json").open("w") as stream, path.with_suffix(".log").open("w") as log:
            env = main_tier_env if variant not in {"workspace", "draw-probe"} else None
            subprocess.run(command, cwd=ROOT, env=env, stdout=stream, stderr=log, check=True)
        elapsed = time.monotonic() - started
        cases = sorted(nextest_cases(json.loads(path.with_suffix(".json").read_text()), variant, ignored, names))
        path.with_suffix(".cases").write_text(json.dumps({
            "revision": revision, "variant": variant, "command": command, "wall_seconds": elapsed,
            "cases": cases,
        }, indent=2) + "\n")
        print(f"listed {len(cases)} cases in {elapsed:.2f} s", flush=True)


def collected(output):
    files = [json.loads(path.read_text()) for path in sorted(output.glob("*.cases"))]
    expected, actual = set(configurations(ROOT)), {file["variant"] for file in files}
    if expected != actual or len(files) != len(expected):
        raise ValueError(f"incomplete collection: missing {sorted(expected - actual)}, extra {sorted(actual - expected)}")
    if len({file["revision"] for file in files}) != 1:
        raise ValueError("device test evidence mixes revisions")
    cases = [tuple(key) for file in files for key in file["cases"]]
    if len(cases) != len(set(cases)):
        raise ValueError("ambiguous device test evidence: duplicate harness case")
    return set(cases)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["discover", "verify", "sdk-fixtures"])
    parser.add_argument("output", type=Path, nargs="?")
    parser.add_argument("--only", action="append", default=[], help="configuration prefix (discover only)")
    args = parser.parse_args()
    if args.command == "sdk-fixtures":
        print(json.dumps(sdk_fixtures(ROOT)))
        return 0
    if not args.output:
        parser.error("discover and verify require an output path")
    if args.command == "discover":
        collect(args.output.resolve(), args.only)
        return 0
    if args.only:
        parser.error("--only is for discover")
    suites = collected(args.output)
    entries = load(ROOT)
    errors = compare(entries, suites)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    counts = Counter((variant, entries[variant, binary, case][0]) for variant, binary, case in suites)
    for variant in sorted({key[0] for key in counts}):
        print(f"{variant}: {counts[variant, False]} CPU, {counts[variant, True]} device")
    print(f"{len(suites)} case/configuration entries; "
          f"{len({(binary, case) for (_, binary, case), (device, _, _) in entries.items() if device})} distinct device cases")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"device_tests: {error}", file=sys.stderr)
        sys.exit(1)
