//! Many pairs of hands at once, each on a thread with a game of its own, and one table they all
//! work from.

use std::{
    process,
    sync::{
        Arc, Mutex, PoisonError, RwLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use thrum_playtest::explore::{
    Archive, Ask, Attempt, Guide, Learned, Level, Said, Seen, Skip, Stretch, Temper, Thing,
};

use super::{
    hands::Habits,
    player::{Beat, Flicker, Known, Look, Plan, Played, Player, Walked, Watching, Way, or_say},
    sight::{LEVEL, Reading, spot},
    world::World,
};
use crate::{Error, Result, game::Game};

/// The number of an attempt that is no part of the search, such as a way that is played again.
pub(super) const NO_ATTEMPT: u64 = u64::MAX;

/// What everybody plays from. Nobody changes it while attempts are played, so what comes of them
/// does not depend on how many there are at once.
pub(super) struct Table {
    pub(super) archive: Archive<Stretch, Arc<World>>,
    pub(super) known: Arc<Known>,
    pub(super) habits: Habits,
}

/// Something for one pair of hands to do.
#[derive(Clone)]
pub(super) enum Task {
    /// The start of the world with this seed.
    Start(u64),
    /// Play this many ticks from a moment in the archive.
    Play {
        attempt: Attempt,
        /// Where to go first.
        guide: Option<Guide>,
        ticks: u64,
        breaks: Option<Skip>,
    },
    /// Play this many ticks from the start of a world with another seed.
    Elsewhere {
        seed: u64,
        number: u64,
        temper: Temper,
        ticks: u64,
        breaks: Option<Skip>,
    },
    /// Find out what there is to play with.
    Meet(u64),
    /// Go a way of an earlier search from the start, as an attempt.
    Retrace(Way),
    /// The digest of the world kept at this moment.
    Digest(usize),
    /// Do nothing from this moment on, and say where the player is after it.
    Stay { node: usize, ticks: u32 },
    /// Look over the level as it was at this moment, for places that are none of these.
    Survey {
        node: usize,
        places: Vec<([f32; 3], u64, bool)>,
    },
    /// Play a way from its start in a new game, and keep the last ticks of it as a recording.
    Walk {
        way: Way,
        record: Option<(std::path::PathBuf, u64)>,
        looks: bool,
        /// Whether to draw the screen at the end of it.
        draws: bool,
    },
}

/// What came of a task.
pub(super) enum Done {
    Start(Arc<World>, Look),
    Played(Box<Tried>),
    Walked(Box<Walked>),
    Met(Box<Known>),
    Digest(String),
    Stayed(Option<[f32; 3]>),
    Surveyed(Box<Level>),
}

/// An attempt that was made.
pub(super) struct Tried {
    pub(super) learned: Learned<Stretch, Arc<World>>,
    pub(super) played: Played,
    /// Readings of the states it saw that the archive does not know, by their number.
    pub(super) readings: Vec<(u64, Reading)>,
    pub(super) flicker: Flicker,
    /// The level the player was in last.
    pub(super) level: Option<String>,
    /// The seed of a world of its own, for an attempt that began at another start.
    pub(super) elsewhere: Option<u64>,
}

/// Notes an attempt's looks as the archive wants them.
struct Notes<'a> {
    table: &'a Table,
    careful: bool,
    keep: bool,
    seen: Vec<Seen<Stretch, Arc<World>>>,
    readings: Vec<(u64, Reading)>,
    last: Option<Reading>,
    been: std::collections::HashSet<(u64, u64)>,
    kept: std::collections::HashSet<thrum_playtest::explore::Spot>,
    flicker: Flicker,
}

impl<'a> Notes<'a> {
    fn new(table: &'a Table, careful: bool, keep: bool) -> Self {
        Self {
            table,
            careful,
            keep,
            seen: Vec::new(),
            readings: Vec::new(),
            last: None,
            been: std::collections::HashSet::new(),
            kept: std::collections::HashSet::new(),
            flicker: Flicker::default(),
        }
    }
}

impl Watching for Notes<'_> {
    fn keeps(&mut self, look: &Look) -> bool {
        if !self.keep || look.out {
            return false;
        }
        let known = &self.table.known;
        let spot = spot(&look.reading, look.at, known);
        self.table.archive.wants(spot, look.tick, self.careful) && self.kept.insert(spot)
    }

    fn seen(&mut self, look: Look, kept: Option<(Vec<Stretch>, World)>) {
        if look.out {
            return;
        }
        let known = &self.table.known;
        let state = look.reading.state(&known.idle);
        if let Some(last) = &self.last {
            self.flicker.ticks += super::player::LOOK;
            for (word, before) in look.reading.changed(last) {
                if let Some(before) = before {
                    self.been.insert((before.name, before.whole()));
                }
                // A word that comes back to what it was goes to and fro and leads nowhere.
                if !self.been.insert((word.name, word.whole())) {
                    *self.flicker.back.entry(word.name).or_default() += 1;
                }
            }
        }
        let unknown = !self.table.archive.knows(state);
        if unknown && !self.readings.iter().any(|(known, _)| *known == state) {
            self.readings.push((state, look.reading.clone()));
        }
        // Another level is another place altogether, and going there is going on.
        let level = |reading: &Reading| reading.value(LEVEL).map(str::to_owned);
        let jumped = look.put && self.last.as_ref().map(level) == Some(level(&look.reading));
        self.seen.push(Seen {
            jumped,
            spot: spot(&look.reading, look.at, known),
            at: look.at.unwrap_or_default(),
            stands: look.stands,
            tick: look.tick,
            kept: kept.map(|(hands, world)| (hands, Arc::new(world))),
        });
        self.last = Some(look.reading);
    }
}

/// The threads, and how to give them something to do.
pub(super) struct Crew<'t> {
    give: Option<mpsc::Sender<(usize, Task)>>,
    done: mpsc::Receiver<(usize, Result<Done>)>,
    pub(super) table: &'t RwLock<Table>,
}

impl Crew<'_> {
    /// Do all of these, and give back what came of each in the order asked.
    pub(super) fn all(&self, tasks: Vec<Task>) -> Result<Vec<Done>> {
        let count = tasks.len();
        let give = self.give.as_ref().expect("a crew at work");
        for task in tasks.into_iter().enumerate() {
            give.send(task).map_err(|_| gone())?;
        }
        let mut done: Vec<Option<Done>> = std::iter::repeat_with(|| None).take(count).collect();
        for _ in 0..count {
            let (index, came) = self.done.recv().map_err(|_| gone())?;
            done[index] = Some(came?);
        }
        Ok(done.into_iter().flatten().collect())
    }

    /// Do this.
    pub(super) fn one(&self, task: Task) -> Result<Done> {
        Ok(self.all(vec![task])?.remove(0))
    }

    /// The table, to put what was learned on.
    pub(super) fn table(&self) -> std::sync::RwLockWriteGuard<'_, Table> {
        self.table.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// The table, to look at.
    pub(super) fn look(&self) -> std::sync::RwLockReadGuard<'_, Table> {
        self.table.read().unwrap_or_else(PoisonError::into_inner)
    }
}

fn gone() -> Error {
    Error::invalid("playtest worker", "a thread that played the game ended")
}

/// Run `work` with as many threads as were asked for. Stop the program if a tick never ends, and if
/// the search cannot go on.
pub(super) fn with_crew<T>(
    make: fn() -> Game,
    ask: &Arc<Ask>,
    table: &RwLock<Table>,
    began: Instant,
    say: fn(&Said),
    work: impl FnOnce(&Crew<'_>) -> Result<T>,
) -> Result<T> {
    let (give, take) = mpsc::channel::<(usize, Task)>();
    let (answer, done) = mpsc::channel();
    let take = Mutex::new(take);
    let over = AtomicBool::new(false);
    let beats: Vec<_> = (0..ask.jobs.max(1))
        .map(|_| Arc::new(Beat::default()))
        .collect();
    thread::scope(|scope| {
        for beat in &beats {
            let (answer, take) = (answer.clone(), &take);
            let builder = thread::Builder::new().stack_size(8 * 1024 * 1024);
            let hands = move || {
                let known = {
                    let table = table.read().unwrap_or_else(PoisonError::into_inner);
                    Arc::clone(&table.known)
                };
                let mut player = Player::new(make, Arc::clone(ask), known, Arc::clone(beat), began);
                loop {
                    let next = take.lock().unwrap_or_else(PoisonError::into_inner).recv();
                    let Ok((index, task)) = next else { return };
                    let table = table.read().unwrap_or_else(PoisonError::into_inner);
                    let came = or_say(|| player.does(&table, task));
                    drop(table);
                    if answer.send((index, came)).is_err() {
                        return;
                    }
                }
            };
            builder
                .spawn_scoped(scope, hands)
                .map_err(|why| Error::invalid("playtest worker", why.to_string()))?;
        }
        drop(answer);
        let (over, beats) = (&over, &beats);
        scope.spawn(move || {
            let most = Duration::try_from_secs_f64(ask.stuck_after).unwrap_or(Duration::MAX);
            while !over.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(50));
                let now = began.elapsed();
                for beat in beats {
                    let since = beat.since.load(Ordering::Acquire);
                    if since > 0 && now.saturating_sub(Duration::from_millis(since)) > most {
                        say(&Said::Hung(beat.moment()));
                        // Nothing else ends a thread that never comes back.
                        process::exit(0);
                    }
                }
            }
        });
        let mut crew = Crew {
            give: Some(give),
            done,
            table,
        };
        let came = or_say(|| work(&crew));
        if let Err(why) = &came {
            // Threads may still be in a tick, and one of those may never end.
            say(&Said::Failed(why.to_string()));
            process::exit(1);
        }
        crew.give = None;
        over.store(true, Ordering::Relaxed);
        came
    })
}

impl Player {
    /// What there is in a level beside the player: its marks, and the things a rule can tell from
    /// others.
    fn things_at(&mut self, world: &World) -> Result<Vec<Thing>> {
        /// More things of a kind than this are what a level is made of.
        const MANY: usize = 60;
        let known = Arc::clone(&self.known);
        let mut eyes = std::mem::take(&mut self.eyes);
        let game = self.game_at(world)?;
        let _read = eyes.read(game, &known);
        let player = game.player_at(&known.body, &eyes).map(|(entity, _)| entity);
        let mut kinds: std::collections::BTreeMap<_, Vec<[f32; 3]>> =
            std::collections::BTreeMap::new();
        for (entity, kind, at) in game.placed(&eyes) {
            if Some(entity) != player {
                kinds.entry(kind).or_default().push(at);
            }
        }
        let mut things = Vec::new();
        for (kind, places) in kinds {
            if let Some(name) = game
                .telling_name(kind, &eyes)
                .filter(|_| places.len() <= MANY)
            {
                things.extend(places.into_iter().map(|at| Thing {
                    name: name.clone(),
                    at,
                    reached: false,
                }));
            }
        }
        things.extend(game.every_mark().into_iter().map(|(name, at)| Thing {
            name: format!("the mark {name}"),
            at,
            reached: false,
        }));
        self.eyes = eyes;
        Ok(things)
    }

    fn does(&mut self, table: &Table, task: Task) -> Result<Done> {
        self.known = Arc::clone(&table.known);
        match task {
            Task::Start(seed) => {
                let (world, look) = self.start(seed)?;
                Ok(Done::Start(Arc::new(world), look))
            }
            Task::Meet(seed) => Ok(Done::Met(Box::new(self.meet(seed)?))),
            Task::Retrace(way) => {
                let start = table.archive.node(0).world.as_ref();
                let mut notes = Notes::new(table, false, true);
                let plan = Plan {
                    number: NO_ATTEMPT,
                    temper: Temper::Reckless,
                    ticks: way.ticks(),
                    seed: way.seed,
                    habits: &table.habits,
                    script: Some(&way.hands),
                    guide: None,
                    breaks: None,
                };
                let start = start.expect("a start is always kept");
                let played = self.attempt(start, &[], &plan, &mut notes)?;
                let attempt = Attempt {
                    number: NO_ATTEMPT,
                    node: 0,
                    temper: Temper::Reckless,
                };
                Ok(tried(attempt, played, notes, None))
            }
            Task::Digest(node) => {
                let (world, way) = nearest(table, node);
                let mut digest = None;
                self.try_out(world, &way, |_, game| digest = Some(game.digest()))?;
                let digest = match digest {
                    Some(digest) => digest,
                    None => self.game_at(world)?.digest(),
                };
                Ok(Done::Digest(format!("{digest:016x}")))
            }
            Task::Stay { node, ticks } => {
                let (world, mut way) = nearest(table, node);
                way.push(Stretch {
                    fresh: true,
                    ..super::meet::resting(ticks)
                });
                let mut at = None;
                let whole = self.try_out(world, &way, |player, game| {
                    let body = player.known.body.clone();
                    at = game.player_at(&body, &player.eyes).map(|(_, at)| at);
                })?;
                Ok(Done::Stayed(at.filter(|_| whole)))
            }
            Task::Survey { node, places } => {
                let (world, way) = nearest(table, node);
                let mut kept = None;
                self.try_out(world, &way, |_, game| kept = Some(game.keep_world()))?;
                let known = Arc::clone(&self.known);
                let world = kept.as_ref().unwrap_or(world);
                let look = self.game_at(world)?.first_like(&known);
                let things = self.things_at(world)?;
                let game = self.game_at(world)?;
                let level = super::ground::survey(game, look, &known, places, things);
                Ok(Done::Surveyed(Box::new(level)))
            }
            Task::Play {
                attempt,
                guide,
                ticks,
                breaks,
            } => {
                let (world, way) = nearest(table, attempt.node);
                let careful =
                    attempt.temper == Temper::Careful && table.archive.node(attempt.node).careful;
                let mut notes = Notes::new(table, careful, true);
                let plan = Plan {
                    number: attempt.number,
                    temper: attempt.temper,
                    ticks,
                    seed: self.seed(),
                    habits: &table.habits,
                    script: None,
                    guide: guide.as_ref().map(|guide| (guide, &table.archive)),
                    breaks: breaks.as_ref(),
                };
                let played = self.attempt(world, &way, &plan, &mut notes)?;
                Ok(tried(attempt, played, notes, None))
            }
            Task::Elsewhere {
                seed,
                number,
                temper,
                ticks,
                breaks,
            } => {
                let mut notes = Notes::new(table, temper == Temper::Careful, false);
                let plan = Plan {
                    number,
                    temper,
                    ticks,
                    seed: self.seed(),
                    habits: &table.habits,
                    script: None,
                    guide: None,
                    breaks: breaks.as_ref(),
                };
                let played = match self.start_elsewhere(seed, &plan) {
                    Ok(world) => self.attempt(&world, &[], &plan, &mut notes)?,
                    Err(trouble) => Played {
                        hands: Vec::new(),
                        ticks: 0,
                        trouble: Some(trouble),
                        slowest: (0, 0),
                    },
                };
                let attempt = Attempt {
                    number,
                    node: 0,
                    temper,
                };
                Ok(tried(attempt, played, notes, Some(seed)))
            }
            Task::Walk {
                way,
                record,
                looks,
                draws,
            } => {
                let record = record.as_ref().map(|(file, last)| (file.as_path(), *last));
                let walked = self.walk(&way, record, looks, draws)?;
                Ok(Done::Walked(Box::new(walked)))
            }
        }
    }
}

/// The kept world a moment is reached from soonest, and the way from there.
fn nearest(table: &Table, node: usize) -> (&World, Vec<Stretch>) {
    let way = table.archive.way_from_world(node);
    let world = table.archive.node(way[0]).world.as_ref();
    let hands = way[1..]
        .iter()
        .flat_map(|node| &table.archive.node(*node).hands);
    let world = world.expect("a way that starts at a kept world");
    (world, hands.cloned().collect())
}

fn tried(attempt: Attempt, played: Played, notes: Notes<'_>, elsewhere: Option<u64>) -> Done {
    Done::Played(Box::new(Tried {
        learned: Learned {
            attempt,
            seen: notes.seen,
        },
        played,
        readings: notes.readings,
        flicker: notes.flicker,
        level: notes
            .last
            .as_ref()
            .and_then(|last| last.value(LEVEL))
            .map(str::to_owned),
        elsewhere,
    }))
}
