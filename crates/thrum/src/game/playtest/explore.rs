//! A player of the game that nobody wrote, for `thrum playtest --explore`.
//!
//! It knows what the game declares, which is its actions, and reads what the game says of itself,
//! which is everything a rule can store. It plays in rounds. Every attempt of a round starts from a
//! world that some attempt before it reached, holds the controls by chance for a few seconds, and
//! keeps every world that is somewhere new. Chances are drawn from the search's seed and the
//! attempt's number, and a round is taken in whole and in order, so a search repeats however many
//! threads play it.

mod crew;
mod ground;
mod hands;
mod meet;
mod player;
mod sight;
mod since;
mod verdict;
mod world;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io::Read as _,
    sync::{Arc, RwLock},
    thread,
    time::Instant,
};

use thrum_playtest::explore::{Archive, Ask, Attempt, Dice, Guide, Said, Seen, Skip, Temper};

use self::{
    crew::{Crew, Done, Table, Task, Tried},
    hands::Habits,
    player::{Flicker, Known, Look, Trouble, Way},
    sight::{Aim, Bounds, LEVEL, Reading, WHICH, is_kept, spot},
    world::World,
};
use super::worker::{say, unread};
use crate::{Result, game::Game};

/// Attempts in a round.
const ROUND: u64 = 64;
/// Worlds that are begun one after another when a rule breaks at the same tick of every play.
const WORLDS: usize = 4;
/// Rounds with nothing new after which there is nothing more to expect.
const DRY: u32 = 40;
/// The share of the ticks that goes to the search itself. The rest is for long plays and for
/// looking again at what seems wrong.
const SEARCH: f64 = 0.75;
/// The memory for kept worlds, in bytes, and the most and fewest of them.
const MEMORY: usize = 1 << 30;
const MOST: usize = 12_000;
const FEWEST: usize = 200;
/// Values of one word beyond which it says how much, and not where the game stands.
const VALUES: usize = 40;
/// States beyond which the word with the most values is left out.
const STATES: usize = 2_500;
/// How long a play is, at most, that only looks for what goes wrong with time.
const LONG: u64 = 12_000;

/// A search while it goes on.
struct Search<'a> {
    crew: &'a Crew<'a>,
    ask: &'a Ask,
    began: Instant,
    /// The seeds of the worlds that were searched. The last is the one the archive is of.
    worlds: Vec<u64>,
    /// Attempts and ticks so far.
    attempts: u64,
    ticks: u64,
    /// What the game said in each state.
    readings: BTreeMap<u64, Reading>,
    flicker: Flicker,
    /// Ticks in a second of the game.
    rate: u32,
    /// Values each word took, by its number.
    values: HashMap<u64, (String, BTreeSet<String>)>,
    /// Where each level lies, by its name.
    bounds: BTreeMap<String, Bounds>,
    /// What the caller calls an end.
    aim: Option<Aim>,
    /// Every distinct place, whatever the game said there.
    places: BTreeSet<(String, [i32; 3])>,
    /// Troubles, each with where it happened.
    troubles: Vec<Case>,
    /// The slowest ticks: how long, the attempt's way and after how many ticks of the whole.
    slow: Vec<(u64, Way, u64)>,
    quiet: u32,
    /// The attempt this world was begun at.
    blocked_from: u64,
    cut_short: bool,
}

/// Something that went wrong, the way there, and how often it did.
#[derive(Clone)]
struct Case {
    trouble: Trouble,
    way: Way,
    level: String,
    temper: Temper,
    times: u64,
    /// The tick of the world it broke at, if it is the same one every time.
    tick: Option<u64>,
}

/// Be the worker of a search: play, say what was found, and keep it for the next one.
pub(super) fn explore(name: String, rate: u32, make: fn() -> Game, asked: &str) -> Result {
    let ask: Ask = serde_json::from_str(asked).map_err(|why| unread(&why))?;
    // The tool closes this program's input when it goes, which must end a search as well.
    thread::spawn(|| {
        let _over = std::io::stdin().lock().read_to_end(&mut Vec::new());
        std::process::exit(0);
    });
    player::listen_for_panics();
    crate::fault::tell_hangs(|error| say(&Said::Hangs(error)));
    let (ask, began) = (Arc::new(ask), Instant::now());
    let table = RwLock::new(Table {
        archive: Archive::new(FEWEST),
        known: Arc::new(Known::default()),
        habits: Habits::default(),
    });
    let explored = crew::with_crew(make, &ask, &table, began, say, |crew| {
        let Done::Met(known) = crew.one(Task::Meet(ask.seed))? else {
            unreachable!("a task's own answer")
        };
        crew.table().known = Arc::new(*known);
        let mut search = Search {
            crew,
            ask: &ask,
            began,
            worlds: Vec::new(),
            attempts: 0,
            ticks: 0,
            readings: BTreeMap::new(),
            flicker: Flicker::default(),
            rate,
            values: HashMap::new(),
            bounds: BTreeMap::new(),
            aim: ask.goal.as_deref().map(Aim::read),
            places: BTreeSet::new(),
            troubles: Vec::new(),
            slow: Vec::new(),
            quiet: 0,
            blocked_from: 0,
            cut_short: false,
        };
        search.start(ask.seed)?;
        search.play()?;
        search.tell(name)
    })?;
    say(&Said::Explored(Box::new(explored)));
    Ok(())
}

impl Search<'_> {
    /// Begin to search the world with this seed, with nothing known of any other.
    fn start(&mut self, seed: u64) -> Result {
        let Done::Start(world, look) = self.crew.one(Task::Start(seed))? else {
            unreachable!("a task's own answer")
        };
        self.worlds.push(seed);
        self.readings.clear();
        self.values.clear();
        self.bounds.clear();
        self.places.clear();
        self.quiet = 0;
        let room = (MEMORY / world.bytes().max(1)).clamp(FEWEST, MOST);
        self.crew.table().archive = Archive::new(room);
        self.root(world, look);
        Ok(())
    }

    /// The seed of the world that is searched.
    fn world(&self) -> u64 {
        self.worlds.last().copied().unwrap_or(self.ask.seed)
    }

    /// Whether nearly every attempt breaks the same way. A rule that broke by chance at one tick of
    /// a world does at that tick of all its plays, and nobody gets past it.
    fn is_blocked(&self) -> bool {
        let tried = self.attempts - self.blocked_from;
        let broke = self.troubles.iter().filter(|case| {
            matches!(case.trouble.fault, thrum_playtest::explore::Fault::Broke(_))
                && case.way.seed == self.world()
                && case.tick.is_some()
        });
        let most = broke.map(|case| case.times).max().unwrap_or(0);
        tried >= 2 * ROUND && most * 5 > tried * 2 && self.worlds.len() < WORLDS
    }

    fn root(&mut self, world: Arc<World>, look: Look) {
        let mut table = self.crew.table();
        let known = Arc::clone(&table.known);
        let state = look.reading.state(&known.idle);
        table.archive.root(Seen {
            spot: spot(&look.reading, look.at, &known),
            at: look.at.unwrap_or_default(),
            stands: look.stands,
            tick: look.tick,
            jumped: false,
            kept: Some((Vec::new(), world)),
        });
        drop(table);
        self.met(state, look.reading);
    }

    /// Take in a state of the game that was not seen before.
    fn met(&mut self, state: u64, reading: Reading) -> bool {
        let mut new = false;
        if self.readings.contains_key(&state) {
            return false;
        }
        for word in reading.words() {
            let (_, values) = self
                .values
                .entry(word.name)
                .or_insert_with(|| (word.path.clone(), BTreeSet::new()));
            if values.len() <= VALUES {
                new |= values.insert(word.value.clone());
            }
        }
        if let Some((level, bounds)) = reading.value(LEVEL).zip(reading.bounds) {
            self.bounds.entry(level.to_owned()).or_insert(bounds);
        }
        self.readings.insert(state, reading);
        new
    }

    fn breaks(&self, attempt: u64) -> Option<Skip> {
        let mut skip = self.ask.skip.iter();
        skip.find(|skip| skip.attempt == attempt).cloned()
    }

    fn over(&mut self) -> bool {
        self.cut_short |= self.began.elapsed().as_secs_f64() > self.ask.seconds;
        self.cut_short
            || self
                .ask
                .until
                .is_some_and(|until| self.attempts >= until + ROUND)
    }

    fn play(&mut self) -> Result {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            clippy::cast_sign_loss,
            reason = "a share of a number of ticks"
        )]
        let search = (self.ask.ticks as f64 * SEARCH) as u64;
        let mut round = 0;
        while self.ticks < search && self.quiet < DRY && !self.over() {
            self.round(|table, number, dice| {
                let careful = matches!(number % 8, 0 | 2 | 3 | 5);
                let temper = if careful {
                    Temper::Careful
                } else {
                    Temper::Reckless
                };
                if matches!(number % 8, 2 | 7)
                    && let Some((attempt, guide)) = table.archive.aim(number, temper, dice)
                {
                    return Some((attempt, Some(guide)));
                }
                Some((table.archive.choose(number, temper, dice)?, None))
            })?;
            round += 1;
            if self.is_blocked() {
                self.blocked_from = self.attempts;
                self.start(self.world().wrapping_add(1))?;
            }
            if round % 4 == 0 || round == 1 {
                self.unlearn();
                say(&Said::Far {
                    ticks: self.ticks,
                    places: self.places.len(),
                });
            }
        }
        self.unlearn();
        if self.ask.until.is_some() {
            return Ok(());
        }
        self.play_long()
    }

    /// Make one round of attempts, each from where `choose` says.
    fn round(
        &mut self,
        choose: impl Fn(&mut Table, u64, &mut Dice) -> Option<(Attempt, Option<Guide>)>,
    ) -> Result<u64> {
        let mut tasks = Vec::new();
        say(&Said::Round([self.attempts, self.attempts + ROUND]));
        for _ in 0..ROUND {
            let number = self.attempts;
            self.attempts += 1;
            let breaks = self.breaks(number);
            if breaks.is_none() && self.ask.until.is_some_and(|until| number >= until) {
                continue;
            }
            let mut dice = Dice::of(&[self.ask.seed, number, 0]);
            let attempt = choose(&mut self.crew.table(), number, &mut dice);
            let Some((attempt, guide)) = attempt else {
                continue;
            };
            tasks.push(Task::Play {
                attempt,
                // Whoever is led somewhere still has a while to look about there.
                ticks: if guide.is_some() {
                    420
                } else {
                    60 + dice.below(240) as u64
                },
                guide,
                breaks,
            });
        }
        let mut new = 0;
        for done in self.crew.all(tasks)? {
            if let Done::Played(tried) = done {
                new += u64::from(self.take_in(*tried));
            }
        }
        self.quiet = if new > 0 { 0 } else { self.quiet + 1 };
        Ok(new)
    }

    /// Put what came of an attempt with the rest. Says whether it was anywhere or anything new.
    fn take_in(&mut self, tried: Tried) -> bool {
        self.ticks += tried.played.ticks;
        self.flicker.add(&tried.flicker);
        let mut new = false;
        let from = tried.learned.attempt;
        let level = tried.level.clone();
        // Another world's places and words are its own, but what breaks there breaks here.
        if tried.elsewhere.is_none() {
            for (state, reading) in tried.readings {
                new |= self.met(state, reading);
            }
            for seen in &tried.learned.seen {
                let level = self.level_of(seen.spot.state);
                let key = (level, seen.spot.place);
                if !self.places.contains(&key) {
                    self.places.insert(key);
                    new = true;
                }
            }
            let mut table = self.crew.table();
            table.archive.learn(tried.learned);
            table.habits.learn(&tried.played.hands, new);
        }
        let way = |search: &Self, after: u64| {
            let mut way = tried.elsewhere.map_or_else(
                || search.way_to(from.node),
                |seed| Way {
                    seed,
                    hands: Vec::new(),
                },
            );
            way.hands.extend(hands::cut(&tried.played.hands, after));
            way
        };
        let (took, after) = tried.played.slowest;
        if self.slow.len() < 4 || self.slow.iter().any(|slow| slow.0 < took) {
            let way = way(self, after + 1);
            let after = way.ticks();
            self.slow.push((took, way, after));
            self.slow.sort_by_key(|slow| std::cmp::Reverse(slow.0));
            self.slow.truncate(4);
        }
        if let Some(mut trouble) = tried.played.trouble {
            let here = tried.elsewhere.is_none();
            let began = || here.then(|| self.crew.look().archive.node(from.node).at);
            trouble.at = trouble.at.or_else(began);
            if matches!(trouble.fault, thrum_playtest::explore::Fault::Broke(_)) && here {
                self.crew.table().archive.broke(from.node);
            }
            // The tick that breaks is part of what shows it.
            let way = way(self, trouble.after + 1);
            let careful = from.temper == Temper::Careful
                && (tried.elsewhere.is_some() || self.crew.look().archive.node(from.node).careful);
            self.add(Case {
                tick: Some(way.ticks()),
                trouble,
                way,
                level: level.unwrap_or_default(),
                temper: if careful {
                    Temper::Careful
                } else {
                    Temper::Reckless
                },
                times: 1,
            });
        }
        new
    }

    /// Put a case with those that are the same trouble, and keep the shortest way to it.
    fn add(&mut self, case: Case) {
        let cell = self.crew.look().known.cell;
        let same = |known: &&mut Case| {
            let (a, b) = (&known.trouble, &case.trouble);
            let near = known.level == case.level
                && a.at
                    .zip(b.at)
                    .is_none_or(|(a, b)| (0..3).all(|axis| (a[axis] - b[axis]).abs() < 8.0 * cell));
            let said = |trouble: &Trouble| verdict::gist(&trouble.what);
            let spoken = a.line == b.line && (a.line.is_some() || said(a) == said(b));
            a.fault == b.fault
                && match a.fault {
                    thrum_playtest::explore::Fault::Broke(_)
                    | thrum_playtest::explore::Fault::Infinite => spoken,
                    _ => near,
                }
        };
        let Some(known) = self.troubles.iter_mut().find(same) else {
            self.troubles.push(case);
            return;
        };
        known.times += case.times;
        known.temper = known.temper.min(case.temper);
        // The plays of other worlds break at ticks of their own.
        if known.way.seed == case.way.seed && known.tick != case.tick {
            known.tick = None;
        }
        if case.way.ticks() < known.way.ticks() {
            (known.trouble, known.way, known.level) = (case.trouble, case.way, case.level);
        }
    }

    fn level_of(&self, state: u64) -> String {
        let reading = self.readings.get(&state);
        let level = reading.and_then(|reading| reading.value(LEVEL));
        level.unwrap_or_default().to_owned()
    }

    fn way_to(&self, node: usize) -> Way {
        let table = self.crew.look();
        let way = table.archive.way_from_start(node);
        let hands = way[1..]
            .iter()
            .flat_map(|node| &table.archive.node(*node).hands);
        Way {
            seed: self.world(),
            hands: hands.cloned().collect(),
        }
    }

    /// Leave out words that turned out to go to and fro, or to count without an end.
    fn unlearn(&mut self) {
        let known = Arc::clone(&self.crew.look().known);
        let mut idle = known.idle.clone();
        for (name, (path, values)) in &self.values {
            let back = self.flicker.back.get(name).copied().unwrap_or(0);
            let flickers = back >= 24 && back * 300 > self.flicker.ticks;
            let endless = values.len() > VALUES && !path.starts_with(WHICH);
            if (flickers || endless) && !is_kept(path) {
                idle.insert(*name);
            }
        }
        if self.readings.len() > STATES {
            let told = self.values.iter().filter(|(name, _)| !idle.contains(name));
            let most = told
                .filter(|(_, (path, _))| !is_kept(path))
                .max_by_key(|(name, (_, values))| (values.len(), **name));
            idle.extend(most.map(|(name, _)| *name));
        }
        if idle.len() == known.idle.len() {
            return;
        }
        let mut to = HashMap::new();
        for (state, reading) in std::mem::take(&mut self.readings) {
            let next = reading.state(&idle);
            to.insert(state, next);
            self.readings.entry(next).or_insert(reading);
        }
        let mut table = self.crew.table();
        let archive = std::mem::replace(&mut table.archive, Archive::new(1));
        table.archive = archive.told_apart_by(|state| to[&state]);
        table.known = Arc::new(Known {
            idle,
            ..(*known).clone()
        });
    }

    /// Play on for minutes: some from the start of other worlds, whose chances fall otherwise, and
    /// some from the places that took longest to get to.
    fn play_long(&mut self) -> Result {
        let long = (self.ask.ticks / 64).clamp(600, LONG);
        let share = (self.ask.ticks / 8 / long).clamp(4, 24);
        let mut tasks = Vec::new();
        say(&Said::Round([self.attempts, self.attempts + share]));
        for index in 0..share {
            let number = self.attempts;
            self.attempts += 1;
            let temper = if index % 2 == 0 {
                Temper::Careful
            } else {
                Temper::Reckless
            };
            let breaks = self.breaks(number);
            let deep = {
                let table = self.crew.look();
                let cells = table.archive.cells();
                let deep = usize::try_from(1 + index * 7).ok();
                let deep = deep.and_then(|back| cells.len().checked_sub(back));
                deep.map(|cell| cells[cell].node)
            };
            tasks.push(match deep.filter(|_| index % 4 == 3) {
                Some(node) => Task::Play {
                    attempt: Attempt {
                        number,
                        node,
                        temper,
                    },
                    guide: None,
                    ticks: long,
                    breaks,
                },
                None => Task::Elsewhere {
                    seed: Dice::of(&[self.ask.seed, number, 2]).draw() >> 11,
                    number,
                    temper,
                    ticks: long,
                    breaks,
                },
            });
        }
        for done in self.crew.all(tasks)? {
            if let Done::Played(tried) = done {
                self.take_in(*tried);
            }
        }
        Ok(())
    }
}
