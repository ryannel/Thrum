//! What a finished search has to say: what is wrong, how far the game goes and where nobody got.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    path::PathBuf,
    sync::Arc,
};

use thrum_playtest::{
    explore::{
        Back, Cell, Dice, Explored, Fault, Finding, Goal, Level, Milestone, Temper, clusters,
        regions,
    },
    protocol::FailureKind,
};

use super::{
    Case, Search,
    crew::{Done, NO_ATTEMPT, Task},
    player::{Trouble, Walked, Way},
    sight::{self, GOAL, WHICH, is_place},
};
use crate::Result;

/// The longest play that is recorded whole. A longer one is recorded from this long before its end.
const WHOLE: u64 = 4_000;
/// Attempts that have to have tried to get out of somewhere before it counts as shut: so many, and
/// more where there are many places to leave from.
fn enough(places: usize) -> u32 {
    u32::try_from(4 * places).unwrap_or(u32::MAX).max(160)
}
/// Milestones that get a recording.
const RECORDED: usize = 10;
/// Levels that are looked over.
const LEVELS: usize = 6;

/// A message without its numbers and what an entity's ID is written with, by which two of them are one
/// trouble.
pub(super) fn gist(what: &str) -> String {
    what.chars().filter(|c| !c.is_ascii_hexdigit()).collect()
}

/// Places that let nobody out.
struct Shut {
    cells: Vec<u32>,
    /// The places of the level these are at.
    held: BTreeSet<u32>,
    /// Whether only being put back to a start leads out.
    over: bool,
    /// Where a player first came to stand in it, and first of all in any state of the game that
    /// seems to shut it.
    own: usize,
    first: usize,
}

impl Search<'_> {
    /// Look again at what seems wrong, and put everything into a report.
    pub(super) fn tell(mut self, game: String) -> Result<Explored> {
        let (before, uncompared) = match self.earlier() {
            Ok(before) => (before, None),
            Err(why) => (None, Some(why)),
        };
        if let Some(before) = &before {
            self.try_old_ways(before)?;
        }
        let dry = self.quiet >= super::DRY;
        let shut = self.shut_in()?;
        self.differs()?;
        let slow = self.slow()?;
        let milestones = self.milestones();
        let mut findings = self.findings()?;
        findings.extend(shut);
        findings.extend(slow);
        findings.sort_by(|a, b| {
            (a.fault, a.by, std::cmp::Reverse(a.times), a.tick).cmp(&(
                b.fault,
                b.by,
                std::cmp::Reverse(b.times),
                b.tick,
            ))
        });
        let milestones = self.record_milestones(milestones)?;
        let goals = self.goals(&milestones);
        let levels = self.levels()?;
        let since = before
            .map(|before| self.since(&before, &milestones, &mut findings))
            .transpose()?;
        self.keep(&findings)?;
        let table = self.crew.look();
        let known = Arc::clone(&table.known);
        let mut words: Vec<_> = self
            .values
            .iter()
            .filter(|(name, (path, _))| !known.idle.contains(name) && !path.starts_with(WHICH))
            .map(|(_, (path, values))| (path.clone(), values.iter().cloned().collect()))
            .collect();
        words.sort();
        Ok(Explored {
            game,
            version: self.ask.version.clone(),
            seed: self.ask.seed,
            worlds: self.worlds.clone(),
            ticks: self.ticks,
            attempts: self.attempts,
            dry,
            cut_short: self.cut_short,
            gave_up: false,
            controls: known
                .controls
                .iter()
                .map(|c| format!("{}.{}", sight::short(&c.map), c.field))
                .collect(),
            player: known.player.clone(),
            words,
            goals,
            milestones,
            cell: known.cell,
            states: table.archive.states().len(),
            levels,
            findings,
            since,
            uncompared,
        })
    }

    /// Whether this word and value are what the caller or the game calls an end.
    fn is_goal(&self, word: &str, value: &str) -> bool {
        if word.starts_with(GOAL) {
            return value == "true";
        }
        self.aim.as_ref().is_some_and(|aim| aim.is(word, value))
    }

    /// Say of every end that was named whether a play of the search got there.
    fn goals(&self, milestones: &[Milestone]) -> Vec<Goal> {
        let asked = self.aim.as_ref().map(|aim| aim.asked.as_str());
        let words = self.values.values();
        let mut goals: Vec<Goal> = words
            .filter_map(|(path, values)| {
                let goal = path.strip_prefix(GOAL)?;
                let mut met = milestones.iter().filter(|met| met.word == *path);
                let reached = met.find(|met| met.goal).cloned();
                // What holds from the start never came to be, and is no milestone.
                let reached = reached.or_else(|| {
                    let held = values.contains("true");
                    held.then(|| Milestone {
                        word: path.clone(),
                        value: "true".into(),
                        goal: true,
                        tick: self.crew.look().archive.node(0).tick,
                        attempts: Some(0),
                        careful: true,
                        recording: None,
                    })
                });
                let instead = (reached.is_none() && Some(goal) == asked).then(|| self.instead());
                Some(Goal {
                    name: goal.to_owned(),
                    reached,
                    instead,
                })
            })
            .collect();
        goals.sort_by(|a, b| {
            (Some(a.name.as_str()) != asked, &a.name)
                .cmp(&(Some(b.name.as_str()) != asked, &b.name))
        });
        goals
    }

    /// What the word of the caller's goal came to instead, or which words there are.
    fn instead(&self) -> String {
        let word = self.aim.as_ref().map_or("", |aim| aim.word.as_str());
        let words = self.values.values();
        let mut words: Vec<_> = words.filter(|(path, _)| !path.starts_with(GOAL)).collect();
        words.sort();
        let list = |of: &mut dyn Iterator<Item = &str>| of.collect::<Vec<_>>().join(", ");
        if let Some((_, values)) = words.iter().find(|(path, _)| path == word) {
            return format!(
                "{word} was {}",
                list(&mut values.iter().map(String::as_str))
            );
        }
        let told = |path: &&str| !path.starts_with(WHICH) && !path.starts_with("count of ");
        let mut paths = words.iter().map(|(path, _)| path.as_str()).filter(told);
        format!(
            "As far as the search got, the game has no word `{word}`. It has {}",
            list(&mut paths)
        )
    }

    /// The first time each word took each value it did not have at the start.
    pub(super) fn milestones(&self) -> Vec<(Milestone, usize)> {
        let table = self.crew.look();
        let archive = &table.archive;
        let mut first: BTreeMap<u64, (u64, usize, u64, bool)> = BTreeMap::new();
        for cell in archive.cells() {
            let tick = archive.node(cell.node).tick;
            let entry = first
                .entry(cell.spot.state)
                .or_insert((tick, cell.node, cell.found, false));
            if tick < entry.0 {
                (entry.0, entry.1) = (tick, cell.node);
            }
            entry.2 = entry.2.min(cell.found);
            entry.3 |= cell.careful.is_some();
        }
        let start = archive.cells().first().map(|cell| cell.spot.state);
        let begun: BTreeSet<_> = start
            .and_then(|start| self.readings.get(&start))
            .into_iter()
            .flat_map(|reading| reading.words().map(sight::Word::whole))
            .collect();
        let mut said: BTreeMap<u64, (Milestone, usize)> = BTreeMap::new();
        for (state, &(tick, node, found, careful)) in &first {
            let Some(reading) = self.readings.get(state) else {
                continue;
            };
            for word in reading.words() {
                let told = !table.known.idle.contains(&word.name) && !word.path.starts_with(WHICH);
                if begun.contains(&word.whole()) || !told {
                    continue;
                }
                let entry = said.entry(word.whole()).or_insert_with(|| {
                    let milestone = Milestone {
                        word: word.path.clone(),
                        value: word.value.clone(),
                        goal: self.is_goal(&word.path, &word.value),
                        tick: u64::MAX,
                        attempts: None,
                        careful: false,
                        recording: None,
                    };
                    (milestone, node)
                });
                if tick < entry.0.tick {
                    (entry.0.tick, entry.1) = (tick, node);
                }
                // An old way that is played again is no attempt of this search.
                let took = (found != NO_ATTEMPT).then(|| found + 1);
                entry.0.attempts = match (entry.0.attempts, took) {
                    (Some(least), Some(took)) => Some(least.min(took)),
                    (least, took) => least.or(took),
                };
                entry.0.careful |= careful;
            }
        }
        let mut said: Vec<_> = said.into_values().collect();
        said.sort_by(|(a, _), (b, _)| {
            (a.tick, &a.word, &a.value).cmp(&(b.tick, &b.word, &b.value))
        });
        said
    }

    /// Keep a play for the milestones that say most: the ends, then what is seen last of each word.
    fn record_milestones(&self, said: Vec<(Milestone, usize)>) -> Result<Vec<Milestone>> {
        let mut last: BTreeMap<&str, usize> = BTreeMap::new();
        for (index, (milestone, _)) in said.iter().enumerate() {
            last.insert(&milestone.word, index);
        }
        let mut order: Vec<usize> = (0..said.len()).collect();
        order.retain(|&index| {
            let (milestone, _) = &said[index];
            milestone.goal || is_place(&milestone.word) || last[milestone.word.as_str()] == index
        });
        order.sort_by_key(|&index| {
            let (milestone, _) = &said[index];
            let low = milestone.word.starts_with("count of ") || milestone.word.contains(" is ");
            (
                !milestone.goal,
                !is_place(&milestone.word),
                low,
                std::cmp::Reverse(milestone.tick),
            )
        });
        // One play shows everything that came to be in the same moment.
        let mut nodes = BTreeMap::new();
        for index in order {
            let count = nodes.len();
            if count < RECORDED {
                nodes.entry(said[index].1).or_insert(count);
            }
        }
        let mut numbered: Vec<_> = nodes
            .iter()
            .map(|(node, number)| (*number, *node))
            .collect();
        numbered.sort_unstable();
        let tasks = numbered.iter().map(|&(number, node)| Task::Walk {
            way: self.way_to(node),
            record: Some((self.file(&format!("milestone-{}", number + 1)), WHOLE)),
            looks: false,
            draws: false,
        });
        let walked = self.crew.all(tasks.collect())?;
        let went = |number: usize| matches!(&walked[number], Done::Walked(walked) if walked.trouble.is_none());
        Ok(said
            .into_iter()
            .map(|(mut milestone, node)| {
                let number = nodes.get(&node).filter(|number| went(**number));
                milestone.recording =
                    number.map(|number| self.file(&format!("milestone-{}", number + 1)));
                milestone
            })
            .collect())
    }

    pub(super) fn file(&self, name: &str) -> PathBuf {
        self.ask.folder.join(format!("{name}.thrum-rec"))
    }

    /// Play every trouble again from the start of its world in a new game, and keep the play.
    fn findings(&mut self) -> Result<Vec<Finding>> {
        // A case is where its shortest way led, so two that began apart may have come to one place.
        let mut cases = std::mem::take(&mut self.troubles);
        loop {
            let count = cases.len();
            for case in cases {
                self.add(case);
            }
            cases = std::mem::take(&mut self.troubles);
            if cases.len() == count {
                break;
            }
        }
        // Over the edge of the level and down is one thing, wherever along the edge.
        cases
            .retain(|case| case.trouble.fault != Fault::LeftLevel || !case.trouble.what.is_empty());
        cases.sort_by_key(|case| {
            (
                case.trouble.fault,
                case.temper,
                std::cmp::Reverse(case.times),
            )
        });
        let mut found = Vec::new();
        for (index, case) in cases.into_iter().enumerate() {
            let name = format!("finding-{}", index + 1);
            found.push(self.finding(&name, case)?);
        }
        Ok(found)
    }

    /// The last tick on the way to a picture that breaks whose own picture does not, so that a
    /// recording up to there opens. Gives back how the picture broke this time.
    fn last_whole_picture(&self, case: &mut Case, hangs: bool) -> Result<(u64, Option<Trouble>)> {
        // The screen may have been wrong for long before a search drew it.
        let walked = self.walk(case.way.clone(), None, true, !hangs)?;
        if walked.trouble.is_some() {
            let at = walked.looks.last().and_then(|look| look.at);
            case.trouble.at = at.or(case.trouble.at);
            return Ok((walked.ticks.saturating_sub(1), walked.trouble));
        }
        // Nobody comes back from drawing it. It was whole while the game stood elsewhere.
        let idle = &self.crew.look().known.idle;
        let mut states = walked.looks.iter().rev();
        let mut states = states
            .by_ref()
            .map(|look| (look.reading.state(idle), look.tick));
        let now = states.next().map(|(state, _)| state);
        let whole = states.find(|(state, _)| Some(*state) != now);
        let whole = whole.map_or(walked.ticks.saturating_sub(1), |(_, tick)| tick);
        Ok((whole, None))
    }

    fn finding(&self, name: &str, mut case: Case) -> Result<Finding> {
        let ends = [FailureKind::Stuck, FailureKind::Stopped].map(Fault::Broke);
        let hangs = ends.contains(&case.trouble.fault);
        let drawing = case.trouble.drawing;
        // Making the world is no tick, and it would hang again.
        let unmade = hangs && !drawing && case.way.ticks() == 0;
        let mut trouble = None;
        if drawing {
            let whole;
            (whole, trouble) = self.last_whole_picture(&mut case, hangs)?;
            case.way.hands = super::hands::cut(&case.way.hands, whole);
        } else if hangs {
            // Nobody comes back from the last of these ticks.
            let ticks = case.way.ticks();
            case.way.hands = super::hands::cut(&case.way.hands, ticks.saturating_sub(1));
        }
        let last = case.way.ticks();
        let file = self.file(name);
        let mut walked = if unmade {
            Walked::default()
        } else {
            self.walk(case.way.clone(), Some(file.clone()), false, false)?
        };
        walked.trouble = walked.trouble.or(trouble);
        let broke = matches!(case.trouble.fault, Fault::Broke(_));
        let again = walked.trouble.as_ref().map(|trouble| gist(&trouble.what));
        let problem = match (&again, broke && !hangs) {
            (None, true) => Some("played again from the start, it did not happen".to_owned()),
            (Some(what), true) if *what == gist(&case.trouble.what) => None,
            (Some(_), _) => {
                let what = walked.trouble.as_ref().map(|trouble| trouble.what.clone());
                Some(format!(
                    "played again from the start, it broke otherwise: {}",
                    what.unwrap_or_default()
                ))
            }
            (None, false) => None,
        };
        let tick = if broke {
            walked.ticks
        } else {
            last.min(walked.ticks)
        };
        Ok(Finding {
            fault: case.trouble.fault,
            what: case.trouble.what,
            line: case.trouble.line,
            at: case.trouble.at,
            level: case.level,
            tick,
            seed: case.way.seed,
            by: case.temper,
            times: case.times,
            recording: file.exists().then_some(file),
            problem,
            new: false,
        })
    }

    pub(super) fn walk(
        &self,
        way: Way,
        record: Option<PathBuf>,
        looks: bool,
        draws: bool,
    ) -> Result<Walked> {
        let record = record.map(|file| (file, WHOLE));
        let walk = Task::Walk {
            way,
            record,
            looks,
            draws,
        };
        match self.crew.one(walk)? {
            Done::Walked(walked) => Ok(*walked),
            _ => unreachable!("a task's own answer"),
        }
    }

    /// Play some long ways twice from the start, each in a new game, and compare what they come to
    /// with the world that was kept.
    fn differs(&mut self) -> Result {
        let mut nodes: Vec<usize> = {
            let table = self.crew.look();
            let archive = &table.archive;
            let mut cells: Vec<_> = archive.cells().iter().map(|cell| cell.node).collect();
            cells.sort_by_key(|node| std::cmp::Reverse((archive.node(*node).tick, *node)));
            let every = (cells.len() / 6).max(1);
            cells.into_iter().step_by(every).collect()
        };
        nodes.dedup();
        let mut tasks = Vec::new();
        for &node in &nodes {
            for _ in 0..2 {
                tasks.push(Task::Walk {
                    way: self.way_to(node),
                    record: None,
                    looks: false,
                    draws: false,
                });
            }
            tasks.push(Task::Digest(node));
        }
        let done = self.crew.all(tasks)?;
        for (three, node) in done.chunks(3).zip(nodes) {
            let [Done::Walked(one), Done::Walked(other), Done::Digest(kept)] = three else {
                unreachable!("a task's own answer")
            };
            let what = if one.digest != other.digest {
                "the same hands, played twice from the start, came to two worlds"
            } else if one.digest != *kept {
                "the same hands, played on from a world that was put back, came to another world \
                 than from the start. A rule keeps something that is not part of the world"
            } else {
                continue;
            };
            let way = self.way_to(node);
            let trouble = Trouble {
                fault: Fault::Differs,
                what: what.to_owned(),
                line: None,
                at: None,
                after: way.ticks(),
                drawing: false,
            };
            self.add(Case {
                tick: None,
                trouble,
                way,
                level: String::new(),
                temper: Temper::Careful,
                times: 1,
            });
        }
        Ok(())
    }

    /// Play the slowest ticks again, each three times with nothing beside it.
    fn slow(&mut self) -> Result<Vec<Finding>> {
        let most = 1_000_000_000 / u64::from(self.rate.max(1));
        let mut found: Vec<(u64, Way, u64)> = Vec::new();
        for (took, way, tick) in std::mem::take(&mut self.slow) {
            // Another program can hold up any tick, and not the same one each time.
            let mut best = took;
            for _ in 0..3 {
                if best < most {
                    break;
                }
                let walked = self.walk(way.clone(), None, false, false)?;
                let index = usize::try_from(tick).unwrap_or(0).saturating_sub(1);
                best = best.min(walked.took.get(index).copied().unwrap_or(0));
            }
            if best >= most && found.iter().all(|(_, _, known)| *known != tick) {
                found.push((best, way, tick));
            }
        }
        let mut findings = Vec::new();
        for (index, (took, way, tick)) in found.into_iter().enumerate() {
            let file = self.file(&format!("slow-{}", index + 1));
            let seed = way.seed;
            let _walked = self.walk(way, Some(file.clone()), false, false)?;
            #[expect(clippy::cast_precision_loss, reason = "a time in words")]
            let (took, most) = (took as f64 / 1e6, most as f64 / 1e6);
            findings.push(Finding {
                fault: Fault::Slow,
                what: format!(
                    "a tick took {took:.0} ms at best of three on this computer, and a tick lasts {most:.0} ms"
                ),
                line: None,
                at: None,
                level: String::new(),
                tick,
                seed,
                by: Temper::Careful,
                times: 1,
                recording: Some(file),
                problem: None,
                new: false,
            });
        }
        Ok(findings)
    }

    /// Find places that let nobody out, and send more attempts there before saying so.
    fn shut_in(&mut self) -> Result<Vec<Finding>> {
        let mut shut = self.look_for_shut();
        for _ in 0..24 {
            let table = self.crew.look();
            let cells = table.archive.cells();
            let tries = |shut: &Shut| {
                let tries = shut.cells.iter().map(|&cell| cells[cell as usize].whole());
                tries.sum::<u32>()
            };
            let doubtful: Vec<Vec<u32>> = shut
                .iter()
                .filter(|shut| tries(shut) < enough(shut.held.len()))
                // A few at a time, so that something is known of the likeliest when time runs out.
                .take(2)
                .map(|shut| shut.cells.clone())
                .collect();
            drop(table);
            if doubtful.is_empty() || self.over() {
                break;
            }
            let count = doubtful.len() as u64;
            self.round(move |table, number, dice| {
                let cells = &doubtful[usize::try_from(number % count).unwrap_or(0)];
                let cell = cells[dice.below(cells.len())] as usize;
                let temper = if number % 3 == 0 {
                    Temper::Careful
                } else {
                    Temper::Reckless
                };
                Some((table.archive.begin(number, cell, temper), None))
            })?;
            shut = self.look_for_shut();
        }
        let mut findings: Vec<Finding> = Vec::new();
        for shut in shut {
            let index = findings.len() + 1;
            if index > 6 {
                break;
            }
            let Some(found) = self.see_shut(&shut, index)? else {
                continue;
            };
            // An end is one end, wherever the player stands when it comes.
            let same = |known: &Finding| gist(&known.what) == gist(&found.what);
            if found.fault != Fault::Ends || !findings.iter().any(same) {
                findings.push(found);
            }
        }
        Ok(findings)
    }

    /// Places from which every step that was seen leads to a small part of the level and to nothing
    /// else, whatever the game then says. The ones tried most come first, and of those the ones a
    /// player gets to soonest.
    fn look_for_shut(&self) -> Vec<Shut> {
        let table = self.crew.look();
        let archive = &table.archive;
        let cells = archive.cells();
        let levels: BTreeMap<u64, String> = archive
            .states()
            .iter()
            .map(|state| (*state, self.level_of(*state)))
            .collect();
        let mut places: BTreeMap<(&str, [i32; 3]), u32> = BTreeMap::new();
        let mut of: Vec<u32> = Vec::with_capacity(cells.len());
        for cell in cells {
            let next = u32::try_from(places.len()).unwrap_or(u32::MAX);
            let level = levels[&cell.spot.state].as_str();
            of.push(*places.entry((level, cell.spot.place)).or_insert(next));
        }
        let mut wide: BTreeMap<&str, usize> = BTreeMap::new();
        for (level, _) in places.keys() {
            *wide.entry(level).or_default() += 1;
        }
        let steps = archive.steps();
        let spans = regions::spans(&of, places.len(), &steps);
        let after = regions::after(cells.len(), &steps);
        let tick = |cell: usize| archive.node(cells[cell].node).tick;
        let mut small: Vec<usize> = (1..cells.len())
            .filter(|&cell| {
                let wide = wide[levels[&cells[cell].spot.state].as_str()];
                cells[cell].stands && spans[cell] * 10 < wide * 3
            })
            .collect();
        small.sort_by_key(|&cell| (tick(cell), cell));
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        let mut found: Vec<(u32, Shut)> = Vec::new();
        for cell in small {
            let Ok(cell) = u32::try_from(cell) else {
                continue;
            };
            if seen.contains(&cell) {
                continue;
            }
            let group = regions::from(cell, &after);
            seen.extend(&group);
            let tries = group
                .iter()
                .map(|&cell| cells[cell as usize].whole())
                .sum::<u32>();
            if group.contains(&0) {
                continue;
            }
            let held: BTreeSet<u32> = group.iter().map(|&cell| of[cell as usize]).collect();
            let inside: BTreeSet<u32> = group.iter().copied().collect();
            let jumps = archive.jumps().keys();
            let out: BTreeSet<u32> = jumps
                .filter(|(a, b)| inside.contains(a) && !held.contains(&of[*b as usize]))
                .map(|(a, _)| of[*a as usize])
                .collect();
            // Being put somewhere from one spot alone is a portal, or dying of something there.
            if !out.is_empty() && out.len() * 4 < held.len() {
                continue;
            }
            let shut = Shut {
                own: cell as usize,
                first: cell as usize,
                cells: group,
                held,
                over: !out.is_empty(),
            };
            found.push((tries, shut));
        }
        // The same room is there once in each state of the game. The one tried most speaks for all.
        found.sort_by_key(|(tries, _)| std::cmp::Reverse(*tries));
        let mut shut: Vec<(u32, Shut)> = Vec::new();
        for (tries, next) in found {
            let same = |(_, known): &&mut (u32, Shut)| {
                let both = next.held.intersection(&known.held).count();
                both * 2 > next.held.len().min(known.held.len())
            };
            match shut.iter_mut().find(same) {
                Some((all, known)) => {
                    *all += tries;
                    if tick(next.first) < tick(known.first) {
                        known.first = next.first;
                    }
                }
                None => shut.push((tries, next)),
            }
        }
        // Hardly anybody has tried to leave a place that was seen a few times.
        shut.retain(|(tries, _)| *tries >= 4);
        shut.sort_by_key(|(tries, _)| std::cmp::Reverse(*tries));
        shut.into_iter().map(|(_, shut)| shut).collect()
    }

    /// The earliest play that ends in there, if it holds as well as the ones that were tried most.
    /// In its state of the game hardly anybody may have tried to leave.
    fn where_it_shuts(&mut self, shut: &Shut) -> Result<usize> {
        if shut.first == shut.own || self.over() {
            return Ok(shut.own);
        }
        let first = shut.first;
        self.round(move |table, number, _| {
            let temper = if number % 2 == 0 {
                Temper::Careful
            } else {
                Temper::Reckless
            };
            Some((table.archive.begin(number, first, temper), None))
        })?;
        let table = self.crew.look();
        let archive = &table.archive;
        let cells = archive.cells();
        let after = regions::after(cells.len(), &archive.steps());
        let inside =
            u32::try_from(first).map_or_else(|_| Vec::new(), |at| regions::from(at, &after));
        let places: BTreeSet<_> = inside
            .iter()
            .map(|&cell| cells[cell as usize].spot.place)
            .collect();
        let holds = places.len() <= 2 * shut.held.len();
        Ok(if holds { first } else { shut.own })
    }

    /// Make sure that nothing takes the player out of there by itself, and say how it got in.
    fn see_shut(&mut self, shut: &Shut, index: usize) -> Result<Option<Finding>> {
        let start = self.where_it_shuts(shut)?;
        let (first, careful, tries, states) = {
            let table = self.crew.look();
            let cells = shut
                .cells
                .iter()
                .map(|&cell| &table.archive.cells()[cell as usize]);
            let first = &table.archive.cells()[start];
            let careful = cells.clone().any(|cell| cell.careful.is_some());
            let tries: u32 = cells.clone().map(Cell::whole).sum();
            // Where the game ended is told by what it says there last.
            let mut states: Vec<_> = cells.map(|cell| (cell.found, cell.spot.state)).collect();
            states.sort_unstable();
            states.dedup_by_key(|(_, state)| *state);
            (first.clone(), careful, tries, states)
        };
        if tries < enough(shut.held.len()) {
            return Ok(None);
        }
        let Done::Stayed(stayed) = self.crew.one(Task::Stay {
            node: first.node,
            ticks: 360,
        })?
        else {
            unreachable!("a task's own answer")
        };
        let cell = self.crew.look().known.cell;
        let Some(at) = stayed else { return Ok(None) };
        // Whoever does nothing stays, unless something carries it off or the game puts it elsewhere.
        let far = 1.5 * cell;
        if (0..3).any(|axis| (at[axis] - first.at[axis]).abs() > far) {
            return Ok(None);
        }
        // Somebody who can still walk about is not at the end of the game.
        let ends = states.iter().find_map(|(_, state)| self.ends_with(*state));
        let ends = ends.filter(|_| shut.held.len() <= 2);
        // An end somebody can start over from is how a game ends.
        if ends.is_some() && shut.over {
            return Ok(None);
        }
        let way = self.way_to(first.node);
        let (tick, seed) = (way.ticks(), way.seed);
        let file = self.file(&format!("shut-{index}"));
        let _walked = self.walk(way, Some(file.clone()), false, false)?;
        let goals = self.no_goal_from(&shut.cells);
        let mut what = match (&ends, shut.held.len()) {
            (Some(ends), _) => format!("the game stops here, where {ends}"),
            (None, 1 | 2) => "the player no longer gets away from here".to_owned(),
            (None, places) => {
                format!("the player gets in and not out. It is {places} places large")
            }
        };
        let _ = write!(what, ", and none of {tries} attempts led out");
        if shut.over {
            what += " but by being put back to a start";
        }
        if goals && ends.is_none() {
            what += ". The goal is out of reach from here";
        }
        Ok(Some(Finding {
            fault: if ends.is_some() {
                Fault::Ends
            } else {
                Fault::ShutIn
            },
            what,
            line: None,
            at: Some(first.at),
            level: self.level_of(first.spot.state),
            tick,
            seed,
            by: if careful {
                Temper::Careful
            } else {
                Temper::Reckless
            },
            times: u64::from(tries),
            recording: Some(file),
            problem: None,
            new: false,
        }))
    }

    /// What the game said on the way into a state that stops it: its phase, its scene, or a goal.
    fn ends_with(&self, state: u64) -> Option<String> {
        let start = self.crew.look().archive.states()[0];
        let (now, start) = (self.readings.get(&state)?, self.readings.get(&start)?);
        let changed = now.changed(start).into_iter().find(|(word, _)| {
            matches!(word.path.as_str(), "phase" | "scene") || self.is_goal(&word.path, &word.value)
        });
        changed.map(|(word, _)| format!("{} is {}", word.path, word.value))
    }

    /// Whether the search met a goal, and met none from any of these places.
    fn no_goal_from(&self, inside: &[u32]) -> bool {
        let table = self.crew.look();
        let cells = table.archive.cells();
        let met: BTreeSet<u64> = self
            .readings
            .iter()
            .filter(|(_, reading)| {
                reading
                    .words()
                    .any(|word| self.is_goal(&word.path, &word.value))
            })
            .map(|(state, _)| *state)
            .collect();
        let ends: Vec<u32> = (0..cells.len())
            .filter(|&cell| met.contains(&cells[cell].spot.state))
            .filter_map(|cell| u32::try_from(cell).ok())
            .collect();
        let leads = regions::leads_to(cells.len(), &table.archive.steps(), &ends);
        !ends.is_empty() && inside.iter().all(|&cell| !leads[cell as usize])
    }

    /// Every level the player was in, looked over for where it was not.
    fn levels(&self) -> Result<Vec<Level>> {
        let mut levels: Vec<(String, usize)> = Vec::new();
        let mut places: BTreeMap<(String, [i32; 3]), Been> = BTreeMap::new();
        let mut backs: BTreeMap<String, Vec<Left>> = BTreeMap::new();
        {
            let table = self.crew.look();
            let archive = &table.archive;
            let mut put: BTreeMap<u32, u64> = BTreeMap::new();
            for ((from, _), times) in archive.jumps() {
                *put.entry(*from).or_default() += times;
            }
            for (index, cell) in archive.cells().iter().enumerate() {
                let level = self.level_of(cell.spot.state);
                if levels.iter().all(|(known, _)| *known != level) {
                    levels.push((level.clone(), cell.node));
                }
                let times = u32::try_from(index).ok().and_then(|index| put.get(&index));
                let times = times.copied().unwrap_or(0);
                backs
                    .entry(level.clone())
                    .or_default()
                    .push((cell.at, times, cell.visits));
                let tick = archive.node(cell.node).tick;
                let place =
                    places
                        .entry((level, cell.spot.place))
                        .or_insert((cell.at, tick, cell.stands));
                place.1 = place.1.min(tick);
                if cell.stands && !place.2 {
                    (place.0, place.2) = (cell.at, true);
                }
            }
        }
        levels.truncate(LEVELS);
        let tasks = levels.iter().map(|(level, node)| {
            let here = places.iter().filter(|((of, _), _)| of == level);
            Task::Survey {
                node: *node,
                places: here.map(|(_, place)| *place).collect(),
            }
        });
        let looked = self.crew.all(tasks.collect())?;
        let cell = self.crew.look().known.cell;
        Ok(looked
            .into_iter()
            .zip(levels)
            .map(|(looked, (name, _))| {
                let Done::Surveyed(level) = looked else {
                    unreachable!("a task's own answer")
                };
                let mut back = put_back(backs.get(&name).map_or(&[], Vec::as_slice), cell);
                // Somebody who falls out of the level and starts over is told of as falling out.
                back.retain(|back| {
                    let solid = level.solid.iter();
                    let lowest = solid.map(|solid| solid[1]).fold(f32::MAX, f32::min);
                    lowest > f32::MAX / 2.0 || back.at[1] > lowest
                });
                Level {
                    name,
                    back,
                    ..*level
                }
            })
            .collect())
    }
}

/// A place, the tick somebody was first there, and whether anybody stood.
type Been = ([f32; 3], u64, bool);
/// A place, how often the game put a player elsewhere from there, and how often one was there.
type Left = ([f32; 3], u64, u64);

/// Where the game puts players back, out of how often it did from each place and how often somebody
/// was seen there. A button that starts over does it now and then from everywhere.
fn put_back(places: &[Left], cell: f32) -> Vec<Back> {
    let often = |(_, times, visits): &&Left| *times * 20 >= *visits && *times > 0;
    let put: Vec<_> = places.iter().filter(often).collect();
    let at: Vec<_> = put.iter().map(|place| place.0).collect();
    let mut back: Vec<Back> = clusters(&at, 2.0 * cell)
        .into_iter()
        .map(|group| {
            let most = group.iter().max_by_key(|&&index| put[index].1);
            Back {
                at: most.map_or([0.0; 3], |&index| at[index]),
                times: group.iter().map(|&index| put[index].1).sum(),
            }
        })
        .filter(|back| back.times >= 3)
        .collect();
    back.sort_by_key(|back| std::cmp::Reverse(back.times));
    back.truncate(12);
    back
}

/// A player's chances for looking again, apart from those of the search.
pub(super) fn chances(seed: u64, number: u64) -> Dice {
    Dice::of(&[seed, number, 3])
}
