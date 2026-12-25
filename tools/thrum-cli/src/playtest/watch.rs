//! Watch one seed: a take of it under every variant, for the review page.

use crate::fs;
use std::{fmt::Write as _, path::PathBuf};

use serde_json::{Value, json};
use thrum_playtest::protocol::{End, Record, Trial};

use super::{
    build,
    run::{Ready, Request, bad, file_name, hung_once},
};
use crate::{ProcessEnvironment, Result, review::watch};

/// How long a watched moment lasts, in seconds of the game.
const SECONDS: u64 = 4;
/// The most ticks one take holds a picture of. A picture of a 3D world takes a third of a megabyte.
const MOST_TICKS: u64 = 240;

/// One variant's play of the seed, and the recording of the moment to watch.
pub(super) struct Moment {
    variant: String,
    trial: Trial,
    recording: PathBuf,
}

/// A seed under every variant, over the same ticks.
pub(super) struct Watched {
    scenario: String,
    seed: u64,
    first: u64,
    moments: Vec<Moment>,
}

/// Play the seed under each variant and record the same ticks of each. The moment holds the end of
/// the play that ends first, which is where the variants have parted, unless the request says where
/// it starts.
pub(super) fn moments(ready: &Ready<'_>, request: &Request, seed: u64) -> Result<Watched> {
    let runner = build::runner(
        ready.cargo,
        &ready.worker,
        &ready.offered.rules,
        request.workers,
        request.stuck_after,
    );
    let ways = 0..ready.names.len();
    let plays: Vec<_> = ways
        .clone()
        .map(|way| ready.play(seed, way, None))
        .collect();
    let mut trials = Vec::new();
    for trial in runner.run(&plays, |_| {})?.trials {
        trials.push(trial.ok_or("a play of the seed never ended")?);
    }
    let length = (SECONDS * u64::from(ready.offered.tick_rate)).min(MOST_TICKS);
    let shortest = trials.iter().map(|trial| trial.ticks).min().unwrap_or(0);
    let first = request
        .watch_from
        .unwrap_or_else(|| shortest.saturating_sub(length * 4 / 5))
        .max(1);
    for (trial, name) in trials.iter().zip(&ready.names) {
        if trial.ticks <= first {
            let how = trial
                .failure()
                .map_or(String::new(), |failure| format!(": {}", failure.message));
            let why = format!(
                "seed {seed} with {name} is over at tick {}, so there is nothing to watch from tick {first}{how}",
                trial.ticks
            );
            return Err(bad("watch", why));
        }
    }
    let folder = build::kept(ready.cargo, &ready.scenario)?;
    fs::create_dir_all(&folder)?;
    let plays: Vec<_> = ways
        .map(|way| {
            let file = format!("watch-{}", file_name(&ready.names[way], seed));
            let record = Record {
                file: folder.join(file),
                from: first,
                until: Some(first + length),
            };
            ready.play(seed, way, Some(record))
        })
        .collect();
    let again = runner.run(&plays, |_| {})?.trials;
    let mut moments = Vec::new();
    for (way, (trial, play)) in trials.into_iter().zip(plays).enumerate() {
        if again[way].as_ref() != Some(&trial) {
            let name = &ready.names[way];
            let first = trial.failure().map(|failure| failure.kind);
            if let Some(why) = again[way]
                .as_ref()
                .and_then(|again| hung_once(first, again))
            {
                return Err(format!("seed {seed} with {name}: {why}").into());
            }
            return Err(format!("seed {seed} with {name} did not play the same way twice").into());
        }
        let record = play.record.ok_or("the play was not recorded")?;
        moments.push(Moment {
            variant: ready.names[way].clone(),
            trial,
            recording: record.file,
        });
    }
    Ok(Watched {
        scenario: ready.scenario.clone(),
        seed,
        first,
        moments,
    })
}

/// Picture each moment and keep it as a take. Answers with the takes and how to see them.
pub(super) fn keep(
    directory: &std::path::Path,
    environment: &ProcessEnvironment,
    watched: &Watched,
    told: &dyn Fn(&str),
) -> Result<Value> {
    let mut takes = Vec::new();
    for moment in &watched.moments {
        told(&format!("picturing {}", moment.variant));
        let label = format!(
            "{} {} seed {}",
            watched.scenario, moment.variant, watched.seed
        );
        let label: String = label.chars().take(120).collect();
        let kept = watch::keep(directory, environment, &moment.recording, &label);
        let _removed = fs::remove_file(&moment.recording);
        takes.push(json!({
            "variant": moment.variant,
            "take": kept?["id"],
            "label": label,
            "ticks": moment.trial.ticks,
            "digest": moment.trial.digest,
            "end": moment.trial.end,
        }));
    }
    let id = |at: usize| takes.get(at).and_then(|take| take["take"].as_str());
    let page = match (id(0), id(1)) {
        (Some(one), Some(other)) => format!("#tab=review&take={one}&with={other}"),
        (one, _) => format!("#tab=review&take={}", one.unwrap_or_default()),
    };
    Ok(json!({
        "scenario": watched.scenario,
        "seed": watched.seed,
        "first_tick": watched.first,
        "takes": takes,
        "review_page": page,
    }))
}

/// The takes as a person reads them.
pub(super) fn told(watched: &Watched, kept: &Value) -> String {
    let mut text = format!(
        "{} seed {}, from tick {}\n\n",
        watched.scenario, watched.seed, watched.first
    );
    for (moment, take) in watched
        .moments
        .iter()
        .zip(kept["takes"].as_array().into_iter().flatten())
    {
        let how = match &moment.trial.end {
            End::Goal(name) => format!("{name} reached"),
            End::Ended => "ended".to_owned(),
            End::TimeUp => "out of time".to_owned(),
            End::InputOver => "the recorded input ran out".to_owned(),
            End::Failed(failure) => failure.message.clone(),
        };
        let _ = writeln!(
            text,
            "  {}  {how} at tick {}\n    take {}",
            moment.variant,
            moment.trial.ticks,
            take["take"].as_str().unwrap_or_default(),
        );
    }
    let _ = write!(
        text,
        "\nTo watch them, open the tools page (`thrum tools` beside `thrum run`) and its Review tab,\nor add this to the page's address: {}",
        kept["review_page"].as_str().unwrap_or_default()
    );
    text
}
