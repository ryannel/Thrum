#!/usr/bin/env python3
"""Enforce the deterministic rule-package boundary and exercise refusal controls."""
import argparse
from itertools import product
import json
import os
from pathlib import Path
import re
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
PROFILE = ROOT / ".config/sim2d-profile/clippy.toml"
LINTS = ["float_arithmetic", "disallowed_methods", "disallowed_types"]
TARGETS = ("native", "wasm32-unknown-unknown", "aarch64-apple-ios-sim")
PROFILES = ("dev", "release")


def sdk_package_name(root=ROOT):
    return tomllib.loads((root / "crates/thrum/Cargo.toml").read_text())["package"]["name"]


def packages(root=ROOT):
    return tomllib.loads((root / ".config/architecture.toml").read_text())["packages"]


SDK_RULE_PARAMETER_LINT = re.compile(
    r'#\s*\[\s*expect\s*\(\s*clippy\s*::\s*needless_pass_by_value\s*,'
    r'\s*reason\s*=\s*"(?:[^"\\]|\\.)*"\s*\)\s*\]'
)


def configuration_errors(directory, manifest, allowed, sdk_module=False):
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
        if re.search(r"\b(?:env|option_env|include)\s*!", source):
            errors.append(f"environment read or outside source: {path.name}")
        if re.search(r"#\s*\[\s*path\s*=", source):
            errors.append(f"outside source: {path.name}")
    if manifest.get("package", {}).get("build") or (directory / "build.rs").exists():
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
                if name not in allowed:
                    errors.append(f"outside dependency: {name}")
                if isinstance(spec, dict) and spec.get("features"):
                    errors.append(f"outside dependency: {name} feature selection is not in the profile")
    return errors


def clippy(manifest, target, profile, build_directory=None):
    rustc = Path(subprocess.check_output(
        ["rustup", "which", "--toolchain", "stable", "rustc"], text=True).strip())
    # Match ./dev when a standalone compiler or Clippy is ahead of the rustup shims.
    environment = dict(os.environ, RUSTC=str(rustc), RUSTC_WRAPPER="",
                       PATH=os.pathsep.join([str(rustc.parent), os.environ["PATH"]]),
                       CLIPPY_CONF_DIR=str(manifest.parent))
    if build_directory is not None:
        environment["CARGO_TARGET_DIR"] = str(build_directory)
    triple = "host-tuple" if target == "native" else target
    result = subprocess.run(["rustup", "run", "stable", "cargo", "clippy", "--offline",
                             "--manifest-path", str(manifest), "--target", triple, "--profile", profile,
                             "--all-targets", "--no-deps", "--",
                             *[flag for lint in LINTS for flag in ["-F", f"clippy::{lint}"]]],
                            cwd=ROOT, env=environment, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return result.returncode, result.stdout


def check():
    registry = packages()
    rules = {name: entry for name, entry in registry.items() if entry.get("rule_package")}
    if not rules:
        raise RuntimeError("no registered rule packages")
    allowed = {"thrum-core", "thrum-sim2d", *rules}
    results = []
    for name, entry in rules.items():
        manifest = ROOT / entry["manifest"]
        module = entry.get("rules_module", False)
        scoped = {sdk_package_name()} if module else allowed
        errors = configuration_errors(manifest.parent, tomllib.loads(manifest.read_text()), scoped, module)
        if errors:
            raise RuntimeError(f"{name}: " + "; ".join(errors))
        if entry.get("rules_module"):
            from game_rules import check as check_game_rules
            outcomes = []
            check_game_rules(manifest.parent, outcomes=outcomes)
            results.extend({"package": name, **row} for row in outcomes)
            continue
        for target, profile in product(TARGETS, PROFILES):
            code, output = clippy(manifest, target, profile)
            if code:
                raise RuntimeError(f"{name} [{target}, {profile}]: profile Clippy failed\n{output}")
            results.append({"package": name, "target": target, "profile": profile,
                            "result": "pass", "output": output})
    return results


def controls():
    """Every package starts from the same passing manifest, config and source."""
    fixtures = tomllib.loads((ROOT / ".config/sim2d-profile/fixtures.toml").read_text())
    scratch = ROOT / "tmp/sim2d/profile-controls"
    scratch.mkdir(parents=True, exist_ok=True)
    baseline = fixtures["baseline"]
    rows = []
    for name, case in {"passing": {"source": baseline}, **fixtures["cases"]}.items():
        directory = scratch / name
        (directory / "src").mkdir(parents=True, exist_ok=True)
        manifest = ('[workspace]\n[package]\nname = "profile-control"\nversion = "0.0.0"\nedition = "2024"\n'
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
            code, output = (1, "\n".join(errors)) if errors else clippy(path, target, profile)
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
    parser.add_argument("action", choices=["check", "controls", "sync"])
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.action == "sync":
        for entry in packages().values():
            if entry.get("rule_package"):
                (ROOT / entry["manifest"]).with_name("clippy.toml").write_bytes(PROFILE.read_bytes())
        return
    rows = globals()[args.action]()
    record = {"commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
              "target": "mac-metal", "action": args.action, "rows": rows}
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(record, indent=2) + "\n")
    print(json.dumps(record, indent=2))


if __name__ == "__main__":
    main()
