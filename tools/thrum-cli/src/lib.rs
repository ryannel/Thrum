//! Pipeline shared by the installed command and the repository's existing Cargo alias.

use std::{
    io::{self, Write},
    path::Path,
    process::{Command, ExitCode},
};

mod args;
mod catalog;
mod launch;
mod rules;
mod source;
mod template;

use args::{Action, GameCommand, Mode};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Dispatch the installed command or the checkout's legacy alias.
pub fn entry(input: impl IntoIterator<Item = String>, legacy: Option<&Path>) -> ExitCode {
    let action = match args::parse(input, legacy.is_some()) {
        Ok(action) => action,
        Err(error) => return fail(&error, false),
    };
    let json = matches!(&action, Action::Game(game) if game.json);
    let result: Result<()> = match action {
        Action::Help => writeln!(io::stdout().lock(), "{}", args::USAGE).map_err(Into::into),
        Action::Version => writeln!(
            io::stdout().lock(),
            "thrum {} ({})",
            source::VERSION,
            source::REVISION
        )
        .map_err(Into::into),
        Action::New { folder, template } => {
            template::create(&folder, &template).map_err(Into::into)
        }
        Action::Game(game) => std::env::current_dir()
            .map_err(Into::into)
            .and_then(|directory| dispatch(&directory, game, legacy)),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&error.to_string(), json),
    }
}

fn fail(error: &str, json: bool) -> ExitCode {
    if json {
        let document = serde_json::from_str::<serde_json::Value>(error)
            .unwrap_or_else(|_| serde_json::json!({"reason": "startup-refused", "message": error}));
        let _reported = writeln!(io::stdout().lock(), "{document}");
    } else {
        let _reported = writeln!(io::stderr().lock(), "thrum: {error}");
    }
    ExitCode::FAILURE
}

fn dispatch(directory: &Path, command: GameCommand, legacy: Option<&Path>) -> Result<()> {
    let mut cargo = Command::new("cargo");
    cargo
        .args(["metadata", "--format-version", "1"])
        .current_dir(directory);
    if legacy.is_some() {
        cargo.args(["--locked", "--offline"]);
    } else if directory.join("Cargo.lock").is_file() {
        cargo.arg("--locked");
    }
    let output = cargo.output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()
            .into());
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let game = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|game| {
            game["manifest_path"]
                .as_str()
                .and_then(|path| Path::new(path).parent())
                == Some(directory)
        })
        .ok_or("run this command from the game folder")?;
    source::require_match(&metadata, game, legacy)?;
    let compiler = rules::compiler();
    if command.mode == Mode::Web {
        launch::web::prerequisites(&compiler)?;
    }
    let output = Path::new(rules::text(&metadata, "target_directory")?)
        .join("sdk")
        .join(rules::text(game, "name")?);
    let assets = catalog::Assets::prepare(
        directory,
        output.clone(),
        command.mode == Mode::Check,
        command.json,
        legacy.and_then(|_| std::env::var_os("THRUM_PROOF_ASSETS")),
    )?;
    let cargo = rules::Cargo {
        directory,
        game,
        metadata: &metadata,
        assets: &assets,
        offline: legacy.is_some(),
        compiler,
    };
    let digest = rules::check(&cargo, &output)?;
    if command.mode == Mode::Check {
        if command.json {
            let response =
                serde_json::json!({"reason": "rules-check", "digest": digest, "success": true});
            writeln!(io::stdout().lock(), "{response}")?;
        } else {
            writeln!(io::stdout().lock(), "Checked rules {digest}")?;
        }
        Ok(())
    } else {
        launch::run(&cargo, &command, &output, &digest)
    }
}

/// Test the installed tool's syntax without running a command.
#[doc(hidden)]
pub fn accepts_command(input: impl IntoIterator<Item = String>) -> bool {
    args::parse(input, false).is_ok()
}
