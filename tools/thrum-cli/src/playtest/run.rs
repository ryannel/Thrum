//! One playtest: build the worker, play every seed under every variant, and record the seeds worth
//! watching.

use std::{
    fs,
    io::{BufRead as _, BufReader},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde_json::Value;
use thrum_playtest::{
    LookAt, Report, Runner,
    protocol::{FailureKind, Offered, Play, Record, Settings, Trial},
};

use super::{build, watch::Watched};
use crate::{
    ProcessEnvironment, Result,
    args::{GameCommand, Mode},
    prepared_game,
    refusal::{Refusal, nearest},
    rules::Cargo,
};

/// The most variants one playtest compares.
const MOST_VARIANTS: usize = 12;
/// Seeds played when nobody says how many.
pub(super) const SEEDS: u64 = 1_000;
/// How long a tick may take, in seconds, before its play is stopped.
pub(super) const STUCK_AFTER: f64 = 10.0;

/// What a playtest was asked for.
pub(super) struct Request {
    pub(super) scenario: Option<String>,
    pub(super) first_seed: u64,
    pub(super) seeds: usize,
    /// Settings every variant has.
    pub(super) settings: Settings,
    /// Settings to compare, each with its values.
    pub(super) compare: Vec<(String, Vec<Value>)>,
    pub(super) workers: usize,
    pub(super) stuck_after: Duration,
    /// One seed to watch in place of the many.
    pub(super) watch: Option<u64>,
    /// The tick to watch it from.
    pub(super) watch_from: Option<u64>,
}

impl Request {
    /// Read a call of the tool, whose shape has been checked.
    pub(super) fn read(given: &Value) -> Result<Self> {
        let stuck_after = given["stuck_after"].as_f64().unwrap_or(STUCK_AFTER);
        let object = |key: &str| given[key].as_object().into_iter().flatten();
        let compare: Vec<_> = object("compare")
            .map(|(key, values)| {
                let values = values
                    .as_array()
                    .map_or_else(|| vec![values.clone()], Vec::clone);
                (key.clone(), values)
            })
            .collect();
        if let Some((key, _)) = compare
            .iter()
            .find(|(key, _)| !given["settings"][key].is_null())
        {
            return Err(bad("compare", format!("`{key}` is also in `settings`")));
        }
        if let Some((key, _)) = compare.iter().find(|(_, values)| values.is_empty()) {
            return Err(bad("compare", format!("gives `{key}` no value to compare")));
        }
        let first_seed = given["first_seed"].as_u64().unwrap_or(0);
        let seeds = given["seeds"].as_u64().unwrap_or(SEEDS);
        if first_seed.checked_add(seeds.saturating_sub(1)).is_none() {
            let why = format!(
                "is too large for {seeds} seeds. The largest seed is {}",
                u64::MAX
            );
            return Err(bad("first_seed", why));
        }
        if given["watch"].is_null() && !given["watch_from"].is_null() {
            return Err(bad("watch_from", "needs a seed to `watch`"));
        }
        Ok(Self {
            scenario: given["scenario"].as_str().map(str::to_owned),
            first_seed,
            seeds: usize::try_from(seeds)?,
            settings: object("settings")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            compare,
            workers: match given["jobs"].as_u64() {
                Some(jobs) => usize::try_from(jobs)?,
                None => std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
            },
            stuck_after: Duration::try_from_secs_f64(stuck_after)?,
            watch: given["watch"].as_u64(),
            watch_from: given["watch_from"].as_u64(),
        })
    }

    /// Every combination of the compared values, the game's own value first where only one is given.
    pub(super) fn variants(&self) -> Result<Vec<Settings>> {
        let mut variants = vec![self.settings.clone()];
        for (key, values) in &self.compare {
            let own = (values.len() == 1).then_some(None);
            let ways: Vec<Option<&Value>> =
                own.into_iter().chain(values.iter().map(Some)).collect();
            variants = variants
                .iter()
                .flat_map(|variant| {
                    ways.iter().map(|way| {
                        let mut variant = variant.clone();
                        if let Some(value) = way {
                            variant.insert(key.clone(), (*value).clone());
                        }
                        variant
                    })
                })
                .collect();
        }
        if variants.len() > MOST_VARIANTS {
            let why = format!(
                "makes {} variants, and a playtest compares up to {MOST_VARIANTS}",
                variants.len()
            );
            return Err(bad("compare", why));
        }
        Ok(variants)
    }

    /// What sets a variant apart: the compared settings, or else every setting it was given.
    pub(super) fn name(&self, settings: &Settings, defaults: &Settings) -> String {
        let keys: Vec<&String> = if self.compare.is_empty() {
            settings.keys().collect()
        } else {
            self.compare.iter().map(|(key, _)| key).collect()
        };
        let told = keys.iter().filter_map(|key| {
            let value = settings.get(*key).or_else(|| defaults.get(*key))?;
            Some(format!("{key}={}", build::written(value)))
        });
        let told: Vec<_> = told.collect();
        if told.is_empty() {
            "as it is".to_owned()
        } else {
            told.join(" ")
        }
    }
}

pub(super) fn bad(field: &'static str, why: impl std::fmt::Display) -> Box<dyn std::error::Error> {
    Refusal::new("invalid-arguments", format!("playtest: `{field}` {why}"))
        .with("tool", "playtest")
        .with("field", field)
        .into()
}

/// A game ready to play trials.
pub(super) struct Ready<'a> {
    pub(super) cargo: &'a Cargo<'a>,
    pub(super) worker: PathBuf,
    pub(super) offered: Offered,
    pub(super) scenario: String,
    /// What to call each variant. Its settings are `offered`'s at the same place.
    pub(super) names: Vec<String>,
}

/// What a playtest answers with: the scenarios there are, or what one of them found.
pub(super) enum Found {
    Scenarios(Offered),
    Played(Box<Report>, Duration),
    Watched(Watched),
}

/// Build the game's worker and settle what is asked of it. `told` hears what is being waited for.
pub(super) fn prepare<T>(
    directory: &Path,
    environment: &ProcessEnvironment,
    request: &Request,
    json: bool,
    told: &dyn Fn(&str),
    ready: impl FnOnce(Ready<'_>) -> Result<T>,
    choose: impl FnOnce(Offered) -> Result<T>,
) -> Result<T> {
    let command = GameCommand {
        mode: Mode::Check,
        mcp: true,
        json,
        ..GameCommand::default()
    };
    let variants = request.variants()?;
    told("building");
    prepared_game(
        directory,
        &command,
        None,
        environment,
        |cargo, output, _| {
            let worker = build::worker(cargo, output)?;
            let offered = build::offered(cargo, &worker, &variants)?;
            let known = offered.scenarios.iter().map(String::as_str);
            let scenario = match (&request.scenario, offered.scenarios.as_slice()) {
                (_, []) => {
                    return Err("this game has no scenario to play. Write one in src/playtests.rs and register it with .playtest(..); `thrum docs Playtest` shows how".into());
                }
                (Some(asked), _) if offered.scenarios.contains(asked) => asked.clone(),
                (Some(asked), all) => {
                    let near = nearest(asked, known, 5);
                    let near = if near.is_empty() {
                        all.iter().map(String::as_str).collect()
                    } else {
                        near
                    };
                    let why = format!(
                        "this game has no scenario `{asked}`. It has {}",
                        near.join(", ")
                    );
                    return Err(Refusal::new("unknown-name", why)
                        .with("nearest", near)
                        .into());
                }
                (None, [only]) => only.clone(),
                (None, _) => return choose(offered),
            };
            if let Some(why) = offered.unready.get(&scenario) {
                return Err(format!("scenario `{scenario}` cannot be played: {why}").into());
            }
            let names: Vec<_> = offered
                .settings
                .iter()
                .map(|settings| request.name(settings, &offered.defaults))
                .collect();
            if let Some(again) = names
                .iter()
                .enumerate()
                .find(|(at, name)| names[..*at].contains(name))
            {
                let own = |(key, values): &&(String, Vec<Value>)| {
                    let given = offered.settings[again.0].get(key);
                    values.len() == 1 && given.is_some() && given == offered.defaults.get(key)
                };
                return Err(match request.compare.iter().find(own) {
                    Some((key, _)) => {
                        let value = build::written(&offered.defaults[key]);
                        let why = format!(
                            "has only {key}={value}, which is the game's own value. Give another to compare with it"
                        );
                        bad("compare", why)
                    }
                    None => bad("compare", format!("has {} twice", again.1)),
                });
            }
            ready(Ready {
                cargo,
                worker,
                offered,
                scenario,
                names,
            })
        },
    )
}

/// Play the request, and keep a recording of every play worth opening.
pub(super) fn play(ready: &Ready<'_>, request: &Request, told: &dyn Fn(&str)) -> Result<Report> {
    let ways = ready.names.len();
    let runner = build::runner(
        ready.cargo,
        &ready.worker,
        &ready.offered.rules,
        request.workers,
        request.stuck_after,
    );
    // Each seed's variants are played side by side, so a playtest that stops early has pairs.
    let plays: Vec<_> = (0..request.seeds as u64)
        .flat_map(|seed| (0..ways).map(move |way| (seed, way)))
        .map(|(seed, way)| ready.play(request.first_seed + seed, way, None))
        .collect();
    let (all, started) = (plays.len(), Instant::now());
    let heard = std::sync::Mutex::new(Instant::now());
    let (say, saying) = std::sync::mpsc::channel::<usize>();
    let trials = std::thread::scope(|scope| {
        let running = scope.spawn(|| {
            let say = std::sync::Mutex::new(say);
            let trials = runner.run(&plays, |done| {
                let Ok(mut heard) = heard.lock() else { return };
                if heard.elapsed() > Duration::from_secs(2) {
                    *heard = Instant::now();
                    if let Ok(say) = say.lock() {
                        let _gone = say.send(done);
                    }
                }
            });
            drop(say);
            trials
        });
        for done in saying {
            told(&format!(
                "played {done} of {all}, {:.0} s",
                started.elapsed().as_secs_f64()
            ));
        }
        running.join().map_err(|_| "the plays did not finish")
    })??
    .trials;
    let mut report = Report::new(
        &ready.scenario,
        &ready.offered,
        &ready.names,
        request.first_seed,
        &trials,
    );
    let kept = build::kept(ready.cargo, &ready.scenario)?;
    if kept.exists() {
        // Recordings of other rules would open as refusals beside these.
        fs::remove_dir_all(&kept)?;
    }
    record(ready, &runner, &kept, &mut report.look_at)?;
    Ok(report)
}

impl Ready<'_> {
    pub(super) fn play(&self, seed: u64, way: usize, record: Option<Record>) -> Play {
        Play {
            id: 0,
            scenario: self.scenario.clone(),
            seed,
            settings: self.offered.settings[way].clone(),
            record,
        }
    }
}

/// Play the chosen seeds again, recorded, and check that each comes to the same world.
pub(super) fn record(
    ready: &Ready<'_>,
    runner: &Runner,
    folder: &Path,
    chosen: &mut [LookAt],
) -> Result<()> {
    if chosen.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(folder)?;
    let plays: Vec<_> = chosen
        .iter()
        .map(|look| {
            let file = file_name(&look.variant, look.seed);
            ready.play(
                look.seed,
                look.index,
                Some(Record::whole(folder.join(file))),
            )
        })
        .collect();
    let trials = runner.run(&plays, |_| {})?.trials;
    for ((look, play), trial) in chosen.iter_mut().zip(&plays).zip(trials) {
        let file = play.record.as_ref().map(|record| &record.file);
        let file = file.filter(|file| file.exists());
        look.problem = trial
            .as_ref()
            .and_then(|trial| hung_once(look.broke, trial).or_else(|| differs(look, trial)));
        if let Some(file) = file {
            if look.digest.is_empty()
                && let Some((tick, digest)) = last_tick(file)?
            {
                (look.tick, look.digest) = (tick, digest);
            }
            let short = file.strip_prefix(ready.cargo.directory).unwrap_or(file);
            look.recording = Some(short.to_owned());
        }
    }
    Ok(())
}

/// What to call a variant's recording of a seed.
pub(super) fn file_name(variant: &str, seed: u64) -> String {
    format!("{variant} seed {seed}.thrum-rec")
        .replace([' ', '='], "-")
        .replace(['/', '\\'], "_")
}

/// What to say of a play that hung in only one of its two runs. The clock stopped it, so this
/// tells nothing of whether its rules repeat.
pub(super) fn hung_once(first: Option<FailureKind>, again: &Trial) -> Option<String> {
    let hung = |kind| kind == Some(FailureKind::Stuck);
    let second = hung(again.failure().map(|failure| failure.kind));
    let (one, other) = match (hung(first), second) {
        (true, false) => ("first", format!("ended at tick {} the second", again.ticks)),
        (false, true) => ("second", "ended the first".to_owned()),
        _ => return None,
    };
    Some(format!(
        "played twice, it was stopped as stuck the {one} time and {other}. A busy machine can make a tick wait: try a longer --stuck-after"
    ))
}

/// Why a play's second run is not the first, if it is not.
fn differs(look: &LookAt, again: &Trial) -> Option<String> {
    // A play whose program was stopped or ended has no last tick to hold the other to.
    let lost = |kind| matches!(kind, Some(FailureKind::Stuck | FailureKind::Stopped));
    if lost(look.broke) && lost(again.failure().map(|failure| failure.kind)) {
        return None;
    }
    ((look.tick, &look.digest) != (again.ticks, &again.digest)).then(|| {
        format!(
            "played again, it ended at tick {} with digest {}, not at tick {} with {}. These rules do not repeat",
            again.ticks,
            shown(&again.digest),
            look.tick,
            shown(&look.digest),
        )
    })
}

/// A digest, or that a program which ended by itself left none.
const fn shown(digest: &str) -> &str {
    if digest.is_empty() { "none" } else { digest }
}

/// The last whole tick a recording holds, for a play whose own program could not say.
fn last_tick(file: &Path) -> Result<Option<(u64, String)>> {
    let mut last = None;
    for line in BufReader::new(fs::File::open(file)?).lines() {
        if let Ok(tick) = serde_json::from_str::<Value>(&line?)
            && let (Some(at), Some(digest)) = (tick["tick"].as_u64(), tick["digest"].as_u64())
        {
            last = Some((at, format!("{digest:016x}")));
        }
    }
    Ok(last)
}

#[cfg(test)]
mod tests {
    use thrum_playtest::protocol::{End, Failure};

    use super::*;

    #[test]
    fn a_play_that_hung_once_is_not_told_as_rules_that_do_not_repeat() {
        let ended = Trial {
            ticks: 721,
            digest: "a4a7".into(),
            end: End::Ended,
            measures: Vec::new(),
        };
        let failure = Failure {
            kind: FailureKind::Stuck,
            message: String::new(),
            at: None,
            tick: 3,
        };
        let stuck = Trial::failed(failure, 2, String::new());
        let first = hung_once(Some(FailureKind::Stuck), &ended).unwrap();
        assert!(
            first.contains("stuck the first time and ended at tick 721"),
            "{first}"
        );
        let second = hung_once(None, &stuck).unwrap();
        assert!(second.contains("stuck the second time"), "{second}");
        assert_eq!(hung_once(None, &ended), None);
        assert_eq!(hung_once(Some(FailureKind::Stuck), &stuck), None);
    }
}
