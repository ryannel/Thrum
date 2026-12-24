#!/usr/bin/env python3
"""Check a game's authored rules against the portable profile."""
import argparse
from dataclasses import dataclass
import hashlib
from itertools import product
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

import sdk_surface
import sim2d_profile

ROOT = Path(__file__).resolve().parents[1]
TOKEN = re.compile(
    r'(?P<space>\s+)|(?P<line>//[^\n]*)|(?P<comment>/\*)|'
    r'(?P<raw>(?:br|cr|r)(?P<hashes>#+)?")|(?P<quoted>(?:b|c)?"(?:\\.|[^"\\])*")|'
    r"(?P<char>(?:b)?'(?:\\(?:x[\da-fA-F]{2}|u\{[\da-fA-F_]+\}|.)|[^'\\\n])')|"
    r'(?P<id>(?:r#)?[^\W\d]\w*)|(?P<symbol>[^\s])',
    re.DOTALL,
)


@dataclass(frozen=True)
class Token:
    name: str
    start: int
    end: int


def rust_tokens(source):
    """Read the delimiters around a rule module without treating strings as code."""
    at = 0
    while at < len(source):
        token = TOKEN.match(source, at)
        if not token:
            raise ValueError(f"could not read Rust source at byte {at}")
        at = token.end()
        kind = token.lastgroup
        if kind == "comment":
            depth = 1
            for delimiter in re.finditer(r"/\*|\*/", source[at:]):
                depth += 1 if delimiter[0] == "/*" else -1
                if depth == 0:
                    at += delimiter.end()
                    break
            else:
                raise ValueError("unclosed block comment")
        elif kind == "raw":
            suffix = '"' + (token["hashes"] or "")
            end = source.find(suffix, at)
            if end < 0:
                raise ValueError("unclosed raw string")
            at = end + len(suffix)
        elif kind in {"id", "symbol"}:
            yield Token(token[0].removeprefix("r#"), token.start(), token.end())
        elif kind in {"quoted", "char"}:
            yield Token("<literal>", token.start(), token.end())


def root_module(source):
    tokens = list(rust_tokens(source))
    braces = []
    opening = None
    declaration = 0
    for index, token in enumerate(tokens):
        if not braces and token.name == "mod" and index + 2 < len(tokens):
            if tokens[index + 1].name == "rules":
                form = tokens[index + 2]
                if form.name == ";":
                    return declaration, token.start, form.start, None
                if form.name == "{":
                    opening = form
                    mod_start = token.start
        if token.name in {"{", "[", "("}:
            braces.append(token)
        elif token.name in {"}", "]", ")"} and braces:
            start = braces.pop()
            if start == opening:
                return declaration, mod_start, start.end, token.start
            if not braces and token.name == "}":
                declaration = token.end
        elif not braces and token.name == ";":
            declaration = token.end
    return None


def source_errors(path, source):
    source = sim2d_profile.SDK_RULE_PARAMETER_LINT.sub(
        lambda match: "\n" * match[0].count("\n"), source)
    tokens = list(rust_tokens(source))
    for index, token in enumerate(tokens):
        before = [item.name for item in tokens[max(0, index - 3):index]]
        after = [item.name for item in tokens[index + 1:index + 3]]
        attribute = token.name in {"cfg", "cfg_attr", "path", "allow", "expect"} and (
            before[-2:] == ["#", "["] or before == ["#", "!", "["])
        macro = token.name in {"cfg", "include", "include_str", "include_bytes", "env", "option_env"} and after[:1] == ["!"]
        if attribute or macro:
            line = source.count("\n", 0, token.start) + 1
            if token.name in {"cfg", "cfg_attr"}:
                detail = "conditional compilation in rules. Move build choices into the game description."
            elif token.name in {"allow", "expect"}:
                detail = "lint suppression in rules. Use the portable SDK operation."
            else:
                detail = "outside source or environment access in rules. Keep the rules in the rules module."
            yield f"{path}:{line}: {token.name}: {detail}"


def metadata(directory):
    return json.loads(sdk_surface.cargo(["metadata", "--offline", "--format-version", "1"], directory))


def target(package):
    for kind in ("lib", "bin"):
        for candidate in package["targets"]:
            if kind in candidate["kind"] or (kind == "lib" and "rlib" in candidate["kind"]):
                return kind, candidate["name"], Path(candidate["src_path"])
    raise ValueError("a game needs a library or binary Cargo target")


def build_artifacts(directory, selection, env):
    try:
        messages = subprocess.check_output(
            ["cargo", "rustc", "--locked", "--offline", "--message-format=json", *selection],
            cwd=directory, env=env, text=True)
    except subprocess.CalledProcessError as error:
        messages = [json.loads(line) for line in error.stdout.splitlines()]
        diagnostics = "".join(message["message"]["rendered"] or "" for message in messages
                              if message["reason"] == "compiler-message")
        raise ValueError(diagnostics or str(error)) from error
    return [json.loads(line) for line in messages.splitlines()]


def rlib(artifact):
    return next((Path(filename) for filename in artifact["filenames"] if filename.endswith(".rlib")), None)


def declared_rules_path(package, workspace):
    """Read the declaration on the Game returned by the normal game target."""
    kind, name, _ = target(package)
    directory = Path(package["manifest_path"]).parent
    env = os.environ.copy()
    binary_library = None
    if kind == "lib":
        selection = ["--lib", "--crate-type", "rlib"]
    else:
        # Ask Cargo to build the normal bin and use that rustc invocation to expose
        # game() as a library. Build-script settings and package metadata stay intact.
        wrapper = workspace / ("rules-rustc.exe" if os.name == "nt" else "rules-rustc")
        subprocess.run([os.environ.get("RUSTC", "rustc"), "--edition=2024",
                        str(ROOT / "tools" / "thrum-cli" / "support" / "rules-rustc.rs"), "-o", wrapper], check=True)
        binary_library = workspace / f"lib{name.replace('-', '_')}.rlib"
        # A fresh marker makes Cargo run rustc even if the normal binary is cached.
        # The wrapper removes it before compiling either crate type.
        marker = f'--cfg=thrum_rules_probe={json.dumps(workspace.name)}'
        env.update(RUSTC_WRAPPER=str(wrapper), THRUM_RULES_PROBE_CFG=marker,
                   THRUM_RULES_PROBE_LIBRARY=str(binary_library))
        selection = ["--bin", name, "--", marker]
    artifacts = build_artifacts(directory, selection, env)
    targets = [artifact for artifact in artifacts if artifact["reason"] == "compiler-artifact"]
    entry, = (artifact for artifact in targets
              if artifact["package_id"] == package["id"] and artifact["target"]["name"] == name
              and (kind in artifact["target"]["kind"]
                   or (kind == "lib" and "rlib" in artifact["target"]["kind"])))
    # Cargo's build-directory layout can give every unit its own output directory.
    # Rustc needs the metadata and proc-macro paths as well as the rlibs.
    link_paths = {f"dependency={Path(path).parent}"
                  for artifact in targets for path in artifact["filenames"]}
    for artifact in artifacts:
        if artifact["reason"] == "build-script-executed":
            link_paths.update(artifact["linked_paths"])
    link_args = [option for path in sorted(link_paths) for option in ("-L", path)]
    library = binary_library or rlib(entry)
    if library is None or not library.is_file():
        raise ValueError(f"Cargo did not produce a probe library for {name}")
    probe = workspace / ("rules-entry.exe" if os.name == "nt" else "rules-entry")
    command = [os.environ.get("RUSTC", "rustc"), "--edition=2024",
               "--extern", f"checked_game={library}", "-o", str(probe), *link_args]
    subprocess.run(
        [*command, "-"], cwd=directory, check=True, text=True,
        input='''fn main() {
    let entry: fn() -> _ = checked_game::game;
    let game = entry();
    if std::env::args_os().nth(2).as_deref() == Some(std::ffi::OsStr::new("validate")) {
        if let Err(error) = game.__check_play() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    let path = game.__declared_rules_path().unwrap_or("");
    let digest = game.__rules_digest().unwrap_or("");
    std::fs::write(std::env::args_os().nth(1).unwrap(), format!("{path}\n{digest}")).unwrap();
}
''')
    result = workspace / "declared-rules"
    subprocess.run([probe, result], cwd=directory, check=True)
    path, digest = result.read_text().split("\n", 1)
    return "".join(path.split()), digest, probe


@dataclass
class Rules:
    package: dict
    root: Path
    sources: dict
    inline_body: bytes | None = None
    dependency: bool = False

    @classmethod
    def find(cls, package, whole=False):
        _, _, root = target(package)
        source = root.read_bytes().decode()
        if whole:
            if package.get("features"):
                raise ValueError(f"{root}: a rules package cannot declare features")
            if package.get("dependencies") and any(
                dep["name"] != sim2d_profile.sdk_package_name() or dep["kind"] is not None or dep["features"] or dep["uses_default_features"]
                for dep in package["dependencies"]
            ):
                raise ValueError(f"{root}: the rules package depends on thrum alone, with default features off")
            sources = {file.relative_to(root.parent): file.read_bytes().decode()
                       for file in root.parent.rglob("*.rs")}
            if root.name != "lib.rs":
                sources[Path("lib.rs")] = sources.pop(Path(root.name))
            return cls(package, root, sources, dependency=True)

        section = root_module(source)
        if section is None:
            declarations = [match[1] for match in re.finditer(r"\bfn\s+(\w+)\s*\(", source)]
            raise ValueError(f"{root}: rules {', '.join(declarations) or '(no declarations)'} need a mod rules {{ .. }} block.")
        declaration, module, start, end = section
        prefix = "\n" * source.count("\n", 0, declaration) + source[declaration:module]
        errors = list(source_errors(root, prefix))
        if errors:
            raise ValueError("\n".join(errors))
        if end is not None:
            # Keep line numbers from the original root for compiler diagnostics.
            lifted = "pub mod rules {" + "\n" * source.count("\n", 0, start) + source[start:end] + "}"
            return cls(package, root, {Path("lib.rs"): lifted}, source[start:end].encode())

        rules = root.parent / "rules.rs"
        extra = root.parent / "rules"
        sources = {file.relative_to(root.parent): file.read_bytes().decode()
                   for file in extra.rglob("*.rs")}
        if rules.is_file():
            sources[Path("rules.rs")] = rules.read_bytes().decode()
        elif not (extra / "mod.rs").is_file():
            raise ValueError(f"{root}: define mod rules in rules.rs or rules/mod.rs")
        sources[Path("lib.rs")] = "pub mod rules;\n"
        return cls(package, root, sources)

    def digest(self, profile):
        lints = ",".join(sim2d_profile.SDK_FINGERPRINT_LINTS).encode()
        digest = hashlib.sha256(b"thrum-rule-sources-v1\0" + lints + b"\0")

        def field(data):
            digest.update(len(data).to_bytes(8, "little"))
            digest.update(data)

        field(profile)
        if self.inline_body is not None:
            files = {"lib.rs": self.inline_body}
        else:
            files = {path.as_posix(): source.encode() for path, source in self.sources.items()
                     if self.dependency or path != Path("lib.rs")}
        for path, source in sorted(files.items()):
            field(path.encode())
            field(source)
        return digest.hexdigest()

    def check_sources(self):
        errors = []
        for relative, source in self.sources.items():
            original = self.root if relative == Path("lib.rs") else self.root.parent / relative
            errors.extend(source_errors(original, source))
        if errors:
            raise ValueError("\n".join(errors))

    def check_isolated(self, workspace, build_directory, profile, art, outcomes):
        manifest = workspace / "Cargo.toml"
        lock = ROOT / "Cargo.lock"
        if lock.is_file():
            shutil.copyfile(lock, workspace / "Cargo.lock")
        manifest.write_text('[workspace]\n[package]\nname = "checked-game-rules"\n'
                            'version = "0.0.0"\nedition = "2024"\n'
                            '[dependencies]\nthrum = { package = '
                            + json.dumps(sim2d_profile.sdk_package_name(ROOT))
                            + ', path = ' + json.dumps(str(ROOT / "crates/thrum"))
                            + ', default-features = false }\n')
        for relative, source in self.sources.items():
            path = workspace / "src" / relative
            path.parent.mkdir(exist_ok=True, parents=True)
            path.write_text(source)
        if art.is_file() and not self.dependency:
            (workspace / "src" / "art.rs").write_text(placed_catalog(art))
            with (workspace / "src" / "lib.rs").open("a") as root:
                root.write("\n#[doc(hidden)] pub mod art;\n")
        (workspace / "clippy.toml").write_bytes(profile)
        combinations = [("native", "dev")] if outcomes is None else product(
            sim2d_profile.TARGETS, sim2d_profile.PROFILES)
        for target, mode in combinations:
            code, output = sim2d_profile.clippy(manifest, target, mode, build_directory)
            if code:
                output = output.replace("src/lib.rs", str(self.root))
                output = re.sub(r"(?m)^(\s*--> )src/", lambda match: match[1] + str(self.root.parent) + "/", output)
                raise ValueError(output.rstrip())
            if outcomes is not None:
                outcomes.append({"target": target, "profile": mode, "result": "pass", "output": output})

    def check_root_name(self):
        kind, name, _ = target(self.package)
        directory = Path(self.package["manifest_path"]).parent
        document = sdk_surface.document(self.package["name"], directory, (kind, name))
        entries = document["index"]
        root = entries[str(document["root"])]["inner"]["module"]
        for item_id in root["items"]:
            item = entries.get(str(item_id))
            if not item or item["name"] != "rules":
                continue
            if not (item["inner"].keys() & {"function", "constant", "static"}):
                continue
            span = item["span"]
            location = self.root
            if span:
                location = f"{span['filename']}:{span['begin'][0]}"
            raise ValueError(f"{location}: root item rules conflicts with the rules module. Give it another name.")


def placed_catalog(art):
    """The asset catalog as a crate in another folder can compile it: with each painted map where it is.
    `placed` in tools/thrum-cli/src/catalog/ground.rs does the same for the installed tool."""
    assets = json.dumps(str(art.resolve().parent.parent / "assets"), ensure_ascii=False)
    return art.read_text().replace('include_bytes!("../assets/', f"include_bytes!({assets[:-1]}/")


def rules_marked(package):
    return (package.get("metadata") or {}).get("thrum", {}).get("rules") is True


def selected(directory, info):
    """The game's package, and the dependency it marks as its rules package when it has one."""
    root = info["resolve"]["root"]
    packages = {package["id"]: package for package in info["packages"]}
    if root is None:
        matching = [p["id"] for p in packages.values() if Path(p["manifest_path"]).parent == directory]
        if len(matching) != 1:
            raise ValueError("run the rules check from the game package")
        root, = matching
    deps = next(node["deps"] for node in info["resolve"]["nodes"] if node["id"] == root)
    rules_packages = [dep for dep in deps if rules_marked(packages[dep["pkg"]])]
    if len(rules_packages) > 1:
        raise ValueError("mark one direct dependency as the game's rules package")
    dependency = rules_packages[0] if rules_packages else None
    return packages[root], dependency, dependency and packages[dependency["pkg"]]


def checked_rules(directory, workspace, info):
    package, dependency, rules_package = selected(directory, info)
    if rules_marked(package):
        return Rules.find(package, whole=True), None, None
    _, _, source_path = target(package)
    source = source_path.read_text()
    expected = dependency["name"] if dependency else "crate::rules"
    repair = f".add(rules_module!({expected}))"
    if dependency is None and root_module(source) is not None:
        # Report reserved root names even if game() delegates to that item.
        Rules(package, source_path, {}).check_root_name()
    declared, compiled, probe = declared_rules_path(package, workspace)
    if not declared:
        if dependency:
            functions = sorted(set(re.findall(rf"\b{re.escape(expected)}::\w+", source)))
        else:
            functions = sorted(set(re.findall(r"\brules::\w+|\b(?<=fn )\w+", source)) - {"game", "main"})
        detail = ", ".join(functions) or package["name"]
        extra = ""
        if not dependency and root_module(source) is None:
            extra = " Place the functions in mod rules { .. }."
        raise ValueError(f"{source_path}: checked rules {detail} need a rules module declaration.{extra} Add {repair}.")
    if declared != expected:
        raise ValueError(f"{source_path}: declared rules module {declared} disagrees with the checked selection {expected}. Add {repair}.")
    if dependency:
        return Rules.find(rules_package, whole=True), compiled, probe
    return Rules.find(package), compiled, probe


def lint_module(directory):
    """Lint a game's rules on their own. `check` also builds the game, to compare the rules it declares with these."""
    info = metadata(directory.resolve())
    package, _, rules_package = selected(directory, info)
    whole = rules_package or (package if rules_marked(package) else None)
    rules = Rules.find(whole, whole=True) if whole else Rules.find(package)
    rules.check_sources()
    scratch = ROOT / "tmp" / "game-rules"
    scratch.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(prefix="sources-", dir=scratch) as path:
        rules.check_isolated(Path(path), Path(info["target_directory"]) / "rules-check",
                             sim2d_profile.PROFILE.read_bytes(), directory / "src" / "art.rs", None)


def check(directory, *, validate_startup=False, outcomes=None):
    directory = directory.resolve()
    info = metadata(directory)
    target_dir = Path(info["target_directory"])
    scratch = ROOT / "tmp" / "game-rules"
    scratch.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(prefix="sources-", dir=scratch) as path:
        workspace = Path(path)
        rules, compiled, probe = checked_rules(directory, workspace, info)
        profile = sim2d_profile.PROFILE.read_bytes()
        rules.check_sources()
        rules.check_isolated(workspace, target_dir / "rules-check", profile, directory / "src" / "art.rs", outcomes)
        # Match the compiled SDK identity while GAME-SDK WP46 updates the packaged profile.
        digest = rules.digest(sim2d_profile.SDK_FINGERPRINT_PROFILE.read_bytes())
        if compiled is not None and digest != compiled:
            raise ValueError("checked rules do not match the compiled digest. Rebuild with cargo play --check.")
        if validate_startup:
            if probe is None:
                raise ValueError("run cargo play from the game's package")
            startup = subprocess.run([probe, "-", "validate"], cwd=directory, text=True, capture_output=True)
            if startup.returncode:
                raise ValueError(startup.stderr.strip() or f"startup refused with exit {startup.returncode}")
        pass_dir = target_dir / "checked-rules"
        pass_dir.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=pass_dir, delete=False) as receipt:
            path = Path(receipt.name)
            try:
                receipt.write(f"{digest}\n".encode())
                receipt.flush()
                os.replace(path, pass_dir / digest)
            finally:
                path.unlink(missing_ok=True)
        return digest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, nargs="?", default=Path.cwd())
    try:
        check(parser.parse_args().directory)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        parser.exit(1, f"Game rules: {error}\n")
    print("Game rules meet the portable profile")


if __name__ == "__main__":
    main()
