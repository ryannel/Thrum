//! `thrum playtest --explore`: let a player nobody wrote search the game, and tell what it found.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use thrum_playtest::explore::{Ask, Explored, Kept, Said};

use super::{
    build, map,
    run::{Request, bad},
};
use crate::{
    ProcessEnvironment, Result,
    args::{GameCommand, Mode},
    catalog, fs, prepared_game,
};

/// Ticks a search plays when nobody says how many.
pub(super) const TICKS: u64 = 3_000_000;
/// Seconds after which a search stops, however few ticks it played. A report that the clock cut
/// short does not repeat, so this is far more than a computer needs that does nothing else.
const SECONDS: f64 = 120.0;
/// What a search is asked for beside what every playtest is.
pub(super) struct Search {
    pub(super) seed: u64,
    pub(super) ticks: u64,
    pub(super) goal: Option<String>,
}

impl Search {
    /// Read a call of the tool, if it asks for a search.
    pub(super) fn read(given: &Value) -> Result<Option<Self>> {
        if given["explore"] != json!(true) {
            for alone in ["ticks", "goal"] {
                if !given[alone].is_null() {
                    return Err(bad(alone, "is for a search. Ask for it with `explore`"));
                }
            }
            return Ok(None);
        }
        for other in ["seeds", "compare", "watch", "watch_from"] {
            if !given[other].is_null() {
                return Err(bad(
                    other,
                    "is for the plays of a scenario, and `explore` searches",
                ));
            }
        }
        let goal = given["goal"].as_str().map(str::trim);
        if goal.is_some_and(|goal| {
            goal.split('=')
                .next()
                .is_none_or(|word| word.trim().is_empty())
        }) {
            return Err(bad(
                "goal",
                "names a word of the game, as in `phase=Cleared` or `Climb.lit`",
            ));
        }
        Ok(Some(Self {
            seed: given["first_seed"].as_u64().unwrap_or(0),
            ticks: given["ticks"].as_u64().unwrap_or(TICKS),
            goal: goal.map(str::to_owned),
        }))
    }
}

/// Build the game, search it and draw what was found. Says how many seconds the search took.
pub(super) fn search(
    directory: &Path,
    environment: &ProcessEnvironment,
    request: &Request,
    search: &Search,
    json: bool,
    told: &dyn Fn(&str),
) -> Result<(Explored, f64)> {
    let command = GameCommand {
        mode: Mode::Check,
        mcp: true,
        json,
        ..GameCommand::default()
    };
    told("building");
    prepared_game(directory, &command, None, environment, |cargo, output| {
        let worker = build::worker(cargo, output)?;
        let settings = [request.settings.clone()];
        let offered = build::offered(cargo, &worker, &settings)?;
        if let Some(asked) = &request.scenario {
            super::run::known(&offered, asked)?;
        }
        let folder = build::target(cargo)?.join("explore");
        fs::create_dir_all(&folder)?;
        let _alone = alone(&folder)?;
        let version = version(directory, &offered.rules)?;
        let before = put_aside(&folder, &version)?;
        let ask = Ask {
            version,
            seed: search.seed,
            ticks: search.ticks,
            seconds: SECONDS,
            settings: request.settings.clone(),
            scenario: request.scenario.clone(),
            goal: search.goal.clone(),
            jobs: request.workers,
            stuck_after: request.stuck_after.as_secs_f64(),
            skip: Vec::new(),
            slowly: None,
            until: None,
            folder: folder.clone(),
            before,
        };
        let runner = build::runner(
            cargo,
            &worker,
            &offered.rules,
            request.workers,
            request.stuck_after,
        );
        let started = std::time::Instant::now();
        let last = std::cell::Cell::new(started);
        let mut explored = runner.search(ask, |said| {
            if let Said::Far { ticks, places } = said
                && last.get().elapsed().as_secs() >= 2
            {
                last.set(std::time::Instant::now());
                let took = started.elapsed().as_secs_f64();
                told(&format!("{ticks} ticks, {places} places, {took:.0} s"));
            }
        })?;
        let took = started.elapsed().as_secs_f64();
        for index in 0..explored.levels.len() {
            let file = folder.join(format!("map-{}.png", index + 1));
            map::draw(&explored, index)
                .save(&file)
                .map_err(|why| format!("{}: {why}", file.display()))?;
            explored.levels[index].map = Some(file);
        }
        fs::write(folder.join("report.json"), serde_json::to_vec(&explored)?)?;
        Ok((explored, took))
    })
}

/// What tells this version of the game from another: its rules, and its content, since most edits
/// of a level are no edit of a rule. A large file counts by its size, because art is no part of
/// what a search sees.
fn version(directory: &Path, rules: &str) -> Result<String> {
    const LARGE: u64 = 1 << 20;
    let mut digest = Sha256::new();
    digest.update(rules);
    let assets = directory.join("assets");
    for file in catalog::files(&assets)? {
        let name = file.strip_prefix(&assets).unwrap_or(&file);
        digest.update(name.to_string_lossy().as_bytes());
        let size = fs::metadata(&file)?.len();
        digest.update(size.to_le_bytes());
        if size < LARGE {
            digest.update(fs::read(&file)?);
        }
    }
    let digest = format!("{:x}", digest.finalize());
    Ok(digest[..12].to_owned())
}

/// Hold this folder until the search is over. Two at once would write each other's plays.
fn alone(folder: &Path) -> Result<std::fs::File> {
    let lock = fs::create(folder.join("lock"))?;
    match lock.try_lock() {
        Ok(()) => Ok(lock),
        Err(std::fs::TryLockError::WouldBlock) => Err(
            "another search of this game is running, and each writes its plays and maps to target/explore. Ask again when that one is done"
                .into(),
        ),
        Err(std::fs::TryLockError::Error(why)) => Err(why.into()),
    }
}

/// Clear the last search's pictures and plays, and put aside what it found if it was of another
/// version. Gives back what this search is to be compared with.
fn put_aside(folder: &Path, version: &str) -> Result<Option<PathBuf>> {
    let (last, before) = (folder.join("kept.json"), folder.join("before.json"));
    let read = fs::read(&last).ok();
    let kept = read.and_then(|read| serde_json::from_slice::<Kept>(&read).ok());
    // One that cannot be read is put aside too, so that the search can say so.
    if last.exists() && kept.is_none_or(|kept| kept.version != version) {
        fs::rename(&last, &before)?;
    }
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|kind| kind == "thrum-rec" || kind == "png")
        {
            fs::remove_file(&path)?;
        }
    }
    Ok(before.exists().then_some(before))
}

/// The report without what is only there to be drawn, which is long.
pub(super) fn document(explored: &Explored, directory: &Path) -> Result<Value> {
    let mut document = serde_json::to_value(explored)?;
    for level in document["levels"].as_array_mut().into_iter().flatten() {
        let Some(level) = level.as_object_mut() else {
            continue;
        };
        let places = level.remove("places");
        level.insert(
            "places".into(),
            places
                .map_or(0, |p| p.as_array().map_or(0, Vec::len))
                .into(),
        );
        for drawn in ["solid", "ground", "unreached"] {
            level.remove(drawn);
        }
        let things = level["things"].as_array_mut().into_iter().flatten();
        let left: Vec<_> = things
            .filter(|thing| thing["reached"] == false)
            .map(Value::take)
            .collect();
        level.insert("things_not_reached".into(), left.into());
        level.remove("things");
    }
    shorten(&mut document, directory);
    Ok(document)
}

/// Write files as this folder names them.
fn shorten(value: &mut Value, directory: &Path) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(|item| shorten(item, directory)),
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|field| shorten(field, directory)),
        Value::String(text) => {
            if let Ok(short) = Path::new(text.as_str()).strip_prefix(directory) {
                *text = short.display().to_string();
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{alone, fs};

    #[test]
    fn a_second_search_of_a_game_is_refused_while_the_first_runs() {
        let name = format!("thrum-explore-alone-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        let first = alone(&folder).unwrap();
        let why = alone(&folder).unwrap_err().to_string();
        assert!(why.contains("another search of this game is running"));
        drop(first);
        assert!(alone(&folder).is_ok());
        fs::remove_dir_all(&folder).unwrap();
    }
}
