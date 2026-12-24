#!/usr/bin/env python3
"""Enforce the deterministic rule-package boundary and exercise refusal controls."""
import argparse
from itertools import product
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import tomllib
from sdk_release_name import sdk_package_name
from rust_compiler import CHANNEL

ROOT = Path(__file__).resolve().parents[1]
PROFILE = ROOT / ".config/sim2d-profile/clippy.toml"
SDK_FINGERPRINT_PROFILE = ROOT / "crates/thrum-derive/support/portable-profile.toml"
SDK_FINGERPRINT_LINTS = ["float_arithmetic", "disallowed_methods", "disallowed_types", "disallowed_macros", "unsafe_code"]
PROFILE_LINT_FLAGS = ["-F", "unsafe_code", *[
    flag for lint in SDK_FINGERPRINT_LINTS if lint != "unsafe_code" for flag in ["-F", f"clippy::{lint}"]
]]
TARGETS = ("native", "wasm32-unknown-unknown", "aarch64-apple-ios-sim")
PROFILES = ("dev", "release")
# The builds a source can choose between, written as `cfg` writes them.
BUILD_CONDITION = re.compile(r'\btarget_\w+\s*=\s*"\w*"|\b(?:debug_assertions|overflow_checks|unix|windows)\b')


def packages(root=ROOT):
    return tomllib.loads((root / ".config/architecture.toml").read_text())["packages"]


def profile_packages(registry):
    return {name: entry for name, entry in registry.items()
            if entry.get("rule_package") or entry.get("profile_base")}


def package_configuration_errors(entry, allowed):
    manifest = ROOT / entry["manifest"]
    module = entry.get("rules_module", False)
    return configuration_errors(
        manifest.parent, tomllib.loads(manifest.read_text()),
        {sdk_package_name()} if module else allowed, module,
        entry["profile_exemptions"] if entry.get("profile_base") else None)


SDK_RULE_PARAMETER_LINT = re.compile(
    r'#\s*\[\s*expect\s*\(\s*clippy\s*::\s*needless_pass_by_value\s*,'
    r'\s*reason\s*=\s*"(?:[^"\\]|\\.)*"\s*\)\s*\]'
)


def configuration_errors(directory, manifest, allowed, sdk_module=False, exemptions=None):
    exemptions = exemptions or {}
    errors = []
    config = directory / "clippy.toml"
    if not config.exists() or config.read_bytes() != PROFILE.read_bytes():
        errors.append("missing profile configuration: clippy.toml must match .config/sim2d-profile/clippy.toml")
    paths = directory.rglob("*.rs")
    if sdk_module:
        paths = (path for path in paths if path.name == "rules.rs"
                 or "rules" in path.relative_to(directory).parts[:-1])
    for path in paths:
        source = path.read_text()
        if sdk_module:
            source = SDK_RULE_PARAMETER_LINT.sub("", source)
        # Refuse suppression even through cfg_attr, and compiler/environment macros.
        if re.search(r"#\s*!?\s*\[[^\]]*\b(?:allow|expect)\s*\(", source):
            errors.append(f"suppressed lint: {path.name}")
        if path.relative_to(directory).as_posix() == exemptions.get("environment_source"):
            declaration = exemptions["environment_declaration"]
            if source.splitlines().count(declaration) == 1:
                # Admit the one registered declaration, leaving every other macro visible.
                source = re.sub(rf"^{re.escape(declaration)}$", "", source, count=1, flags=re.MULTILINE)
        if re.search(r"\b(?:env|option_env|include)\s*!", source):
            errors.append(f"environment read or outside source: {path.name}")
        if re.search(r"#\s*\[\s*path\s*=", source):
            errors.append(f"outside source: {path.name}")
    build = manifest.get("package", {}).get("build")
    default_build = (directory / "build.rs").exists()
    if (build or default_build) and (build or "build.rs") != exemptions.get("build_script"):
        errors.append("outside dependency: rule packages cannot execute build scripts")
    if manifest.get("lib", {}).get("proc-macro"):
        errors.append("outside dependency: rule packages cannot be proc macros")
    if manifest.get("features") and not sdk_module:
        errors.append("outside dependency: rule packages cannot alter dependency features")
    scopes = [manifest, *manifest.get("target", {}).values()]
    for scope in scopes:
        for kind in ["dependencies", "dev-dependencies", "build-dependencies"]:
            for alias, spec in scope.get(kind, {}).items():
                name = spec.get("package", alias) if isinstance(spec, dict) else alias
                exempt_dependency = scope is manifest and name == alias and (
                    (kind == "build-dependencies" and name == exemptions.get("build_dependency"))
                    or (kind == "dev-dependencies" and name == exemptions.get("dev_dependency"))
                )
                if name not in allowed and not exempt_dependency:
                    errors.append(f"outside dependency: {name}")
                if isinstance(spec, dict) and spec.get("features"):
                    errors.append(f"outside dependency: {name} feature selection is not in the profile")
    return errors


def clippy(manifest, target, profile, build_directory=None, *, members=()):
    rustc = Path(subprocess.check_output(
        ["rustup", "which", "--toolchain", CHANNEL, "rustc"], text=True).strip())
    # Match ./dev when a standalone compiler or Clippy is ahead of the rustup shims.
    environment = dict(os.environ, RUSTC=str(rustc), RUSTC_WRAPPER="",
                       PATH=os.pathsep.join([str(rustc.parent), os.environ["PATH"]]),
                       CLIPPY_CONF_DIR=str(manifest.parent))
    if build_directory is not None:
        environment["CARGO_TARGET_DIR"] = str(build_directory)
    triple = "host-tuple" if target == "native" else target
    selection = ["--manifest-path", str(manifest)]
    if members:
        selection = ["--locked", *(arg for member in members for arg in ("-p", member))]
    result = subprocess.run(["rustup", "run", CHANNEL, "cargo", "clippy", "--offline",
                             *selection, "--target", triple, "--profile", profile,
                             "--all-targets", "--no-deps", "--",
                             *PROFILE_LINT_FLAGS],
                            cwd=ROOT, env=environment, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return result.returncode, result.stdout


def validated():
    """The registered packages under the profile, each with a configuration that keeps to it."""
    registry = packages()
    if not any(entry.get("rule_package") for entry in registry.values()):
        raise RuntimeError("no registered rule packages")
    checked = profile_packages(registry)
    allowed = {"thrum-core", *checked}
    for name, entry in checked.items():
        errors = package_configuration_errors(entry, allowed)
        if errors:
            raise RuntimeError(f"{name}: " + "; ".join(errors))
    return checked


def builds_that_differ(directory):
    """This Mac's build, and those the package's own source can tell from it: the lints read the same code in the rest."""
    asked = set()
    for path in directory.rglob("*.rs"):
        for line in path.read_text().splitlines():
            if re.search(r"\bcfg(?:_attr)?\b", line):
                asked.update(re.sub(r"\s", "", condition) for condition in BUILD_CONDITION.findall(line))
    if not asked:
        return [("native", "dev")]
    if asked == {'target_arch="wasm32"'}:
        return [("native", "dev"), ("wasm32-unknown-unknown", "dev")]
    return list(product(TARGETS, PROFILES))


def check_merge():
    """The profile's lints as a landing runs them. `check` tries every build of every package, and builds each game to
    compare the rules it declares with the ones that were linted."""
    from game_rules import lint_module
    checked = validated()
    groups, results = {}, []
    for name, entry in checked.items():
        directory = (ROOT / entry["manifest"]).parent
        if entry.get("rules_module"):  # Its source may hold no condition at all.
            lint_module(directory)
            # `check` asks this function for the rules the game declares.
            if not any("pub fn game() -> Game" in path.read_text() for path in directory.glob("src/*.rs")):
                raise RuntimeError(f"{name}: a game's crate needs `pub fn game() -> Game`")
            results.append({"package": name, "target": "native", "profile": "dev", "result": "pass"})
            continue
        for build in builds_that_differ(directory):
            groups.setdefault(build, []).append(name)
    for (target, profile), members in groups.items():
        code, output = clippy(ROOT / checked[members[0]]["manifest"], target, profile, members=members)
        if code:
            raise RuntimeError(f"{', '.join(members)} [{target}, {profile}]: profile Clippy failed\n{output}")
        results += [{"package": name, "target": target, "profile": profile, "result": "pass"} for name in members]
    return results


def check():
    checked = validated()
    # Ordinary rules have no features, no feature selection and identical
    # clippy.toml files, so they share an invocation. A profile base has explicit
    # build and dev dependencies that change the resolved graph. Keep it separate,
    # as well as each SDK rules module.
    members = [name for name, entry in checked.items()
               if not entry.get("rules_module") and not entry.get("profile_base")]
    results = []
    for name, entry in checked.items():
        manifest = ROOT / entry["manifest"]
        if entry.get("rules_module"):
            from game_rules import check as check_game_rules
            outcomes = []
            check_game_rules(manifest.parent, outcomes=outcomes)
            results.extend({"package": name, **row} for row in outcomes)
            continue
        if name in members and name != members[0]:
            continue
        group = members if name in members else [name]
        for target, profile in product(TARGETS, PROFILES):
            code, output = clippy(manifest, target, profile, members=group if len(group) > 1 else ())
            if code:
                raise RuntimeError(f"{', '.join(group)} [{target}, {profile}]: profile Clippy failed\n{output}")
            for member in group:
                results.append({"package": member, "target": target, "profile": profile,
                                "result": "pass", "output": output if member == name else f"shared with {name}"})
    return results


def controls():
    """Each control has its own source, Clippy configuration and Cargo target name."""
    fixtures = tomllib.loads((ROOT / ".config/sim2d-profile/fixtures.toml").read_text())
    parent = ROOT / "tmp/sim2d"
    parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="profile-controls-", dir=parent) as scratch:
        return control_rows(fixtures, Path(scratch))


def control_rows(fixtures, scratch):
    # Reuse thrum-core once per target and profile. Distinct library names
    # force Clippy to check each source even under an identical package name.
    builds_dir = scratch / "target"
    cases = {"passing": {"source": fixtures["baseline"]}, **fixtures["cases"]}
    rows = []
    for index, (name, case) in enumerate(cases.items()):
        directory = scratch / "cases" / name
        (directory / "src").mkdir(parents=True, exist_ok=True)
        manifest = ('[workspace]\n[package]\nname = "profile-control"\nversion = "0.0.0"\nedition = "2024"\n'
                    f'[lib]\nname = "profile_control_{index}"\n'
                    '[dependencies]\nthrum-core = { path = "' + str(ROOT / "crates/thrum-core") + '" }\n')
        if name == "dependency":
            manifest += 'thrum-network = { path = "' + str(ROOT / "crates/thrum-network") + '" }\n'
        path = directory / "Cargo.toml"
        path.write_text(manifest)
        (directory / "src/lib.rs").write_text(case["source"])
        config = directory / "clippy.toml"
        config.write_bytes(PROFILE.read_bytes())
        if name == "configuration":
            config.unlink()
        errors = configuration_errors(directory, tomllib.loads(manifest), {"thrum-core", "thrum-sim2d"})
        refusal_target = case.get("target", "native")
        refusal_profile = case.get("profile")
        if refusal_target not in TARGETS or refusal_profile not in (*PROFILES, None):
            raise RuntimeError(f"{name}: fixture requires an unchecked target or profile")
        builds = product(TARGETS, PROFILES) if name == "passing" or "target" in case else [("native", "dev")]
        for target, profile in builds:
            code, output = (1, "\n".join(errors)) if errors else clippy(path, target, profile, builds_dir)
            should_refuse = target == refusal_target and refusal_profile in (None, profile)
            expected = case.get("diagnostic") if should_refuse else None
            label = f"{name} [{target}, {profile}]"
            if expected is None:
                if code:
                    raise RuntimeError(f"{label}: passing fixture refused:\n{output}")
            elif not code or expected not in output:
                raise RuntimeError(f"{label}: expected refusal naming {expected!r}, got {code}:\n{output}")
            rows.append({"class": name, "target": target, "profile": profile, "result": "pass",
                         "diagnostic": expected, "output": output})
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["check", "check-merge", "controls", "sync"])
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.action == "sync":
        for entry in profile_packages(packages()).values():
            (ROOT / entry["manifest"]).with_name("clippy.toml").write_bytes(PROFILE.read_bytes())
        return
    rows = {"check": check, "check-merge": check_merge, "controls": controls}[args.action]()
    record = {"commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
              "target": "mac-metal", "action": args.action, "rows": rows}
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(record, indent=2) + "\n")
    print(json.dumps(record, indent=2))


if __name__ == "__main__":
    main()
