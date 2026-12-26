//! What an editor reads about a game, so that it knows the engine.
//!
//! A game's one dependency holds no code: the engine is compiled, and its source lies elsewhere.
//! rust-analyzer reads source. It also takes a description of a project that is not Cargo's, and
//! looks for that before it looks for `Cargo.toml`. So the tool writes one, `rust-project.json`, with
//! the game's own crates and what they use, as Cargo says, and the engine's crates from where their
//! source is.
//!
//! What the engine uses from other people is left out: none of it is in what a game can name. The
//! engine's own macros and those of a game's other crates are compiled libraries, which rust-analyzer
//! runs. Cargo names them as it builds the game, so every build brings the description up to date, and
//! so does [`check`], which rust-analyzer runs at each save.

use std::{
    collections::BTreeMap,
    ffi::OsStr,
    io::{BufRead as _, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
};

use serde_json::{Map, Value, json};

use crate::{
    ProcessEnvironment, Result,
    catalog::Assets,
    command_table::{CliContext, CliEntry},
    engine::{self, Set, Stage},
    fs::{self, Run as _},
    metadata,
    refusal::Refusal,
    rules::{self, Cargo, has_kind, text},
    source,
};

/// The description, which rust-analyzer looks for in the folder an editor opens.
pub(crate) const FILE: &str = "rust-project.json";
/// Tells the engine's macros that an editor expands them.
const READING: &str = "THRUM_EDITOR";
/// The key of [`Known`] in the description. rust-analyzer passes over what it does not know.
const KNOWN: &str = "thrum";

/// What the description keeps for the next time it is written.
#[derive(Default)]
struct Known {
    /// Stands for the packages that Cargo last chose for the game, on every kind of computer.
    graph: String,
    /// Those that serve this computer, each with its macro library or what its build script told the
    /// compiler. Only a build says that.
    crates: Map<String, Value>,
}

impl Known {
    fn read(mut said: Value) -> Self {
        Self {
            graph: said["graph"].as_str().unwrap_or_default().to_owned(),
            crates: match said["crates"].take() {
                Value::Object(crates) => crates,
                _ => Map::new(),
            },
        }
    }

    /// Ask Cargo which packages serve this computer, when it chose others than the last time.
    fn follow(&mut self, cargo: &Cargo<'_>) -> Result<()> {
        let packages = cargo.metadata["packages"].as_array().into_iter().flatten();
        let mut packages: Vec<_> = packages.map(|package| string(&package["id"])).collect();
        packages.sort_unstable();
        let graph = rules::sha256(&packages.join("\n"));
        if graph == self.graph {
            return Ok(());
        }
        let mut ask = cargo.command("metadata");
        ask.args(["--format-version", "1", "--locked"]);
        ask.args(["--filter-platform", &cargo.host()?]);
        let said = rules::without_network(&mut ask)?;
        if !said.status.success() {
            return Err(String::from_utf8_lossy(&said.stderr).trim().into());
        }
        let said: Value = serde_json::from_slice(&said.stdout)?;
        let here = said["resolve"]["nodes"].as_array().into_iter().flatten();
        let mut before = std::mem::take(&mut self.crates);
        for id in here.map(|node| string(&node["id"])) {
            let known = before.remove(id).unwrap_or_else(|| json!({}));
            self.crates.insert(id.to_owned(), known);
        }
        self.graph = graph;
        Ok(())
    }

    /// Take in what a build reported. What is known already stays while its files are there: the
    /// commands build in folders of their own, and an editor reads everything again after a change.
    fn learn(&mut self, messages: &[Value]) {
        for message in messages {
            let Some(known) = self.crates.get_mut(string(&message["package_id"])) else {
                continue;
            };
            let there = |key: &str| {
                known[key]
                    .as_str()
                    .is_some_and(|file| Path::new(file).exists())
            };
            if message["reason"] == "build-script-executed" && !there("out") {
                known["out"] = message["out_dir"].clone();
                known["cfg"] = message["cfgs"].clone();
                known["env"] = message["env"].clone();
            } else if message["reason"] == "compiler-artifact"
                && has_kind(&message["target"], "proc-macro")
                && !there("macros")
            {
                let mut files = message["filenames"].as_array().into_iter().flatten();
                let library = files.find(|file| {
                    let extension = file.as_str().and_then(|file| file.rsplit_once('.'));
                    extension.is_some_and(|(_, own)| matches!(own, "dylib" | "so" | "dll"))
                });
                known["macros"] = library.cloned().unwrap_or_default();
            }
        }
    }
}

/// Bring a game's description up to date with what a build of it reported.
///
/// An editor is a help and not a part of the build, so a folder that takes no file is no error.
pub(crate) fn learn(cargo: &Cargo<'_>, set: Option<&Set>, messages: &[Value]) {
    if let Some(set) = set {
        let _unwritten = write(cargo, set, messages);
    }
}

/// Write the description, unless it says the same already. This answers whether it wrote one, for
/// which an editor reads the project again.
fn write(cargo: &Cargo<'_>, set: &Set, messages: &[Value]) -> Result<bool> {
    let Some(checkout) = cargo.engine_source()? else {
        return Ok(false);
    };
    let file = Path::new(text(cargo.metadata, "workspace_root")?).join(FILE);
    let before = fs::read_to_string(&file).unwrap_or_default();
    let mut said: Value = serde_json::from_str(&before).unwrap_or_default();
    let mut known = Known::read(said[KNOWN].take());
    known.follow(cargo)?;
    known.learn(messages);
    let mut crates = Crates::default();
    crates.engine(&checkout.source()?, set, &cargo.host()?);
    if crates.rows.is_empty() {
        // The set is from before a set said this.
        return Ok(false);
    }
    crates.game(cargo, &known)?;
    let sysroot = sysroot(&cargo.compiler)?;
    let described = serde_json::to_string_pretty(&json!({
        "sysroot": sysroot,
        "sysroot_src": sysroot.join("lib/rustlib/src/rust/library"),
        "crates": crates.rows,
        "runnables": runnables(cargo)?,
        KNOWN: {"graph": known.graph, "crates": known.crates},
    }))? + "\n";
    if described == before {
        return Ok(false);
    }
    // An editor may be reading it.
    let new = file.with_extension("json.new");
    fs::write(&new, described)?;
    fs::rename(new, file)?;
    Ok(true)
}

/// The folder of the compiler and Rust's own source.
pub(crate) fn sysroot(compiler: &OsStr) -> Result<PathBuf> {
    let compiler = Path::new(compiler);
    if compiler.is_absolute()
        && let Some(folder) = compiler.ancestors().nth(2)
        && folder.join("lib/rustlib").is_dir()
    {
        return Ok(folder.to_owned());
    }
    let said = Command::new(compiler)
        .args(["--print", "sysroot"])
        .run_and_read()?;
    Ok(String::from_utf8(said.stdout)?.trim().into())
}

/// What an editor runs: this tool at each save, and Cargo for the test beside a button. The braces
/// are rust-analyzer's, for the package a file belongs to and the test's path.
fn runnables(cargo: &Cargo<'_>) -> Result<Value> {
    let tool = cargo.engine.started_as()?;
    let folder = text(cargo.metadata, "workspace_root")?;
    let test = ["test", "--package", "{label}", "--", "{test_id}", "--exact"];
    Ok(json!([
        {"kind": "flycheck", "program": tool, "args": ["editor", "{label}"], "cwd": folder},
        {"kind": "testOne", "program": "cargo", "args": test, "cwd": folder},
    ]))
}

/// The crates of a description, each with its place in the list, by which others name it.
#[derive(Default)]
struct Crates {
    rows: Vec<Value>,
    /// Where the engine is, by the name of its crate.
    engine: BTreeMap<String, usize>,
}

impl Crates {
    /// Add the engine's own crates, as the set says of the source it was compiled from.
    fn engine(&mut self, root: &Path, set: &Set, host: &str) {
        let lines = set.lines("crate");
        let rows: Vec<[&str; 5]> = lines
            .iter()
            .filter_map(|line| line.split('|').collect::<Vec<_>>().try_into().ok())
            .collect();
        for (at, [name, ..]) in rows.iter().enumerate() {
            self.engine.insert((*name).to_owned(), at);
        }
        for [name, edition, source, features, uses] in rows {
            let source = root.join(source);
            let folder = source.parent().unwrap_or(root);
            let features = features.split(',').filter(|feature| !feature.is_empty());
            let mut cfg: Vec<_> = features.map(|name| format!("feature={name:?}")).collect();
            // Its macros then leave out what only the tools page calls. That is written in terms of a
            // crate an editor does not get.
            cfg.push("rust_analyzer".to_owned());
            let uses = uses.split(',').filter_map(|name| {
                let at = self.engine.get(name)?;
                Some(json!({"crate": at, "name": name}))
            });
            let mut row = json!({
                "display_name": name,
                "root_module": source,
                "edition": edition,
                "version": source::VERSION,
                "deps": uses.collect::<Vec<_>>(),
                "is_workspace_member": false,
                "source": {"include_dirs": [folder], "exclude_dirs": []},
                "cfg": cfg,
                "target": host,
                "is_proc_macro": false,
            });
            if let Some(library) = macros(set, name) {
                row["is_proc_macro"] = true.into();
                row["proc_macro_dylib_path"] = json!(library);
            }
            self.rows.push(row);
        }
    }

    /// Add the crates of the game's workspace and those they use.
    fn game(&mut self, cargo: &Cargo<'_>, known: &Known) -> Result<()> {
        let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
        let members = list(&cargo.metadata["workspace_members"]);
        let packages = list(&cargo.metadata["packages"]);
        let nodes = list(&cargo.metadata["resolve"]["nodes"]);
        let engine = &source::resolved_thrum(cargo.metadata, cargo.game)?["id"];
        let here = |node: &&Value| known.crates.contains_key(string(&node["id"]));
        let nodes: Vec<_> = nodes.iter().filter(here).collect();
        // Each target with its package, and where each package's library is.
        let mut targets = Vec::new();
        let mut libraries: BTreeMap<&str, usize> = BTreeMap::new();
        for node in &nodes {
            let id = string(&node["id"]);
            let package = packages.iter().find(|package| package["id"] == node["id"]);
            let package = package.ok_or("Cargo left a package out of its own list")?;
            if node["id"] == *engine {
                let at = self.engine.get("thrum_engine");
                libraries.insert(id, *at.ok_or("the engine is not among its own crates")?);
                continue;
            }
            let member = members.contains(&node["id"]);
            for target in package["targets"].as_array().into_iter().flatten() {
                let library = is_library(target);
                if library || member && !has_kind(target, "custom-build") {
                    let at = self.rows.len() + targets.len();
                    if library {
                        libraries.insert(id, at);
                    }
                    targets.push((*node, package, target, member));
                }
            }
        }
        let host = cargo.host()?;
        for (node, package, target, member) in targets {
            let id = string(&node["id"]);
            let mut uses = Vec::new();
            for used in node["deps"].as_array().into_iter().flatten() {
                let kinds = used["dep_kinds"].as_array().into_iter().flatten();
                let for_a_script =
                    kinds.clone().count() > 0 && kinds.clone().all(|kind| kind["kind"] == "build");
                if !for_a_script && let Some(at) = libraries.get(string(&used["pkg"])) {
                    uses.push(json!({"crate": at, "name": used["name"]}));
                }
            }
            if !is_library(target)
                && let Some(at) = libraries.get(id)
            {
                let mut all = package["targets"].as_array().into_iter().flatten();
                let library = all.find(|target| is_library(target));
                let name = library.map(|library| string(&library["name"]).replace('-', "_"));
                uses.push(json!({"crate": at, "name": name}));
            }
            self.rows.push(described(
                node,
                package,
                target,
                (member, &uses, &host),
                &known.crates[id],
            ));
        }
        Ok(())
    }
}

/// The compiled library of one of the engine's crates of macros.
fn macros(set: &Set, name: &str) -> Option<PathBuf> {
    let library = format!("lib{name}-");
    let files = fs::read_dir(set.folder.join("deps")).ok()?;
    let mut files = files.filter_map(|file| Some(file.ok()?.path()));
    files.find(|file| {
        let name = file.file_name().and_then(OsStr::to_str);
        let ours = name.is_some_and(|name| name.starts_with(&library));
        let own = file.extension().and_then(OsStr::to_str);
        ours && own.is_some_and(|own| matches!(own, "dylib" | "so" | "dll"))
    })
}

fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn is_library(target: &Value) -> bool {
    let kinds = ["lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"];
    kinds.into_iter().any(|kind| has_kind(target, kind))
}

/// One target of a package that is not the engine's.
fn described(
    node: &Value,
    package: &Value,
    target: &Value,
    (member, uses, host): (bool, &[Value], &str),
    known: &Value,
) -> Value {
    let manifest = string(&package["manifest_path"]);
    let folder = Path::new(manifest).parent().unwrap_or(Path::new(manifest));
    let name = string(&target["name"]);
    let version = string(&package["version"]);
    let features = node["features"].as_array().into_iter().flatten();
    let mut cfg: Vec<_> = features
        .map(|name| json!(format!("feature={:?}", string(name))))
        .collect();
    cfg.push("debug_assertions".into());
    let mut numbers = version.split(['.', '-', '+']);
    let mut env = json!({
        "CARGO": "cargo",
        "CARGO_MANIFEST_DIR": folder,
        "CARGO_MANIFEST_PATH": manifest,
        "CARGO_CRATE_NAME": name.replace('-', "_"),
        "CARGO_PKG_NAME": package["name"],
        "CARGO_PKG_VERSION": version,
    });
    for part in ["MAJOR", "MINOR", "PATCH"] {
        env[format!("CARGO_PKG_VERSION_{part}")] = numbers.next().into();
    }
    let mut folders = vec![folder.to_owned()];
    cfg.extend(known["cfg"].as_array().into_iter().flatten().cloned());
    for pair in known["env"].as_array().into_iter().flatten() {
        env[string(&pair[0])] = pair[1].clone();
    }
    if let Some(out) = known["out"].as_str() {
        env["OUT_DIR"] = out.into();
        folders.push(out.into());
    }
    if member {
        // An editor reads the tests of what somebody is writing.
        cfg.push("test".into());
        env[READING] = "1".into();
    }
    let mut row = json!({
        "display_name": name,
        "root_module": target["src_path"],
        "edition": target["edition"],
        "version": version,
        "deps": uses,
        "is_workspace_member": member,
        "source": {
            "include_dirs": folders,
            "exclude_dirs": [folder.join("target"), folder.join(".git")],
        },
        "cfg": cfg,
        "target": host,
        "env": env,
        "is_proc_macro": has_kind(target, "proc-macro"),
    });
    if let Some(library) = known["macros"].as_str() {
        row["proc_macro_dylib_path"] = library.into();
    }
    if member {
        let kind = ["bin", "test"]
            .into_iter()
            .find(|kind| has_kind(target, kind));
        row["build"] = json!({
            "label": package["name"],
            "build_file": manifest,
            "target_kind": kind.unwrap_or("lib"),
        });
    }
    row
}

/// Describe a game that was just made, when the engine is here. Its first build does it otherwise.
pub(crate) fn describe_new(directory: &Path, environment: &ProcessEnvironment) -> Result<()> {
    with_game(directory, environment, |cargo| {
        if let Some(set) = cargo.engine_here()? {
            write(cargo, &set, &[])?;
        }
        Ok(())
    })
}

/// Do something with the game in `directory`, whose art is no part of it.
pub(crate) fn with_game<T>(
    directory: &Path,
    environment: &ProcessEnvironment,
    act: impl FnOnce(&Cargo<'_>) -> Result<T>,
) -> Result<T> {
    let directory = &fs::canonicalize(directory)?;
    let metadata = metadata::matched(directory, None)?;
    let game = metadata::package(&metadata, directory)?;
    let compiler = rules::compiler(environment.rustc.clone(), directory)?;
    let path = crate::prepared_path(&compiler, environment.path.as_ref());
    act(&Cargo {
        directory,
        game,
        metadata: &metadata,
        assets: &Assets::empty(directory),
        legacy: None,
        structured_findings: false,
        agent: false,
        launch_jobs: None,
        web: None,
        compiler,
        path,
        engine: environment.engine.clone(),
    })
}

pub(crate) fn command() -> (&'static str, CliEntry) {
    let entry = CliEntry::new(
        "Check the game as Cargo does and bring rust-project.json up to date, from which rust-analyzer knows the engine. An editor runs this at each save.",
        &[],
        &["thrum editor [<package>]"],
        |context, words| match run(context, words) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(error) => context.refuse(error.as_ref()),
        },
    );
    let entry = entry.with_validator(|words| match words {
        [] => Ok(()),
        [package] if !package.starts_with('-') => Ok(()),
        [other] | [_, other, ..] => Err(format!("unexpected argument {other}")),
    });
    ("editor", entry)
}

/// An editor starts this at the workspace's folder and names the package it saved a file of.
fn run(context: &mut CliContext<'_>, words: &[String]) -> Result<bool> {
    let folder = game_folder(context.directory, words.first().map(String::as_str))?;
    with_game(&folder, context.environment, |cargo| {
        let set = cargo.engine_set(None, Stage::Making)?;
        // A crate that was just added has a name and source before it is compiled. The editor reads
        // the project again for that and stops this check, so another goes on behind it.
        if let Some(set) = set
            && write(cargo, &set, &[])?
        {
            engine::behind(&cargo.engine.started_as()?, &["editor"], &folder)?;
        }
        check(cargo, context.stdout)
    })
}

/// Run Cargo's check of the game's workspace, pass on what it says, and take in what it names. This
/// answers whether the game passed.
pub(crate) fn check(cargo: &Cargo<'_>, to: &mut dyn Write) -> Result<bool> {
    let mut command = cargo.command("check");
    command.args(["--workspace", "--all-targets", "--keep-going"]);
    command.arg("--message-format=json");
    let set = cargo.use_engine(&mut command, None, Stage::Making)?.ok_or(
        "the engine's own examples are part of its workspace, which an editor reads as it is",
    )?;
    let mut check = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .start()?;
    let mut messages = Vec::new();
    let said = check.stdout.take().ok_or("Cargo has no output")?;
    for line in BufReader::new(said).lines() {
        let line = line?;
        writeln!(to, "{line}")?;
        messages.extend(serde_json::from_str::<Value>(&line));
    }
    let passed = check.wait()?.success();
    write(cargo, &set, &messages)?;
    Ok(passed)
}

/// The folder of the game to check when an editor saved a file of the package `saved`, or of the one in
/// `directory`.
fn game_folder(directory: &Path, saved: Option<&str>) -> Result<PathBuf> {
    metadata::game_folder(directory)?;
    let said = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(directory)
        .run_and_read()?;
    if !said.status.success() {
        return Err(String::from_utf8_lossy(&said.stderr).trim().into());
    }
    let workspace = serde_json::from_slice(&said.stdout)?;
    let game = game_beside(&workspace, &fs::canonicalize(directory)?, saved);
    let refusal = || Refusal::new("no-game", "the game must depend on thrum");
    Ok(game.ok_or_else(refusal)?.to_owned())
}

/// The package of a workspace whose engine its check uses. Cargo checks all of them together, so the
/// one that was saved counts only if it uses the engine, and else another one that does.
fn game_beside<'a>(
    workspace: &'a Value,
    directory: &Path,
    saved: Option<&str>,
) -> Option<&'a Path> {
    let packages = workspace["packages"].as_array().into_iter().flatten();
    let games = packages.filter_map(|package| {
        let uses = package["dependencies"].as_array().into_iter().flatten();
        let mut engine = uses.filter(|used| source::is_sdk(&used["name"])).peekable();
        engine.peek()?;
        // One that can go without the engine may be doing so.
        let unsure = engine.all(|used| used["optional"] == true);
        let folder = Path::new(string(&package["manifest_path"])).parent()?;
        let named = saved.map_or(folder == directory, |saved| package["name"] == saved);
        Some(((unsure, !named), folder))
    });
    let game = games.min_by_key(|(order, _)| *order);
    game.map(|(_, folder)| folder)
}

#[cfg(test)]
mod tests;
