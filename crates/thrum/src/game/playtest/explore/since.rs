//! What broke since an earlier search: its ways are kept, and played again in the new version.

use std::{collections::BTreeMap, fs, path::Path};

use thrum_playtest::explore::{
    Fault, Finding, Hands, Kept, KeptFault, KeptNode, KeptPlace, KeptWord, Lost, Milestone, Set,
    Since, Stretch, Temper, clusters, missing,
};

use super::{
    Search,
    crew::{Done, Table, Task},
    player::Way,
    sight::is_many,
    verdict::gist,
};
use crate::{Error, Result};

/// Where a search keeps what the next one compares with.
const KEPT: &str = "kept.json";
/// Parts of a level whose old way is tried again.
const PARTS: usize = 8;
/// Rounds of attempts from beside what seems lost.
const AGAIN: u32 = 3;

impl Search<'_> {
    /// The earlier search the tool put aside, if it was of another version of the
    /// same world and can still
    /// be read.
    pub(super) fn earlier(&self) -> Option<Kept> {
        let read = fs::read(self.ask.before.as_ref()?).ok()?;
        let kept: Kept = serde_json::from_slice(&read).ok()?;
        let same = kept.seed == self.world() && kept.settings == self.ask.settings;
        (kept.version != self.ask.version && same).then_some(kept)
    }

    /// Go the ways that led somewhere before, and take in what they come to now.
    pub(super) fn try_old_ways(&mut self, before: &Kept) -> Result {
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
        let table = self.crew.look();
        let cell = table.known.cell;
        let mut now: BTreeMap<String, Vec<[f32; 3]>> = BTreeMap::new();
        // Flying by just under a ledge is not getting there.
        for cell in table.archive.cells().iter().filter(|cell| cell.stands) {
            now.entry(self.level_of(cell.spot.state))
                .or_default()
                .push(cell.at);
        }
        let mut levels: BTreeMap<&str, Vec<&KeptPlace>> = BTreeMap::new();
        for place in &before.places {
            levels.entry(&place.level).or_default().push(place);
        }
        let mut lost = Vec::new();
        for (level, places) in levels {
            let at: Vec<_> = places.iter().map(|place| place.at).collect();
            let now = now.get(level).map_or(&[][..], Vec::as_slice);
            let gone: Vec<_> = missing(&at, now, 1.6 * cell)
                .into_iter()
                .map(|i| places[i])
                .collect();
            let at: Vec<_> = gone.iter().map(|place| place.at).collect();
            for part in clusters(&at, 2.1 * cell) {
                // One corner that nobody happened to stand in is not a part of a level.
                let first = part
                    .iter()
                    .map(|&index| gone[index])
                    .min_by_key(|place| place.tick);
                if let Some(first) = first.filter(|_| part.len() > 1) {
                    lost.push((part.len(), first.clone()));
                }
            }
        }
        lost.sort_by_key(|(places, _)| std::cmp::Reverse(*places));
        lost.truncate(PARTS);
        lost
    }

    /// Values the game's words took then and do not now.
    fn gone<'a>(&self, before: &'a Kept) -> Vec<&'a KeptWord> {
        let said = |word: &KeptWord| {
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
            .filter(|word| !is_many(&word.value) && !said(word))
            .collect()
    }

    /// Say what is otherwise, once the old ways were tried.
    pub(super) fn since(
        &self,
        before: &Kept,
        milestones: &[Milestone],
        findings: &mut [Finding],
    ) -> Result<Since> {
        let controls = self.crew.look().known.controls.clone();
        let to = Hands::places(&before.controls, &controls);
        let mut since = Since {
            version: before.version.clone(),
            ..Since::default()
        };
        for (index, (places, first)) in self.lost(before).into_iter().enumerate() {
            let file = self.file(&format!("lost-{}", index + 1));
            let parts = self.parts(before, first.node, &to, &file)?;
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
            if index < PARTS {
                let _parts = self.parts(before, word.node, &to, &file)?;
            }
            since.gone.push(Milestone {
                word: word.word.clone(),
                value: word.value.clone(),
                goal: false,
                tick: word.tick,
                attempts: 0,
                careful: false,
                recording: file.exists().then_some(file),
            });
        }
        let had = |milestone: &Milestone| {
            let mut words = before.words.iter();
            words.any(|word| word.word == milestone.word && word.value == milestone.value)
        };
        since.come = milestones
            .iter()
            .filter(|m| !is_many(&m.value) && !had(m))
            .cloned()
            .collect();
        // As far as a body falls or runs while a finding is made.
        let near = 6.0 * self.crew.look().known.cell;
        for finding in findings.iter_mut() {
            let named = named(finding);
            finding.new = !before.faults.iter().any(|known| known.is(&named, near));
        }
        let now: Vec<_> = findings.iter().map(named).collect();
        let gone = before
            .faults
            .iter()
            .filter(|fault| !now.iter().any(|new| new.is(fault, near)));
        since.mended = gone
            .map(|fault| match fault.at {
                Some(at) => format!("{}, near {at:.1?}", fault.what),
                None => fault.what.clone(),
            })
            .collect();
        Ok(since)
    }

    /// Record the old way in this version, and find where it goes otherwise.
    fn parts(
        &self,
        before: &Kept,
        node: usize,
        to: &[Option<usize>],
        file: &Path,
    ) -> Result<Option<([f32; 3], u64)>> {
        let walked = self.walk(before.way(node, to), Some(file.to_owned()), true)?;
        let near = 1.5 * self.crew.look().known.cell;
        let mut chain = before.chain(node);
        Ok(chain
            .find_map(|node| {
                let look = walked.looks.iter().find(|look| look.tick >= node.tick);
                let at = look.and_then(|look| look.at)?;
                let apart = (0..3).any(|axis| (at[axis] - node.at[axis]).abs() > near);
                apart.then_some((at, node.tick))
            })
            .or_else(|| walked.trouble.map(|_| ([0.0; 3], walked.ticks))))
    }

    /// Keep what this search found, for the next one.
    pub(super) fn keep(&self, findings: &[Finding]) -> Result {
        let words = self.milestones();
        let table = self.crew.look();
        let archive = &table.archive;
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
            place.node = ways.keep(&table, place.node);
        }
        let words = words
            .into_iter()
            .map(|(milestone, node)| KeptWord {
                word: milestone.word,
                value: milestone.value,
                tick: milestone.tick,
                node: ways.keep(&table, node),
            })
            .collect();
        let kept = Kept {
            version: self.ask.version.clone(),
            seed: self.world(),
            settings: self.ask.settings.clone(),
            controls: table.known.controls.clone(),
            nodes: ways.nodes,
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
    fn keep(&mut self, table: &Table, node: usize) -> usize {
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
                at: kept.at,
            });
        }
        self.number[&node]
    }
}

/// A finding by what does not change from one search to the next.
fn named(finding: &Finding) -> KeptFault {
    let words = finding.fault.words();
    // What broke is known by its words, and a place that is wrong by where it is.
    let by_place = !matches!(finding.fault, Fault::Broke(_) | Fault::Ends);
    let at = finding.at.filter(|_| by_place);
    KeptFault {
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
trait Earlier {
    fn chain(&self, node: usize) -> std::vec::IntoIter<&KeptNode>;
    fn way(&self, node: usize, to: &[Option<usize>]) -> Way;
}

impl Earlier for Kept {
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
            seed: self.seed,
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
