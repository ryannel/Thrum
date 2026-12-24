//! The windowless program that plays a game's trials.

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use serde_json::Value;
use thrum_playtest::{
    Runner,
    protocol::{MARK, Offered, Settings},
};

use crate::{
    Result,
    rules::{self, Cargo, probe, warm},
};

const MAIN: &str = include_str!("../../support/playtest-entry.rs.in");

/// Build the game's worker from its checked rules, with the SDK's development parts in it.
pub(super) fn worker(cargo: &Cargo<'_>, output: &Path) -> Result<PathBuf> {
    let work = output.join("playtest");
    std::fs::create_dir_all(&work)?;
    // A trial runs the game's rules far more often than they are compiled. Debug assertions and
    // overflow checks stay, so a play breaks where the running game would.
    let rules = cargo.rules_package()?.map(|(_, package)| package);
    let own = [Some(cargo.game), rules].into_iter().flatten();
    let options = own
        .filter_map(|package| package["id"].as_str())
        .flat_map(|id| {
            let option = format!("profile.dev.package.{id:?}.opt-level=2");
            ["--config".to_owned(), option]
        })
        .collect();
    let program = probe::Program {
        name: "playtest-entry",
        main: MAIN,
        options,
    };
    warm::start(
        cargo,
        output,
        || probe::build(cargo, rules::target(cargo.game)?, &work, None, &program),
        |worker, pass| ask(cargo, worker, "check", &pass.to_string()).map(drop),
    )
}

/// Ask the game what it has to play, and what each of these settings comes to in it.
pub(super) fn offered(cargo: &Cargo<'_>, worker: &Path, settings: &[Settings]) -> Result<Offered> {
    let told = ask(cargo, worker, "offer", &serde_json::to_string(settings)?)?;
    let line = told.lines().find_map(|line| line.strip_prefix(MARK));
    Ok(serde_json::from_str(
        line.ok_or("the game did not say what it has to play")?,
    )?)
}

/// The runner of this worker's plays.
pub(super) fn runner(
    cargo: &Cargo<'_>,
    worker: &Path,
    rules: &str,
    workers: usize,
    stuck_after: Duration,
) -> Runner {
    let mut command = Command::new(worker);
    cargo.assets.apply(&mut command);
    let mut environment: Vec<_> = command
        .get_envs()
        .filter_map(|(name, value)| Some((name.to_str()?.into(), value?.to_str()?.into())))
        .collect();
    // One play uses one core, and there is a worker for each.
    environment.push(("RAYON_NUM_THREADS".to_owned(), "1".to_owned()));
    Runner {
        program: worker.to_owned(),
        arguments: vec!["play".to_owned()],
        environment,
        directory: cargo.directory.to_owned(),
        workers,
        stuck_after,
        rules: rules.to_owned(),
    }
}

fn ask(cargo: &Cargo<'_>, worker: &Path, part: &str, input: &str) -> Result<String> {
    let mut command = Command::new(worker);
    cargo.assets.apply(&mut command);
    let output = command
        .current_dir(cargo.directory)
        .args([part, input])
        .output()?;
    if !output.status.success() {
        let why = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if why.is_empty() {
            format!("the game's playtest program ended with {}", output.status).into()
        } else {
            why.into()
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The folder a scenario's recordings are kept in, inside the game's build folder.
pub(super) fn kept(cargo: &Cargo<'_>, scenario: &str) -> Result<PathBuf> {
    let target = cargo.metadata["target_directory"]
        .as_str()
        .ok_or("Cargo metadata omitted target_directory")?;
    Ok(Path::new(target).join("playtest").join(scenario))
}

/// A setting's value as a person writes it.
pub(super) fn written(value: &Value) -> String {
    match value.as_f64() {
        // Settings are single precision, so 0.1 comes back as 0.10000000149011612.
        #[expect(clippy::cast_possible_truncation, reason = "a setting is an f32")]
        Some(number) => format!("{}", number as f32),
        None => value.to_string(),
    }
}
