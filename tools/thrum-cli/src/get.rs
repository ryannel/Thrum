//! What brings the engine to a game: `thrum get`, and `thrum new` with an engine that arrives compiled.

use std::{
    io,
    path::{Path, PathBuf},
    process::ExitCode,
    thread,
};

use serde_json::json;

use crate::{
    ProcessEnvironment, Result,
    args::{GameCommand, Mode, take_format},
    command_table::{CliContext, CliEntry, FORMAT},
    editor,
    engine::{self, Stage, parts},
    fs, metadata, rules, source,
};

/// Fetch the engine of a game that was just made, draw the game with it and return the picture. The
/// engine for the game's players follows by itself, while somebody plays. None is an engine that does
/// not arrive compiled, which takes minutes to compile and so waits for a command that needs it.
pub(crate) fn first_picture(
    folder: &Path,
    environment: &ProcessEnvironment,
) -> Result<Option<PathBuf>> {
    let release = source::released().filter(|_| !environment.engine.compiles_here());
    let sets = release.and_then(parts::of_this_computer);
    let Some((release, [making, _])) = release.zip(sets) else {
        return Ok(None);
    };
    let folder = &fs::canonicalize(folder)?;
    // Without rustup there may be no use for the engine, which the build then says.
    if parts::rustup() {
        thread::scope(|scope| {
            // It installs the compiler meanwhile, if that is missing.
            scope.spawn(|| {
                rules::compiler(environment.rustc.clone(), folder)
                    .map(drop)
                    .ok()
            });
            parts::fetch(release, &making)
        })?;
    }
    let picture = folder.join("target/first.png");
    fs::create_dir_all(folder.join("target"))?;
    let shot = GameCommand {
        mode: Mode::Shot,
        game_args: vec!["--thrum-shot".to_owned(), picture.display().to_string()],
        shot: Some(picture.clone()),
        ..GameCommand::default()
    };
    crate::dispatch(folder, &shot, None, environment, &mut io::sink())?;
    // Whatever needs the rest fetches it, if this cannot.
    engine::behind(&environment.engine.started_as()?, &["get"], folder)?;
    Ok(Some(picture))
}

pub(crate) fn command() -> (&'static str, CliEntry) {
    let entry = CliEntry::new(
        "Bring the engine this game names, for making the game and for its players, and describe the game for an editor. Other commands bring what they need by themselves.",
        &[FORMAT],
        &["thrum get [--message-format text|json]"],
        |context, _| match get(context) {
            Ok(code) => code,
            Err(error) => context.refuse(error.as_ref()),
        },
    );
    let entry = entry.with_validator(|words| match &take_format(words.to_vec())?[..] {
        [] => Ok(()),
        [other, ..] => Err(format!("unexpected argument {other}")),
    });
    ("get", entry)
}

fn get(context: &mut CliContext<'_>) -> Result<ExitCode> {
    let mut folders = Vec::new();
    if metadata::game_folder(context.directory).is_ok() {
        editor::with_game(context.directory, context.environment, |cargo| {
            let mut have = |stage| -> Result<()> {
                let set = cargo.engine_set(None, stage)?;
                folders.extend(set.map(|set| set.folder));
                Ok(())
            };
            have(Stage::Making)?;
            // What the game's other crates need an editor to know comes from compiling them. Whether
            // the game itself compiles is not asked here.
            editor::check(cargo, &mut io::sink())?;
            // A release brings none that ends on a panic, and this then says so and stops.
            have(Stage::Shipping)
        })?;
    } else if let Some(release) = source::released()
        && let Some(sets) = parts::of_this_computer(release)
    {
        for name in sets {
            parts::fetch(release, &name)?;
            folders.push(release.folder.join("parts").join(name));
        }
    } else {
        metadata::game_folder(context.directory)?;
    }
    let version = source::VERSION;
    let text = format!("The engine {version} is here, for this game and for its players.");
    Ok(context.answer(&json!({"version": version, "engines": folders}), &text))
}
