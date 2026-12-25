use std::collections::BTreeSet;
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use proc_macro2::{Ident, TokenStream};
use quote::quote;
use serde::Deserialize;

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    resolve: Resolve,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    manifest_path: PathBuf,
    targets: Vec<Target>,
}

#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
    src_path: PathBuf,
}

#[derive(Deserialize)]
struct Resolve {
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    deps: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
    pkg: String,
    dep_kinds: Vec<DependencyKind>,
}

#[derive(Deserialize)]
struct DependencyKind {
    kind: Option<String>,
}

impl Package {
    fn library(&self) -> Option<&Target> {
        self.targets.iter().find(|target| {
            target.kind.iter().any(|kind| {
                matches!(
                    kind.as_str(),
                    "lib" | "rlib" | "dylib" | "staticlib" | "cdylib"
                )
            })
        })
    }
}

impl Dependency {
    fn normal(&self) -> bool {
        self.dep_kinds.iter().any(|entry| entry.kind.is_none())
    }
}

impl Metadata {
    fn package(&self, id: &str) -> Result<&Package, String> {
        self.packages
            .iter()
            .find(|package| package.id == id)
            .ok_or_else(|| format!("missing Cargo package {id}"))
    }

    fn dependencies(&self, id: &str) -> Result<&[Dependency], String> {
        self.resolve
            .nodes
            .iter()
            .find(|node| node.id == id)
            .map(|node| node.deps.as_slice())
            .ok_or_else(|| format!("missing resolved Cargo package {id}"))
    }
}

fn cargo_metadata(manifest: &Path, compiler: &[String]) -> Result<Metadata, String> {
    let mut cargo = Command::new(env::var_os("CARGO").ok_or("Cargo is required")?);
    cargo
        .args(["metadata", "--format-version", "1", "--locked", "--offline"])
        .arg("--manifest-path")
        .arg(manifest);
    let platform = if let Some(target) = argument_values(compiler, "--target").next() {
        target.to_owned()
    } else {
        let host = Command::new(&compiler[0])
            .arg("-vV")
            .output()
            .map_err(|error| format!("could not identify the compiler host: {error}"))?;
        String::from_utf8_lossy(&host.stdout)
            .lines()
            .find_map(|line| line.strip_prefix("host: "))
            .ok_or("the compiler did not report its host")?
            .to_owned()
    };
    cargo.args(["--filter-platform", &platform, "--no-default-features"]);
    for feature in argument_values(compiler, "--cfg").filter_map(|flag| {
        flag.strip_prefix("feature=\"")
            .and_then(|value| value.strip_suffix('"'))
    }) {
        cargo.args(["--features", feature]);
    }
    let output = cargo
        .output()
        .map_err(|error| format!("could not read Cargo metadata: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("invalid Cargo metadata: {error}"))
}

fn argument_values<'a>(arguments: &'a [String], flag: &'a str) -> impl Iterator<Item = &'a str> {
    arguments
        .iter()
        .enumerate()
        .filter_map(move |(index, argument)| {
            if argument == flag {
                arguments.get(index + 1).map(String::as_str)
            } else {
                argument.strip_prefix(flag)?.strip_prefix('=')
            }
        })
}

fn crate_name(target: &Target) -> String {
    target.name.replace('-', "_")
}

fn collision(rules: &Package, target: &Target, other: &Package, other_target: &str) -> String {
    format!(
        "rules library target `{}` in package `{}` and target `{other_target}` in package `{}` share the Rust crate name `{}`. Give the conflicting library a distinct `[lib] name` in its Cargo.toml (or rename the conflicting binary target).",
        target.name,
        rules.name,
        other.name,
        crate_name(target)
    )
}

fn defining_crate(alias: &str) -> Result<(String, PathBuf), String> {
    let manifest =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("missing Cargo manifest")?)
            .join("Cargo.toml")
            .canonicalize()
            .map_err(|error| format!("could not locate the game's Cargo.toml: {error}"))?;
    let compiler: Vec<_> = env::args().collect();
    let metadata = cargo_metadata(&manifest, &compiler)?;
    let game = metadata
        .packages
        .iter()
        .find(|package| package.manifest_path == manifest)
        .ok_or("Cargo metadata does not contain the game package")?;
    let externs: BTreeSet<_> = argument_values(&compiler, "--extern")
        .map(|arg| arg.split_once('=').map_or(arg, |(name, _)| name))
        .collect();
    let direct: Vec<_> = metadata
        .dependencies(&game.id)?
        .iter()
        .filter(|dep| externs.contains(dep.name.as_str()))
        .collect();
    let dependency = direct
        .iter()
        .find(|dep| dep.name == alias && dep.normal())
        .ok_or_else(|| format!("`{alias}` must name a direct Cargo dependency of the game"))?;
    let rules = metadata.package(&dependency.pkg)?;
    let target = rules
        .library()
        .ok_or("the rules package needs a library target")?;
    let name = crate_name(target);
    let game_target = env::var("CARGO_CRATE_NAME").map_err(|_| "missing Cargo target name")?;
    if let Some(game_library) = game.library().filter(|library| {
        crate_name(library) == name && (game_target == name || externs.contains(name.as_str()))
    }) {
        return Err(collision(rules, target, game, &game_library.name));
    }
    if game_target == name {
        let game_target = env::var("CARGO_BIN_NAME").unwrap_or(game_target);
        return Err(collision(rules, target, game, &game_target));
    }

    let mut pending: Vec<_> = direct.iter().map(|dep| dep.pkg.as_str()).collect();
    let mut visited = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if !visited.insert(id) {
            continue;
        }
        let package = metadata.package(id)?;
        let Some(library) = package.library() else {
            continue;
        };
        if id != rules.id && crate_name(library) == name {
            return Err(collision(rules, target, package, &library.name));
        }
        pending.extend(
            metadata
                .dependencies(id)?
                .iter()
                .filter(|dep| dep.normal())
                .map(|dep| dep.pkg.as_str()),
        );
    }
    Ok((name, target.src_path.clone()))
}

pub(super) fn resolve(alias: &Ident) -> syn::Result<TokenStream> {
    let spelling = alias.to_string();
    // An editor expands this in a program that is no compiler, for the types alone.
    if env::var_os("THRUM_EDITOR").is_some() {
        let none = quote!(::core::option::Option::None);
        return Ok(quote!((#spelling, (#none, #none, #none))));
    }
    let (name, root) = defining_crate(spelling.trim_start_matches("r#"))
        .map_err(|error| syn::Error::new(alias.span(), error))?;
    let sources = super::rules_sources::dependency(&root)
        .map_err(|error| syn::Error::new(alias.span(), error))?;
    Ok(quote!((#name, #sources)))
}
