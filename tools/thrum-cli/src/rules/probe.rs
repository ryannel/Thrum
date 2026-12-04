use std::{
    collections::BTreeSet,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde_json::Value;

use super::{Cargo, Result, has_kind, text};

const WRAPPER: &str = include_str!("../../support/rules-rustc.rs");
const PROBE: &str = include_str!("../../support/rules-entry.rs.in");

fn host_command(cargo: &Cargo<'_>, subcommand: &str) -> Command {
    let mut command = cargo.command(subcommand);
    // Compile the actual game's rules and validate them on the host. A web
    // game's Metal feature must not require patched crates for this helper.
    if cargo.web {
        command.env("THRUM_WEB_RULES_PROBE", "1");
    }
    command
}

/// Inspect the compiler's root items, including private items emitted by macros.
pub(super) fn check_root_name(cargo: &Cargo<'_>, target: &Value, root: &Path) -> Result<()> {
    let package = text(cargo.game, "name")?;
    let name = text(target, "name")?;
    let mut command = host_command(cargo, "rustdoc");
    cargo.assets.apply(&mut command);
    command
        .env("RUSTC_BOOTSTRAP", name.replace('-', "_"))
        .args(["--locked", "-p", package]);
    if has_kind(target, "bin") {
        command.args(["--bin", name]);
    } else {
        command.arg("--lib");
    }
    let output = command
        .args([
            "--",
            "-Z",
            "unstable-options",
            "--output-format",
            "json",
            "--document-private-items",
            "--document-hidden-items",
        ])
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim_end()
            .to_owned()
            .into());
    }
    let document = Path::new(text(cargo.metadata, "target_directory")?)
        .join("doc")
        .join(format!("{}.json", name.replace('-', "_")));
    let document: Value = serde_json::from_slice(&std::fs::read(document)?)?;
    let index = &document["index"];
    let items = index[document["root"].to_string()]["inner"]["module"]["items"]
        .as_array()
        .ok_or("rustdoc did not report the game crate's root module")?;
    for id in items {
        let item = &index[id.to_string()];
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

pub(super) fn build(cargo: &Cargo<'_>, target: &Value, work: &Path) -> Result<PathBuf> {
    let name = text(target, "name")?;
    let mut command = host_command(cargo, "rustc");
    cargo.assets.apply(&mut command);
    command.args([
        "--locked",
        "-p",
        text(cargo.game, "name")?,
        "--message-format=json",
    ]);
    let mut extra = None;
    let rustc = &cargo.compiler;
    if has_kind(target, "bin") {
        let wrapper = compile(rustc, work, "rules-rustc", WRAPPER, |_| {})?;
        let library = work.join(format!("lib{}.rlib", name.replace('-', "_")));
        let marker = format!("--cfg=thrum_rules_probe=\"{}\"", std::process::id());
        command
            .env("RUSTC_WRAPPER", wrapper)
            .env("THRUM_RULES_PROBE_CFG", &marker)
            .env("THRUM_RULES_PROBE_LIBRARY", &library)
            .args(["--bin", name, "--", &marker]);
        extra = Some(library);
    } else {
        command.args(["--lib", "--crate-type", "rlib"]);
    }
    let artifacts = messages(&mut command)?;
    let mut links = BTreeSet::new();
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
    let library = library.ok_or("Cargo did not produce the rules probe library")?;
    compile(rustc, work, "rules-entry", PROBE, |command| {
        command
            .arg("--extern")
            .arg(format!("checked_game={}", library.display()));
        for path in links {
            command.args(["-L", &path]);
        }
    })
}

pub(super) fn run(cargo: &Cargo<'_>, probe: &Path, validate: bool) -> Result<String> {
    let mut command = Command::new(probe);
    command.current_dir(cargo.directory);
    cargo.assets.apply(&mut command);
    if validate {
        command.arg("validate");
    }
    let output = command.output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim_end()
            .to_owned()
            .into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn compile(
    compiler: &std::ffi::OsStr,
    work: &Path,
    name: &str,
    text: &str,
    arguments: impl FnOnce(&mut Command),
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
        .stdin(Stdio::piped());
    arguments(&mut command);
    let mut child = command.arg("-").spawn()?;
    child
        .stdin
        .take()
        .ok_or("rustc has no stdin")?
        .write_all(text.as_bytes())?;
    if !child.wait()?.success() {
        return Err(format!("rustc could not compile {name}").into());
    }
    Ok(output)
}

pub(crate) fn messages(command: &mut Command) -> Result<Vec<Value>> {
    let output = command.output()?;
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
        return Err(if rendered.is_empty() {
            String::from_utf8_lossy(&output.stderr).into_owned()
        } else {
            rendered
        }
        .into());
    }
    Ok(messages)
}
