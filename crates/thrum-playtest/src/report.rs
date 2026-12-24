use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    protocol::{Better, Failure, Offered, Settings, Trial},
    stats::{Comparison, Proportion, Spread, compare},
};

/// The most plays a report asks to keep.
const MOST_WATCHED: usize = 8;

/// One way the game was set up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    /// What sets it apart, such as `feel.jump_speed=18`, or `as it is` for the game's defaults.
    pub name: String,
    /// The settings that differ from the game's defaults.
    pub settings: Settings,
    /// Plays that came to an end of their own.
    pub played: usize,
    /// Plays that broke.
    pub failed: usize,
    /// What the scenario measured, in its order, and how long the plays were.
    pub measures: Vec<Measured>,
}

/// One measure over a variant's plays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    /// The scenario's name for it.
    pub name: String,
    /// Which way is better, if the scenario says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub better: Option<Better>,
    /// How often it was reached, for a goal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<Proportion>,
    /// How it was spread, for a number that some play had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread: Option<Spread>,
}

/// A variant against the first one, seed by seed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Versus {
    /// The variant's name.
    pub variant: String,
    /// The first variant's name.
    pub against: String,
    /// The measure.
    pub measure: String,
    /// The change from the first variant to this one.
    #[serde(flatten)]
    pub change: Comparison,
}

/// The better variant by the first measure that has a better way, when the plays settle it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    /// The measure it was judged by.
    pub measure: String,
    /// The better variant, or `None` when no difference was shown.
    pub better: Option<String>,
    /// The variant it was judged against: the next best on average.
    pub than: String,
    /// The change from the other variant to the better one.
    #[serde(flatten)]
    pub change: Comparison,
}

/// The same way of breaking, over all the plays that broke so.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Failed {
    /// The first play that broke this way.
    #[serde(flatten)]
    pub failure: Failure,
    /// The variant it was in.
    pub variant: String,
    /// How many plays broke this way, in any variant.
    pub plays: usize,
    /// The first few seeds that did.
    pub seeds: Vec<u64>,
}

/// A play worth opening.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LookAt {
    /// Its seed.
    pub seed: u64,
    /// Its variant's name.
    pub variant: String,
    /// Which variant that is.
    #[serde(skip)]
    pub index: usize,
    /// Why it is worth it.
    pub why: String,
    /// The last tick it finished.
    pub tick: u64,
    /// The world's digest there. A play its own program could not finish has none.
    pub digest: String,
    /// The play as an ordinary recording, once it has been made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording: Option<PathBuf>,
    /// What stopped the recording from being this play, such as rules that do not repeat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// What a playtest found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// The scenario played.
    pub scenario: String,
    /// The rule set it was played under, as a recording holds it.
    pub rules: String,
    /// The first seed.
    pub first_seed: u64,
    /// How many seeds each variant played.
    pub seeds: usize,
    /// Ticks played altogether.
    pub ticks: u64,
    /// Plays left out because too many before them had hung.
    pub unplayed: usize,
    /// Each variant's plays, the first being what the others are held against.
    pub variants: Vec<Variant>,
    /// Which variant is better, when there are several and the scenario says what better is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// Every other variant against the first, by every measure.
    pub comparisons: Vec<Versus>,
    /// The ways plays broke, the commonest first.
    pub failures: Vec<Failed>,
    /// The plays worth opening.
    pub look_at: Vec<LookAt>,
}

/// One measure of every variant and seed: `[variant][seed]`.
struct Table {
    name: String,
    goal: bool,
    better: Option<Better>,
    values: Vec<Vec<Option<f64>>>,
}

impl Report {
    /// Sum up `trials`, which hold every variant's play of the first seed, then of the next.
    #[must_use]
    pub fn new(
        scenario: &str,
        offered: &Offered,
        names: &[String],
        first_seed: u64,
        trials: &[Option<Trial>],
    ) -> Self {
        let ways = names.len().max(1);
        let seeds: Vec<&[Option<Trial>]> = trials.chunks(ways).collect();
        let of = |variant: usize| seeds.iter().map(move |row| row.get(variant)?.as_ref());
        let tables = tables(&seeds, ways, offered.tick_rate);
        let variants = names.iter().zip(&offered.settings).enumerate();
        let variants = variants
            .map(|(index, (name, settings))| {
                let failed = of(index)
                    .flatten()
                    .filter(|t| t.failure().is_some())
                    .count();
                Variant {
                    name: name.clone(),
                    settings: settings.clone(),
                    played: of(index).flatten().count() - failed,
                    failed,
                    measures: tables.iter().map(|table| table.measured(index)).collect(),
                }
            })
            .collect();
        let mut comparisons = Vec::new();
        for (index, name) in names.iter().enumerate().skip(1) {
            comparisons.extend(tables.iter().filter_map(|table| {
                Some(Versus {
                    variant: name.clone(),
                    against: names[0].clone(),
                    measure: table.name.clone(),
                    change: table.change(0, index)?,
                })
            }));
        }
        let failures = failures(&seeds, names, first_seed);
        let mut report = Self {
            scenario: scenario.to_owned(),
            rules: offered.rules.clone(),
            first_seed,
            seeds: seeds.len(),
            ticks: trials.iter().flatten().map(|trial| trial.ticks).sum(),
            unplayed: trials.iter().filter(|trial| trial.is_none()).count(),
            variants,
            verdict: verdict(&tables, names),
            comparisons,
            failures,
            look_at: Vec::new(),
        };
        report.look_at = report.worth_watching(&seeds, &tables, names);
        report
    }

    /// Choose the plays worth opening: each way of breaking, a seed the variants part on, a missed
    /// goal and the worst of each number.
    fn worth_watching(
        &self,
        seeds: &[&[Option<Trial>]],
        tables: &[Table],
        names: &[String],
    ) -> Vec<LookAt> {
        let mut chosen: Vec<LookAt> = Vec::new();
        let mut choose = |row: usize, variant: usize, why: String| {
            let seed = self.first_seed + row as u64;
            let Some(trial) = &seeds[row][variant] else {
                return;
            };
            if let Some(already) = chosen
                .iter_mut()
                .find(|l| l.seed == seed && l.index == variant)
            {
                if !already.why.ends_with(&why) {
                    already.why = format!("{}, {why}", already.why);
                }
            } else if chosen.len() < MOST_WATCHED {
                chosen.push(LookAt {
                    seed,
                    variant: names[variant].clone(),
                    index: variant,
                    why,
                    tick: trial.ticks,
                    digest: trial.digest.clone(),
                    recording: None,
                    problem: None,
                });
            }
        };
        for failed in self.failures.iter().take(MOST_WATCHED / 2) {
            let row = usize::try_from(failed.seeds[0] - self.first_seed).unwrap_or(0);
            let variant = names
                .iter()
                .position(|name| *name == failed.variant)
                .unwrap_or(0);
            choose(row, variant, failed.failure.kind.word().to_owned());
        }
        if let Some((table, ahead, behind)) = self.verdict.as_ref().and_then(|verdict| {
            let table = tables.iter().find(|table| table.name == verdict.measure)?;
            let named = |name: &String| names.iter().position(|known| known == name);
            Some((
                table,
                named(verdict.better.as_ref()?)?,
                named(&verdict.than)?,
            ))
        }) && let Some(row) = table.widest(ahead, behind)
        {
            for variant in [ahead, behind] {
                let value = table.values[variant][row].unwrap_or_default();
                choose(
                    row,
                    variant,
                    format!("the variants part here: {}", table.told(value)),
                );
            }
        }
        for table in tables {
            for (variant, values) in table.values.iter().enumerate() {
                if let Some((row, value)) = table.worst(values) {
                    choose(row, variant, table.told(value));
                }
            }
        }
        chosen
    }
}

impl Table {
    fn measured(&self, variant: usize) -> Measured {
        let values = || self.values[variant].iter().flatten().copied();
        let reached = values().filter(|value| *value > 0.5).count();
        Measured {
            name: self.name.clone(),
            better: self.better,
            goal: self
                .goal
                .then(|| Proportion::of(reached, values().count()))
                .flatten(),
            spread: (!self.goal).then(|| Spread::of(values())).flatten(),
        }
    }

    fn change(&self, from: usize, to: usize) -> Option<Comparison> {
        let pairs = self.values[from].iter().zip(&self.values[to]);
        compare(pairs.filter_map(|(from, to)| from.zip(*to)), self.better)
    }

    /// A value signed so that more is better.
    fn merit(&self, value: f64) -> f64 {
        if self.better == Some(Better::Less) {
            -value
        } else {
            value
        }
    }

    /// The seed on which one variant did best beside the other.
    fn widest(&self, ahead: usize, behind: usize) -> Option<usize> {
        let pairs = self.values[ahead]
            .iter()
            .zip(&self.values[behind])
            .enumerate();
        let gaps = pairs.filter_map(|(row, (ahead, behind))| {
            let gap = self.merit(ahead.as_ref().copied()?) - self.merit(behind.as_ref().copied()?);
            (gap > 0.0).then_some((row, gap))
        });
        best(gaps)
    }

    /// The first missed goal, or the worst of a number with a better way unless most plays had it.
    fn worst(&self, values: &[Option<f64>]) -> Option<(usize, f64)> {
        self.better?;
        let known = || {
            values
                .iter()
                .enumerate()
                .filter_map(|(row, value)| Some((row, (*value)?)))
        };
        if self.goal {
            return known().find(|(_, value)| *value < 0.5);
        }
        let row = best(known().map(|(row, value)| (row, -self.merit(value))))?;
        let worst = values[row]?;
        let typical = Spread::of(values.iter().flatten().copied())?.median;
        (self.merit(worst) < self.merit(typical)).then_some((row, worst))
    }

    fn told(&self, value: f64) -> String {
        match (self.goal, value > 0.5) {
            (true, true) => format!("{} reached", self.name),
            (true, false) => format!("{} missed", self.name),
            (false, _) => format!("{} {}", self.name, crate::told(value)),
        }
    }
}

/// The first of the rows with the largest merit.
fn best(rows: impl Iterator<Item = (usize, f64)>) -> Option<usize> {
    let most = rows.reduce(|best, next| if next.1 > best.1 { next } else { best });
    most.map(|(row, _)| row)
}

/// Every measure the plays gave, and the seconds they lasted.
fn tables(seeds: &[&[Option<Trial>]], ways: usize, tick_rate: u32) -> Vec<Table> {
    let measures = seeds.iter().flat_map(|row| row.iter().flatten());
    let mut tables: Vec<Table> = Vec::new();
    // Every play of a scenario has the same measures; a failed one has none.
    if let Some(trial) = measures.into_iter().find(|trial| trial.failure().is_none()) {
        tables.extend(trial.measures.iter().map(|measure| Table {
            name: measure.name.clone(),
            goal: measure.goal,
            better: measure.better,
            values: Vec::new(),
        }));
    }
    let finished = |variant: usize, row: &[Option<Trial>]| {
        let trial = row.get(variant)?.as_ref()?;
        trial.failure().is_none().then(|| trial.clone())
    };
    for (index, table) in tables.iter_mut().enumerate() {
        let value = |variant, row: &&[Option<Trial>]| {
            let trial = finished(variant, row)?;
            trial
                .measures
                .get(index)?
                .value
                .filter(|value| value.is_finite())
        };
        table.values = (0..ways)
            .map(|variant| seeds.iter().map(|row| value(variant, row)).collect())
            .collect();
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a play's ticks are far below 2^53"
    )]
    let seconds = |variant, row: &&[Option<Trial>]| {
        finished(variant, row).map(|trial| trial.ticks as f64 / f64::from(tick_rate.max(1)))
    };
    tables.push(Table {
        name: "seconds".to_owned(),
        goal: false,
        better: None,
        values: (0..ways)
            .map(|variant| seeds.iter().map(|row| seconds(variant, row)).collect())
            .collect(),
    });
    tables
}

/// Judge the variants by the first measure that says what better is.
fn verdict(tables: &[Table], names: &[String]) -> Option<Verdict> {
    let table = tables.iter().find(|table| table.better.is_some())?;
    let mut order: Vec<(usize, f64)> = (0..names.len())
        .filter_map(|variant| {
            let mean = Spread::of(table.values[variant].iter().flatten().copied())?.mean;
            Some((variant, table.merit(mean)))
        })
        .collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    let [(first, _), (second, _), ..] = order[..] else {
        return None;
    };
    let change = table.change(second, first)?;
    Some(Verdict {
        measure: table.name.clone(),
        better: (change.better == Some(true)).then(|| names[first].clone()),
        than: names[second].clone(),
        change,
    })
}

/// Gather the plays that broke the same way: the same words from the same line, whatever the
/// numbers in them, such as the tick.
fn failures(seeds: &[&[Option<Trial>]], names: &[String], first_seed: u64) -> Vec<Failed> {
    const SHOWN: usize = 10;
    let mut found: Vec<Failed> = Vec::new();
    let mut known: BTreeMap<(&str, Option<&str>, String), usize> = BTreeMap::new();
    for (row, trials) in seeds.iter().enumerate() {
        let seed = first_seed + row as u64;
        for (variant, trial) in trials.iter().enumerate() {
            let Some(failure) = trial.as_ref().and_then(Trial::failure) else {
                continue;
            };
            let words = failure.message.replace(|c: char| c.is_ascii_digit(), "");
            let at = *known
                .entry((failure.kind.word(), failure.at.as_deref(), words))
                .or_insert_with(|| {
                    found.push(Failed {
                        failure: failure.clone(),
                        variant: names[variant].clone(),
                        plays: 0,
                        seeds: Vec::new(),
                    });
                    found.len() - 1
                });
            let failed = &mut found[at];
            failed.plays += 1;
            if failed.seeds.len() < SHOWN && failed.seeds.last() != Some(&seed) {
                failed.seeds.push(seed);
            }
        }
    }
    found.sort_by_key(|failed| std::cmp::Reverse(failed.plays));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{End, FailureKind, Measure};

    fn offered(ways: usize) -> Offered {
        Offered {
            game: "Skylark".into(),
            rules: "r".into(),
            tick_rate: 60,
            scenarios: vec!["rooftops".into()],
            defaults: Settings::new(),
            settings: vec![Settings::new(); ways],
        }
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|&name| name.to_owned()).collect()
    }

    fn played(cleared: bool, falls: f64) -> Trial {
        let measure = |name: &str, goal, better, value| Measure {
            name: name.into(),
            goal,
            better: Some(better),
            value: Some(value),
        };
        Trial {
            ticks: 120,
            digest: format!("{falls:016}"),
            end: End::Ended,
            measures: vec![
                measure("cleared", true, Better::More, f64::from(u8::from(cleared))),
                measure("falls", false, Better::Less, falls),
            ],
        }
    }

    fn broke(kind: FailureKind, message: &str, tick: u64) -> Trial {
        let at = Some("src/rules.rs:9:5".to_owned());
        let message = message.to_owned();
        let failure = Failure {
            kind,
            message,
            at,
            tick,
        };
        Trial::failed(failure, String::new())
    }

    #[test]
    fn the_better_variant_is_named_with_the_seeds_that_show_it() {
        // The second way clears every seed; the first misses each third one.
        let trials: Vec<_> = (0..30)
            .flat_map(|n| [played(n % 3 != 0, f64::from(n % 3)), played(true, 0.0)])
            .map(Some)
            .collect();
        let report = Report::new("rooftops", &offered(2), &names(&["16", "18"]), 100, &trials);

        let verdict = report.verdict.unwrap();
        assert_eq!(verdict.better.as_deref(), Some("18"));
        assert_eq!(
            (verdict.than.as_str(), verdict.measure.as_str()),
            ("16", "cleared")
        );
        assert!(verdict.change.low > 0.1 && verdict.change.high < 0.6);
        let first = &report.variants[0];
        assert_eq!((first.played, first.failed), (30, 0));
        assert_eq!(first.measures[0].goal.unwrap().reached, 20);
        assert_eq!(first.measures[1].spread.as_ref().unwrap().max, 2.0);
        assert_eq!(first.measures[2].spread.as_ref().unwrap().mean, 2.0);
        assert_eq!(
            (report.seeds, report.ticks, report.unplayed),
            (30, 7_200, 0)
        );

        // Seed 100 parts the two, so both of its plays are kept, and the most falls beside them.
        let kept: Vec<_> = report
            .look_at
            .iter()
            .map(|l| (l.seed, l.variant.as_str()))
            .collect();
        assert_eq!(kept, [(100, "18"), (100, "16"), (102, "16")]);
        assert!(
            report.look_at[1].why.contains("cleared missed"),
            "{}",
            report.look_at[1].why
        );
        assert_eq!(report.look_at[2].why, "falls 2");
    }

    #[test]
    fn broken_plays_are_gathered_by_what_broke_and_kept_out_of_the_numbers() {
        let mut trials = vec![Some(played(true, 1.0)); 10];
        trials[2] = Some(broke(FailureKind::Panicked, "no floor", 31));
        trials[5] = Some(broke(FailureKind::Panicked, "no floor", 90));
        trials[7] = Some(broke(FailureKind::Stuck, "tick 4 had not finished", 4));
        trials[9] = None;
        let report = Report::new("rooftops", &offered(1), &names(&["as it is"]), 0, &trials);
        assert_eq!(
            (report.variants[0].played, report.variants[0].failed),
            (6, 3)
        );
        assert_eq!(report.unplayed, 1);
        assert!(report.verdict.is_none() && report.comparisons.is_empty());
        assert_eq!(report.failures.len(), 2);
        let panic = &report.failures[0];
        assert_eq!(
            (panic.plays, panic.seeds.as_slice()),
            (2, [2, 5].as_slice())
        );
        assert_eq!(panic.failure.tick, 31);
        assert_eq!(report.look_at[0].why, "panicked");
        assert_eq!(report.look_at[0].tick, 30);
        assert_eq!(report.look_at[1].why, "stuck");
    }
}
