//! What broke since an earlier search: its ways are kept, and played again in the new version.

use std::{collections::BTreeMap, fs, path::Path};

use thrum_playtest::{
    explore::{
        Fault, Finding, Gone, Hands, Kept, KeptFault, KeptLevel, KeptNode, KeptPlace, KeptWord,
        Lost, Milestone, Set, Since, Stood, Stretch, Temper, clusters, missing, same_levels,
        shifted,
    },
    protocol::Settings,
};

use super::{
    Search,
    crew::{Done, Table, Task},
    player::{Walked, Way},
    sight::{GOAL, LEVEL, is_many},
    verdict::gist,
};
use crate::{Error, Result};

/// Where a search keeps what the next one compares with.
const KEPT: &str = "kept.json";
/// Parts of a level whose old way is tried again.
const PARTS: usize = 8;
/// Rounds of attempts from beside what seems lost.
const AGAIN: u32 = 3;

/// How much more of a place counts as the same place, in cells. Nobody stands twice at one spot.
const NEAR: f32 = 1.6;

/// Where an old way goes otherwise now, and from which tick.
type Apart = ([f32; 3], u64);

/// An earlier search of another version, to compare this one with.
pub(super) struct Earlier {
    kept: Kept,
    /// Why only what was found wrong can be compared, if that is so.
    only_findings: Option<String>,
}

/// Where the levels of an earlier search are now: by the name each had, the name it has and how far
/// what is in it moved.
#[derive(Default)]
struct Moved(BTreeMap<String, (String, [f32; 3])>);

impl Moved {
    /// A place of the earlier search, as this one names it.
    fn place(&self, level: &str, at: [f32; 3]) -> (String, [f32; 3]) {
        match self.0.get(level) {
            Some((name, by)) => (name.clone(), shifted(at, *by)),
            None => (level.to_owned(), at),
        }
    }
}

impl Search<'_> {
    /// The earlier search the tool put aside, if it was of another version. An error says why one
    /// that is there cannot be compared.
    pub(super) fn earlier(&self) -> std::result::Result<Option<Earlier>, String> {
        let Some(file) = self.ask.before.as_ref().filter(|file| file.exists()) else {
            return Ok(None);
        };
        let read = fs::read(file).map_err(|why| why.to_string());
        let read =
            read.and_then(|read| serde_json::from_slice(&read).map_err(|why| why.to_string()));
        let kept: Kept =
            read.map_err(|why| format!("The earlier search cannot be read any more: {why}"))?;
        if kept.version == self.ask.version {
            return Ok(None);
        }
        let differ = |what: &str, then: String, now: String| {
            format!(
                "Not compared with the version {}, {what} {then}. This one {now}",
                kept.version
            )
        };
        if kept.scenario != self.ask.scenario {
            let at = |scenario: &Option<String>| match scenario {
                Some(scenario) => format!("the scenario {scenario}"),
                None => "the game's first scene".into(),
            };
            let now = format!("began at {}", at(&self.ask.scenario));
            return Err(differ("whose search began at", at(&kept.scenario), now));
        }
        if kept.settings != self.ask.settings {
            let now = format!("was with {}", with(&self.ask.settings));
            return Err(differ("which was searched with", with(&kept.settings), now));
        }
        let world = self.world();
        let only_findings = if kept.world == world {
            None
        } else if kept.seed == self.ask.seed {
            let (then, seed) = (kept.world, kept.seed);
            let passed = "because a rule breaks nearly every play of world";
            Some(if world == seed {
                format!("that search was of world {then}, {passed} {seed} in that version")
            } else {
                format!(
                    "this search is of world {world}, {passed} {seed} now, and that one of {then}"
                )
            })
        } else {
            Some(format!(
                "that search was of seed {} and this one is of seed {}",
                kept.seed, self.ask.seed
            ))
        };
        Ok(Some(Earlier {
            kept,
            only_findings,
        }))
    }

    /// Find the levels of an earlier search among those of this one.
    fn moved(&self, before: &Kept) -> Moved {
        let table = self.crew.look();
        let mut stood: BTreeMap<String, Vec<[f32; 3]>> = BTreeMap::new();
        for cell in table.archive.cells().iter().filter(|cell| cell.stands) {
            let level = self.level_of(cell.spot.state);
            stood.entry(level).or_default().push(cell.at);
        }
        let now: Vec<_> = self
            .levels_lie()
            .into_iter()
            .map(|level| Stood {
                places: stood.remove(&level.name).unwrap_or_default(),
                level,
            })
            .collect();
        let then: Vec<_> = before
            .levels
            .iter()
            .map(|level| {
                let here = before.places.iter().filter(|at| at.level == level.name);
                Stood {
                    level: level.clone(),
                    places: here.map(|place| place.at).collect(),
                }
            })
            .collect();
        let same = same_levels(&then, &now, NEAR * table.known.cell);
        let pairs = then.into_iter().zip(same).filter_map(|(then, now_is)| {
            let (index, by) = now_is?;
            Some((then.level.name, (now[index].level.name.clone(), by)))
        });
        Moved(pairs.collect())
    }

    /// Every level of this search, and where it lies.
    fn levels_lie(&self) -> Vec<KeptLevel> {
        let level = |(name, [min, max]): (&String, &[[f32; 3]; 2])| KeptLevel {
            name: name.clone(),
            min: *min,
            max: *max,
        };
        self.bounds.iter().map(level).collect()
    }

    /// Go the ways that led somewhere before, and take in what they come to now.
    pub(super) fn try_old_ways(&mut self, before: &Earlier) -> Result {
        if before.only_findings.is_some() {
            return Ok(());
        }
        let before = &before.kept;
        let controls = self.crew.look().known.controls.clone();
        let to = Hands::places(&before.controls, &controls);
        for turn in 0..=AGAIN {
            let lost = self.lost(before);
            let gone = self.gone(before);
            if lost.is_empty() && gone.is_empty() {
                return Ok(());
            }
            if turn == 0 {
                let mut nodes: Vec<usize> = lost.iter().map(|part| part.1.node).collect();
                nodes.extend(gone.iter().map(|word| word.node));
                nodes.sort_unstable();
                nodes.dedup();
                nodes.truncate(3 * PARTS);
                let ways = nodes
                    .iter()
                    .map(|&node| Task::Retrace(before.way(node, &to)));
                for done in self.crew.all(ways.collect())? {
                    if let Done::Played(tried) = done {
                        self.take_in(*tried);
                    }
                }
                continue;
            }
            // From wherever is nearest to what is missing, as often for each.
            let near = {
                let table = self.crew.look();
                let cells = table.archive.cells();
                let mut near: Vec<Vec<usize>> = Vec::new();
                for (_, place) in &lost {
                    let far = |cell: &usize| {
                        let at = cells[*cell].at;
                        let far = (0..3).map(|axis| (at[axis] - place.at[axis]).powi(2));
                        far.sum::<f32>()
                    };
                    let mut order: Vec<usize> = (0..cells.len()).collect();
                    order.sort_by(|a, b| far(a).total_cmp(&far(b)).then(a.cmp(b)));
                    order.truncate(24);
                    near.push(order);
                }
                near
            };
            let seed = self.ask.seed;
            self.round(move |table, number, _| {
                let mut dice = super::verdict::chances(seed, number);
                let temper = if number % 3 == 0 {
                    Temper::Careful
                } else {
                    Temper::Reckless
                };
                if near.is_empty() {
                    let attempt = table.archive.choose(number, temper, &mut dice)?;
                    return Some((attempt, None));
                }
                let near = &near[usize::try_from(number).unwrap_or(0) % near.len()];
                let near = near[dice.below(near.len())];
                Some((table.archive.begin(number, near, temper), None))
            })?;
        }
        Ok(())
    }

    /// Parts of the levels where the earlier search stood and this one did not, each with the place
    /// it came to first.
    fn lost(&self, before: &Kept) -> Vec<(usize, KeptPlace)> {
        let moved = self.moved(before);
        let table = self.crew.look();
        let cell = table.known.cell;
        let mut now: BTreeMap<String, Vec<[f32; 3]>> = BTreeMap::new();
        // Flying by just under a ledge is not getting there.
        for cell in table.archive.cells().iter().filter(|cell| cell.stands) {
            now.entry(self.level_of(cell.spot.state))
                .or_default()
                .push(cell.at);
        }
        let mut levels: BTreeMap<String, Vec<KeptPlace>> = BTreeMap::new();
        for place in &before.places {
            let (level, at) = moved.place(&place.level, place.at);
            let here = KeptPlace {
                level: level.clone(),
                at,
                ..place.clone()
            };
            levels.entry(level).or_default().push(here);
        }
        let mut lost = Vec::new();
        for (level, places) in levels {
            let at: Vec<_> = places.iter().map(|place| place.at).collect();
            let now = now.get(&level).map_or(&[][..], Vec::as_slice);
            let gone: Vec<_> = missing(&at, now, NEAR * cell)
                .into_iter()
                .map(|i| &places[i])
                .collect();
            let at: Vec<_> = gone.iter().map(|place| place.at).collect();
            for part in clusters(&at, 2.1 * cell) {
                // One corner that nobody happened to stand in is not a part of a level.
                let first = part
                    .iter()
                    .map(|&index| gone[index])
                    .min_by_key(|place| place.tick);
                if let Some(first) = first.filter(|_| part.len() > 1) {
                    lost.push((part.len(), (*first).clone()));
                }
            }
        }
        lost.sort_by_key(|(places, _)| std::cmp::Reverse(*places));
        lost.truncate(PARTS);
        lost
    }

    /// Whether a word only says whether the goal of this very call was reached.
    fn is_asked(&self, word: &str) -> bool {
        let asked = self.aim.as_ref().map(|aim| aim.asked.as_str());
        asked.is_some() && word.strip_prefix(GOAL) == asked
    }

    /// Values the game's words took then and do not now.
    fn gone<'a>(&self, before: &'a Kept) -> Vec<&'a KeptWord> {
        let moved = self.moved(before);
        let said = |word: &KeptWord| {
            if word.word == LEVEL && moved.0.contains_key(&word.value) {
                return true;
            }
            let mut values = self.values.values();
            let known = values.find(|(path, _)| *path == word.word);
            // A word the game no longer has was renamed or taken out, and is no loss of reach.
            known.is_none_or(|(_, values)| {
                values.contains(&word.value) || values.len() > super::VALUES
            })
        };
        before
            .words
            .iter()
            .filter(|word| !is_many(&word.value) && !self.is_asked(&word.word) && !said(word))
            .collect()
    }

    /// Say what is otherwise, once the old ways were tried.
    pub(super) fn since(
        &self,
        earlier: &Earlier,
        milestones: &[Milestone],
        findings: &mut [Finding],
    ) -> Result<Since> {
        let before = &earlier.kept;
        let moved = self.moved(before);
        let mut since = Since {
            version: before.version.clone(),
            only_findings: earlier.only_findings.clone(),
            ..Since::default()
        };
        if earlier.only_findings.is_none() {
            self.reach_since(before, &moved, &mut since)?;
            let had = |milestone: &Milestone| {
                let mut words = before.words.iter();
                words.any(|word| word.word == milestone.word && word.value == milestone.value)
                    || milestone.word == LEVEL
                        && moved.0.values().any(|(now, _)| *now == milestone.value)
            };
            let come = milestones.iter();
            let come = come.filter(|m| !is_many(&m.value) && !self.is_asked(&m.word) && !had(m));
            since.come = come.cloned().collect();
        }
        // As far as a body falls or runs while a finding is made.
        let near = 6.0 * self.crew.look().known.cell;
        let faults: Vec<_> = before
            .faults
            .iter()
            .map(|fault| {
                let mut fault = fault.clone();
                if let Some(at) = &mut fault.at {
                    (fault.level, *at) = moved.place(&fault.level, *at);
                }
                fault
            })
            .collect();
        for finding in findings.iter_mut() {
            let named = named(finding);
            finding.new = !faults.iter().any(|known| known.is(&named, near));
        }
        let now: Vec<_> = findings.iter().map(named).collect();
        let gone = faults
            .iter()
            .filter(|fault| !now.iter().any(|new| new.is(fault, near)));
        since.mended = gone
            .map(|fault| match fault.at {
                Some(at) => format!("{}, near {at:.1?}", fault.told),
                None => fault.told.clone(),
            })
            .collect();
        Ok(since)
    }

    /// Say where and to what the earlier search came and this one did not, with the old way to each.
    fn reach_since(&self, before: &Kept, moved: &Moved, since: &mut Since) -> Result {
        let controls = self.crew.look().known.controls.clone();
        let to = Hands::places(&before.controls, &controls);
        for (index, (places, first)) in self.lost(before).into_iter().enumerate() {
            let file = self.file(&format!("lost-{}", index + 1));
            let (_, parts) = self.parts(before, moved, first.node, &to, &file)?;
            since.lost.push(Lost {
                level: first.level,
                at: first.at,
                places,
                tick: first.tick,
                parts,
                recording: file.exists().then_some(file),
            });
        }
        for (index, word) in self.gone(before).into_iter().enumerate() {
            let file = self.file(&format!("gone-{}", index + 1));
            let mut parts = None;
            if index < PARTS {
                let (walked, apart) = self.parts(before, moved, word.node, &to, &file)?;
                // The same steps may no longer open the same door.
                let last = walked.looks.last();
                let silent =
                    last.filter(|look| look.reading.value(&word.word) != Some(word.value.as_str()));
                parts =
                    apart.or_else(|| silent.map(|look| (look.at.unwrap_or_default(), look.tick)));
            }
            since.gone.push(Gone {
                word: word.word.clone(),
                value: word.value.clone(),
                tick: word.tick,
                parts,
                recording: file.exists().then_some(file),
            });
        }
        Ok(())
    }

    /// Record the old way in this version, and find where it goes otherwise.
    fn parts(
        &self,
        before: &Kept,
        moved: &Moved,
        node: usize,
        to: &[Option<usize>],
        file: &Path,
    ) -> Result<(Walked, Option<Apart>)> {
        let walked = self.walk(before.way(node, to), Some(file.to_owned()), true, false)?;
        let near = 1.5 * self.crew.look().known.cell;
        let mut chain = before.chain(node);
        let apart = chain.find_map(|node| {
            let look = walked.looks.iter().find(|look| look.tick >= node.tick);
            let at = look.and_then(|look| look.at)?;
            let level = node.level.and_then(|level| before.levels.get(level));
            let was = level.map_or(node.at, |level| moved.place(&level.name, node.at).1);
            let apart = (0..3).any(|axis| (at[axis] - was[axis]).abs() > near);
            apart.then_some((at, node.tick))
        });
        let broke = walked.trouble.as_ref().map(|trouble| {
            let at = trouble.at.unwrap_or_default();
            (at, walked.ticks)
        });
        Ok((walked, apart.or(broke)))
    }

    /// Keep what this search found, for the next one.
    pub(super) fn keep(&self, findings: &[Finding]) -> Result {
        let words = self.milestones();
        let table = self.crew.look();
        let archive = &table.archive;
        let levels = self.levels_lie();
        let level_of = |state: u64| {
            let name = self.level_of(state);
            levels.iter().position(|level| level.name == name)
        };
        let mut ways = Ways::default();
        let mut places: BTreeMap<(String, [i32; 3]), KeptPlace> = BTreeMap::new();
        for cell in archive.cells().iter().filter(|cell| cell.stands) {
            let tick = archive.node(cell.node).tick;
            let level = self.level_of(cell.spot.state);
            let known = places
                .entry((level.clone(), cell.spot.place))
                .or_insert_with(|| KeptPlace {
                    level,
                    at: cell.at,
                    tick: u64::MAX,
                    node: cell.node,
                });
            if tick < known.tick {
                (known.at, known.tick, known.node) = (cell.at, tick, cell.node);
            }
        }
        let mut places: Vec<_> = places.into_values().collect();
        for place in &mut places {
            place.node = ways.keep(&table, &level_of, place.node);
        }
        let words = words
            .into_iter()
            .map(|(milestone, node)| KeptWord {
                word: milestone.word,
                value: milestone.value,
                tick: milestone.tick,
                node: ways.keep(&table, &level_of, node),
            })
            .collect();
        let kept = Kept {
            version: self.ask.version.clone(),
            seed: self.ask.seed,
            world: self.world(),
            scenario: self.ask.scenario.clone(),
            settings: self.ask.settings.clone(),
            controls: table.known.controls.clone(),
            nodes: ways.nodes,
            levels,
            places,
            words,
            faults: findings.iter().map(named).collect(),
        };
        let file = self.ask.folder.join(KEPT);
        let json =
            serde_json::to_vec(&kept).map_err(|why| Error::invalid(KEPT, why.to_string()))?;
        fs::write(&file, json)
            .map_err(|why| Error::invalid(file.display().to_string(), why.to_string()))
    }
}

/// The moments the kept ways lead through, each once.
#[derive(Default)]
struct Ways {
    nodes: Vec<KeptNode>,
    number: BTreeMap<usize, usize>,
}

impl Ways {
    /// Keep the way to a moment, and say which of the kept ones it is.
    fn keep(
        &mut self,
        table: &Table,
        level_of: &impl Fn(u64) -> Option<usize>,
        node: usize,
    ) -> usize {
        for node in table.archive.way_from_start(node) {
            if self.number.contains_key(&node) {
                continue;
            }
            let kept = table.archive.node(node);
            self.number.insert(node, self.nodes.len());
            self.nodes.push(KeptNode {
                from: kept.from.map(|from| self.number[&from]),
                hands: kept.hands.clone(),
                tick: kept.tick,
                level: level_of(kept.spot.state),
                at: kept.at,
            });
        }
        self.number[&node]
    }
}

/// Settings in words.
fn with(settings: &Settings) -> String {
    if settings.is_empty() {
        return "the game's own settings".into();
    }
    let told = settings.iter().map(|(key, value)| format!("{key}={value}"));
    told.collect::<Vec<_>>().join(" ")
}

/// A finding by what does not change from one search to the next.
fn named(finding: &Finding) -> KeptFault {
    let words = finding.fault.words();
    // What broke is known by its words, and a place that is wrong by where it is.
    let by_place = !matches!(finding.fault, Fault::Broke(_) | Fault::Ends);
    let at = finding.at.filter(|_| by_place);
    KeptFault {
        told: if at.is_some() {
            words.to_owned()
        } else {
            format!("{words}: {}", finding.what)
        },
        what: if at.is_some() {
            words.to_owned()
        } else {
            format!("{words}: {}", gist(&finding.what))
        },
        level: if at.is_some() {
            finding.level.clone()
        } else {
            String::new()
        },
        at,
    }
}

/// Reading an earlier search's ways with this game's controls.
trait OldWays {
    fn chain(&self, node: usize) -> std::vec::IntoIter<&KeptNode>;
    fn way(&self, node: usize, to: &[Option<usize>]) -> Way;
}

impl OldWays for Kept {
    fn chain(&self, node: usize) -> std::vec::IntoIter<&KeptNode> {
        let mut chain = Vec::new();
        let mut at = self.nodes.get(node);
        while let Some(node) = at {
            chain.push(node);
            // A node comes after the one it was played from, so a damaged file cannot go round.
            at = node
                .from
                .filter(|from| chain.len() <= self.nodes.len() && *from < self.nodes.len())
                .map(|from| &self.nodes[from]);
        }
        chain.reverse();
        chain.into_iter()
    }

    fn way(&self, node: usize, to: &[Option<usize>]) -> Way {
        let count = to.iter().flatten().max().map_or(0, |last| last + 1);
        let hands = |stretch: &Stretch| {
            let mut sets = vec![Set::Rest; count];
            for (set, to) in stretch.sets.iter().zip(to) {
                if let Some(to) = to {
                    sets[*to] = *set;
                }
            }
            Stretch {
                sets,
                ..stretch.clone()
            }
        };
        let parts = self.chain(node).skip(1);
        Way {
            seed: self.world,
            hands: parts.flat_map(|node| &node.hands).map(hands).collect(),
        }
    }
}

/// Where each control of an earlier game is among this one's.
trait Controls {
    fn places(before: &[Hands], now: &[Hands]) -> Vec<Option<usize>>;
}

impl Controls for Hands {
    fn places(before: &[Hands], now: &[Hands]) -> Vec<Option<usize>> {
        let place = |control| now.iter().position(|now| now == control);
        before.iter().map(place).collect()
    }
}
