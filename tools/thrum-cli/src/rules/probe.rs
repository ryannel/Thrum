use crate::fs::Run as _;
use std::{
    collections::BTreeSet,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde_json::Value;

use super::{Cargo, Result, has_kind, package, text, warm};
use crate::{
    engine::{self, Set, Stage},
    own::{self, Session, Turn},
};

const WRAPPER: &str = include_str!("../../support/rules-rustc.rs");
const RUSTDOC: &str = include_str!("../../support/rules-rustdoc.rs");
const PROBE: &str = include_str!("../../support/rules-entry.rs.in");
/// Selects the compile of the game binary that also emits the probe library. Stable, so a
/// repeat check of an unchanged game finds that compile fresh.
const MARKER: &str = "--cfg=thrum_rules_probe";

/// A windowless program made from the game's library: a few lines of `main` linked against it.
pub(crate) struct Program<'a> {
    /// Its name, and the folder a library lifted from a game's binary is kept in.
    pub(crate) name: &'a str,
    /// Its source, which reaches the game as `checked_game`.
    pub(crate) main: &'a str,
    /// Cargo options of the library's build.
    pub(crate) options: Vec<String>,
}

impl Program<'_> {
    pub(super) const fn rules() -> Self {
        Self {
            name: "rules-entry",
            main: PROBE,
            options: Vec::new(),
        }
    }
}

/// The target folder the probe's own Cargo steps use. A web game's probe is compiled for this
/// computer while the page is, so it works in a folder of its own.
fn probe_target(cargo: &Cargo<'_>) -> Result<PathBuf> {
    let target = Path::new(text(cargo.metadata, "target_directory")?);
    Ok(if cargo.web.is_some() {
        target.join("rules-web-probe")
    } else {
        target.to_owned()
    })
}

/// Wait for the folder that the probe's Cargo steps write into.
fn turn(cargo: &Cargo<'_>) -> Result<Turn> {
    Turn::wait(&probe_target(cargo)?.join("debug"))
}

/// Compile the actual game's rules and validate them on the host.
fn host_command(cargo: &Cargo<'_>, subcommand: &str) -> Result<(Command, Option<Set>)> {
    let mut command = cargo.command(subcommand);
    if cargo.web.is_some() {
        let folder = probe_target(cargo)?;
        command
            .env("CARGO_BUILD_BUILD_DIR", &folder)
            .arg("--target-dir")
            .arg(folder);
    }
    let set = cargo.use_engine(&mut command, None, Stage::Making)?;
    Ok((command, set))
}

/// Inspect the compiler's root items, including private items emitted by macros.
///
/// Rustdoc's JSON output is unstable, so only the rustdoc process that documents the game sees
/// `RUSTC_BOOTSTRAP`, through a stand-in rustdoc. Cargo's own environment keeps the game build's,
/// because build scripts such as `proc-macro2`'s rerun when that variable changes.
pub(super) fn check_root_name(
    cargo: &Cargo<'_>,
    target: &Value,
    root: &Path,
    work: &Path,
) -> Result<()> {
    let package = text(cargo.game, "name")?;
    let name = text(target, "name")?;
    let _turn = turn(cargo)?;
    let rustdoc = compile(&cargo.compiler, work, "rules-rustdoc", RUSTDOC, |_| {})?;
    let real = Path::new(&cargo.compiler).with_file_name("rustdoc");
    let real = if real.is_absolute() && real.is_file() {
        real.into_os_string()
    } else {
        "rustdoc".into()
    };
    let (mut command, set) = host_command(cargo, "rustdoc")?;
    cargo.assets.apply(&mut command);
    command
        .env("RUSTDOC", rustdoc)
        .env("THRUM_RULES_RUSTDOC", real)
        .env("THRUM_RULES_BOOTSTRAP", name.replace('-', "_"))
        .args(["--locked", "-p", package]);
    if has_kind(target, "bin") {
        command.args(["--bin", name]);
    } else {
        command.arg("--lib");
    }
    command.args([
        "--message-format=json",
        "--",
        "-Z",
        "unstable-options",
        "--output-format",
        "json",
        "--document-private-items",
        "--document-hidden-items",
    ]);
    // Cargo tells the compiler where the engine is, and not rustdoc.
    for search in set.iter().flat_map(Set::searches) {
        command.args(["-L", &search]);
    }
    messages(&mut command)?;
    let crate_name = name.replace('-', "_");
    let folder = probe_target(cargo)?.join("doc");
    let document = folder.join(format!("{crate_name}.json"));
    mark_documented(&folder.join(&crate_name), &document)?;
    let document: Value = serde_json::from_slice(&crate::fs::read(document)?)?;
    let index = &document["index"];
    let items = index[document["root"].to_string()]["inner"]["module"]["items"]
        .as_array()
        .ok_or("rustdoc did not report the game crate's root module")?;
    let mut rules_module = false;
    for id in items {
        let item = &index[id.to_string()];
        if item["name"] == "rules"
            && item["inner"].get("module").is_some()
            && std::mem::replace(&mut rules_module, true)
        {
            return Err(format!("{}: declare one rules module", root.display()).into());
        }
        if item["name"] == "rules"
            && ["function", "constant", "static"]
                .iter()
                .any(|key| item["inner"].get(*key).is_some())
        {
            let span = &item["span"];
            let location = match (span["filename"].as_str(), span["begin"][0].as_u64()) {
                (Some(path), Some(line)) => {
                    format!("{}:{line}", cargo.directory.join(path).display())
                }
                _ => root.display().to_string(),
            };
            return Err(format!(
                "{location}: root item rules conflicts with the rules module. Give it another name."
            )
            .into());
        }
    }
    Ok(())
}

/// Give Cargo the HTML index its record of the game's documentation looks for.
///
/// Cargo's stable channel has no JSON output, so its record of the documenting step names the
/// HTML index, which JSON output never writes, and it would document the game again on every check.
/// Cargo removes this folder before it documents the game, so a placeholder stamped with the JSON's
/// time is only ever there for JSON that matches it; an existing index, such as a real one, is kept.
fn mark_documented(folder: &Path, document: &Path) -> Result<()> {
    let index = folder.join("index.html");
    if !index.exists() {
        crate::fs::create_dir_all(folder)?;
        crate::fs::write(
            &index,
            "<!-- thrum check: this game was documented as JSON for its rules check. -->\n",
        )?;
    }
    let written = crate::fs::metadata(document)?.modified()?;
    let file = crate::fs::open_as(&index, crate::fs::File::options().write(true))?;
    if file.metadata()?.modified()? < written {
        file.set_modified(written)?;
    }
    Ok(())
}

/// Make the program, in a folder of its own inside `output`.
pub(crate) fn build(
    cargo: &Cargo<'_>,
    target: &Value,
    output: &Path,
    inputs: Option<&package::Inputs>,
    program: &Program<'_>,
) -> Result<own::Program> {
    let name = text(target, "name")?;
    let session = Session::new(output)?;
    let work = &session.0;
    // Until the link below has read what Cargo makes.
    let _turn = turn(cargo)?;
    // On Web a fresh launch has a second, host-side Cargo build. A
    // timestamp-preserving copy must refresh that probe as well as wasm.
    let inputs = inputs.filter(|_| cargo.web.is_some());
    let _package = inputs
        .and_then(|inputs| inputs.rules)
        .map(|key| package::refresh(cargo, &probe_target(cargo)?, key, false))
        .transpose()?;
    let command = |marker: Option<&str>| -> Result<Command> {
        let (mut command, _) = host_command(cargo, "rustc")?;
        cargo.assets.apply(&mut command);
        if let Some(inputs) = inputs {
            command.env_remove("THRUM_DEV_WEB_LIBRARY");
            warm::dev_inputs(cargo, &mut command, Some(&inputs.game));
        }
        command.args([
            "--locked",
            "-p",
            text(cargo.game, "name")?,
            "--message-format=json",
        ]);
        command.args(&program.options);
        if let Some(marker) = marker {
            command
                .env("THRUM_RULES_PROBE_CFG", marker)
                .args(["--bin", name, "--", marker]);
        } else {
            command.args(["--lib", "--crate-type", "rlib"]);
        }
        Ok(command)
    };
    let (artifacts, extra) = if has_kind(target, "bin") {
        // The same program serves every game, so macOS scans it once.
        let program_name = format!("rules-rustc-{}", &super::sha256(WRAPPER)[..12]);
        let wrapper = cargo.engine.programs()?.join(&program_name);
        engine::once(&wrapper, |file| {
            let made = compile(&cargo.compiler, work, &program_name, WRAPPER, |_| {})?;
            crate::fs::copy(made, file)?;
            Ok(())
        })?;
        // The library sits by the game's Cargo output, not the command's, so every command that
        // probes this game reads the one its last compile of the binary wrote.
        let library = probe_target(cargo)?
            .join(if program.name == "rules-entry" {
                "rules-probe"
            } else {
                program.name
            })
            .join(text(cargo.game, "name")?)
            .join(format!("lib{}.rlib", name.replace('-', "_")));
        crate::fs::create_dir_all(library.parent().ok_or("probe library has no folder")?)?;
        let own = cargo.engine.wrapper(cargo.directory).unwrap_or_default();
        let probe = |marker: &str| -> Result<Vec<Value>> {
            let mut command = command(Some(marker))?;
            command
                .env("RUSTC_WRAPPER", &wrapper)
                .env("THRUM_NEXT_WRAPPER", &own)
                .env("THRUM_RULES_PROBE_LIBRARY", &library);
            messages(&mut command)
        };
        let mut artifacts = probe(MARKER)?;
        if !current(&library) {
            // Cargo found the binary fresh, but this library is missing or older than its last
            // compile: compile it once more under a marker of this process's own.
            artifacts = probe(&format!(
                "--cfg=thrum_rules_probe=\"{}\"",
                std::process::id()
            ))?;
        }
        (artifacts, Some(library))
    } else {
        (messages(&mut command(None)?)?, None)
    };
    let mut links = BTreeSet::new();
    let set = cargo.engine_set(None, Stage::Making)?;
    links.extend(set.iter().flat_map(Set::searches));
    crate::editor::learn(cargo, set.as_ref(), &artifacts);
    let mut library = extra;
    for artifact in &artifacts {
        if artifact["reason"] == "build-script-executed" {
            links.extend(
                artifact["linked_paths"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned),
            );
        }
        if artifact["reason"] != "compiler-artifact" {
            continue;
        }
        for file in artifact["filenames"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let path = Path::new(file);
            if let Some(parent) = path.parent() {
                links.insert(format!("dependency={}", parent.display()));
            }
            if library.is_none()
                && artifact["package_id"] == cargo.game["id"]
                && artifact["target"]["name"] == name
                && path.extension().is_some_and(|ext| ext == "rlib")
            {
                library = Some(path.to_owned());
            }
        }
    }
    let library = library.ok_or("Cargo did not produce the game's library")?;
    let made = compile_or(
        &cargo.compiler,
        work,
        program.name,
        program.main,
        |command| {
            command
                .arg("--extern")
                .arg(format!("checked_game={}", library.display()));
            for path in links {
                command.args(["-L", &path]);
            }
        },
        |errors| no_game(errors, name, Path::new(text(target, "src_path").ok()?)),
    )?;
    Ok(own::Program::new(made, session))
}

/// Whether the probe library was written by the last compile of the game binary it records.
fn current(library: &Path) -> bool {
    let unit = library.with_extension("unit");
    let modified = |path: &Path| {
        crate::fs::metadata(path)
            .and_then(|data| data.modified())
            .ok()
    };
    crate::fs::read_to_string(unit).is_ok_and(|binary| {
        matches!(
            (modified(library), modified(Path::new(binary.trim_end()))),
            (Some(library), Some(binary)) if library >= binary
        )
    })
}

/// Run the probe for the game's own answer, and what it noted for the maker on the way.
pub(super) fn run(
    cargo: &Cargo<'_>,
    probe: &Path,
    ask: Option<&str>,
) -> Result<(String, Vec<String>)> {
    let mut command = Command::new(probe);
    command.current_dir(cargo.directory);
    cargo.assets.apply(&mut command);
    command.args(ask);
    let folder = probe.parent().ok_or("the probe has no folder")?;
    let output = crate::starts::run(&mut command, cargo, folder)?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim_end()
            .to_owned()
            .into());
    }
    Ok((String::from_utf8(output.stdout)?, notes(&output.stderr)))
}

/// The lines a starting game wrote for its maker: what nothing in it uses.
pub(crate) fn notes(stderr: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("note: "))
        .map(str::to_owned)
        .collect()
}

fn compile(
    compiler: &std::ffi::OsStr,
    work: &Path,
    name: &str,
    text: &str,
    arguments: impl FnOnce(&mut Command),
) -> Result<PathBuf> {
    compile_or(compiler, work, name, text, arguments, |_| None)
}

/// What to say of a game that the tools cannot call, from what the compiler said of their call.
fn no_game(errors: &str, name: &str, root: &Path) -> Option<String> {
    let missing = errors.contains("cannot find function `game` in crate `checked_game`");
    let private = errors.contains("function `game` is private");
    let found = if missing {
        "has none"
    } else if private {
        "keeps `fn game()` to itself"
    } else {
        return None;
    };
    let library = name.replace('-', "_");
    Some(format!(
        "{}: every tool starts a game from its `pub fn game()`, and this one {found}. Make the game in src/lib.rs, with the modules main.rs has now:\n\n    use thrum::prelude::*;\n\n    pub fn game() -> Game {{\n        Game::new(\"{name}\")\n    }}\n\nand run it from src/main.rs:\n\n    fn main() -> thrum::Result {{\n        {library}::game().run()\n    }}\n",
        root.display()
    ))
}

/// Compile one of the tool's own programs. `refusal` reads the compiler's errors for a better word.
fn compile_or(
    compiler: &std::ffi::OsStr,
    work: &Path,
    name: &str,
    text: &str,
    arguments: impl FnOnce(&mut Command),
    refusal: impl FnOnce(&str) -> Option<String>,
) -> Result<PathBuf> {
    let output = work.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let mut command = Command::new(compiler);
    command
        .current_dir(work)
        .args([
            "--edition=2024",
            "--crate-name",
            &name.replace('-', "_"),
            "-o",
        ])
        .arg(&output)
        // The MCP process owns stdout, including when a compiler wrapper
        // prints a banner while it builds the expansion helper.
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .stdin(Stdio::piped());
    arguments(&mut command);
    let mut child = command.arg("-").start()?;
    child
        .stdin
        .take()
        .ok_or("rustc has no stdin")?
        .write_all(text.as_bytes())?;
    let done = child.wait_with_output()?;
    if !done.status.success() {
        if let Some(refusal) = refusal(&String::from_utf8_lossy(&done.stderr)) {
            return Err(refusal.into());
        }
        std::io::stderr().write_all(&done.stderr)?;
        return Err(format!("rustc could not compile {name}").into());
    }
    Ok(output)
}

pub(crate) fn messages(command: &mut Command) -> Result<Vec<Value>> {
    messages_or(command, |_, message| message.into())
}

/// Run a Cargo build for its messages. `refuse` makes the error from those of a failed build and
/// the text a person would read.
pub(crate) fn messages_or(
    command: &mut Command,
    refuse: impl FnOnce(&[Value], String) -> Box<dyn std::error::Error>,
) -> Result<Vec<Value>> {
    let output = super::without_network(command)?;
    let messages: Vec<Value> = output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(serde_json::from_slice)
        .collect::<std::result::Result<_, _>>()?;
    if !output.status.success() {
        let rendered: String = messages
            .iter()
            .filter_map(|message| message["message"]["rendered"].as_str())
            .collect();
        let message = if rendered.is_empty() {
            String::from_utf8_lossy(&output.stderr).into_owned()
        } else {
            rendered
        };
        if message.trim().is_empty() {
            let action = command
                .get_args()
                .next()
                .unwrap_or_default()
                .to_string_lossy();
            return Err(format!(
                "cargo {action} failed without diagnostics ({})",
                output.status
            )
            .into());
        }
        return Err(refuse(&messages, message));
    }
    remove_old_objects(&messages);
    Ok(messages)
}

/// Remove the object files that a build left behind when it made the same crates again.
fn remove_old_objects(messages: &[Value]) {
    let made = messages.iter().filter(|message| message["fresh"] == false);
    let files = made.filter_map(|message| message["filenames"][0].as_str());
    // Only incremental builds leave any, and Cargo keeps what those need in the same folder.
    let profiles: BTreeSet<_> = files
        .filter_map(|file| {
            let mut folders = Path::new(file).ancestors();
            folders.find(|folder| folder.join("incremental").is_dir())
        })
        .collect();
    for profile in profiles {
        engine::remove_old_objects(profile);
    }
}

#[cfg(test)]
mod tests {
    use super::{Path, compile_or, no_game};
    use crate::fs::{self, Run as _};

    /// The words are the compiler's, so ask it.
    #[test]
    fn a_game_the_tools_cannot_call_is_told_what_to_write() {
        let scratch = thrum_test_support::Scratch::new("no-game");
        let work = scratch.path();
        let library = work.join("libchecked_game.rlib");
        for (source, found) in [
            ("fn main() {}", "this one has none"),
            ("fn game() {}", "this one keeps `fn game()` to itself"),
        ] {
            fs::write(work.join("game.rs"), source).unwrap();
            let mut rustc = std::process::Command::new("rustc");
            rustc
                .current_dir(work)
                .args(["--crate-name=checked_game", "--crate-type=rlib", "game.rs"])
                .args(["--cap-lints=allow", "-o"])
                .arg(&library);
            assert!(rustc.run_and_read().unwrap().status.success());
            let made = compile_or(
                "rustc".as_ref(),
                work,
                "entry",
                "fn main() { checked_game::game(); }",
                |command| {
                    command
                        .arg("--extern")
                        .arg(format!("checked_game={}", library.display()));
                },
                |errors| no_game(errors, "moon-hop", Path::new("src/main.rs")),
            );
            let told = made.unwrap_err().to_string();
            assert!(told.contains(found), "{told}");
            assert!(told.contains("pub fn game() -> Game {"), "{told}");
            assert!(told.contains("moon_hop::game().run()"), "{told}");
        }
    }
}
