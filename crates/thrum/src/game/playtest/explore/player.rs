//! One pair of hands: a game of its own on one thread, and the attempts it plays in it.

use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Instant,
};

use thrum_playtest::{
    explore::{
        Archive, Ask, Dice, Fault, Guide, Hands, Moment, Said, Set, Shown, Skip, Spot, Stretch,
        Temper,
    },
    protocol::FailureKind,
};

use super::{
    crew::NO_ATTEMPT,
    hands::{self, Habits},
    sight::{Aim, Body, Eyes, Kind, Reading},
    world::World,
};
use crate::{
    Result,
    game::{
        Game, TestGame,
        playtest::{Condition, Playtest, Source, worker::say},
    },
};

/// Ticks between two looks at the world. Short of this, a player hardly gets from one place to the
/// next.
pub(super) const LOOK: u64 = 4;
/// A place farther away than this is no place. No level is a tenth as large.
const NOWHERE: f32 = 1.0e6;
/// How long somebody has to be falling below everything there is before it counts, in ticks.
const FALLING: u32 = 90;

/// What every pair of hands knows of the game.
#[derive(Clone)]
pub(super) struct Known {
    pub(super) controls: Vec<Hands>,
    pub(super) body: Body,
    /// Words that change by themselves or all the time, and so say nothing of where a play stands.
    pub(super) idle: BTreeSet<u64>,
    /// Things that stay where they are and are few, such as keys: what kind, and where each is.
    pub(super) things: Vec<(Kind, Vec<[f32; 3]>)>,
    /// How wide a cell of the level is, and how tall the player.
    pub(super) cell: f32,
    pub(super) height: f32,
    /// What the player is, in words. None for a game where nobody could be found.
    pub(super) player: Option<String>,
    /// Whether the screen reads the pointer.
    pub(super) screen: bool,
}

impl Default for Known {
    fn default() -> Self {
        Self {
            controls: Vec::new(),
            body: Body::Character,
            idle: BTreeSet::new(),
            things: Vec::new(),
            cell: 1.0,
            height: 1.0,
            player: None,
            screen: false,
        }
    }
}

/// Where one of the game's threads is, for whoever watches that a tick comes to an end.
pub(super) struct Beat {
    /// The attempt and its tick, and when that tick began in milliseconds, or 0 between ticks.
    pub(super) attempt: AtomicU64,
    pub(super) after: AtomicU64,
    pub(super) since: AtomicU64,
    /// Whether it draws the screen after that tick, and does not play one.
    pub(super) drawing: AtomicBool,
}

impl Default for Beat {
    fn default() -> Self {
        Self {
            attempt: AtomicU64::new(NO_ATTEMPT),
            after: AtomicU64::new(0),
            since: AtomicU64::new(0),
            drawing: AtomicBool::new(false),
        }
    }
}

impl Beat {
    /// The attempt this is in, if it is part of the search, and how far that is.
    pub(super) fn moment(&self) -> Moment {
        let attempt = self.attempt.load(Ordering::Relaxed);
        Moment {
            attempt: Some(attempt).filter(|attempt| *attempt != NO_ATTEMPT),
            after: self.after.load(Ordering::Relaxed),
            drawing: self.drawing.load(Ordering::Relaxed),
        }
    }
}

/// Trouble in an attempt, and after how many of its ticks.
#[derive(Clone, Debug)]
pub(super) struct Trouble {
    pub(super) fault: Fault,
    pub(super) what: String,
    pub(super) line: Option<String>,
    pub(super) at: Option<[f32; 3]>,
    pub(super) after: u64,
    /// Whether it broke as the screen was drawn after that tick, and not in the next one.
    pub(super) drawing: bool,
}

/// A look at the world on the way.
pub(super) struct Look {
    pub(super) reading: Reading,
    pub(super) at: Option<[f32; 3]>,
    pub(super) stands: bool,
    /// Whether the player is out of the level, where there is nothing to find however far it goes.
    pub(super) out: bool,
    /// Whether the player was put somewhere since the look before.
    pub(super) put: bool,
    pub(super) tick: u64,
}

/// Decides at every look what is worth keeping.
pub(super) trait Watching {
    /// Whether to keep the world this look saw.
    fn keeps(&mut self, look: &Look) -> bool;
    /// Take a look in, with what was played since the last one kept and the world, if it was kept.
    fn seen(&mut self, look: Look, kept: Option<(Vec<Stretch>, World)>);
}

/// What an attempt came to beside what was seen on the way.
pub(super) struct Played {
    pub(super) hands: Vec<Stretch>,
    pub(super) ticks: u64,
    pub(super) trouble: Option<Trouble>,
    /// The longest a tick took, in nanoseconds, and after how many ticks that was.
    pub(super) slowest: (u64, u64),
}

/// How an attempt is to be played.
pub(super) struct Plan<'a> {
    pub(super) number: u64,
    pub(super) temper: Temper,
    pub(super) ticks: u64,
    pub(super) seed: u64,
    pub(super) habits: &'a Habits,
    /// What to play and nothing after it, for an attempt that goes where somebody went before.
    pub(super) script: Option<&'a [Stretch]>,
    /// Where to go before anything is tried, and whose hands know the way.
    pub(super) guide: Option<(&'a Guide, &'a Archive<Stretch, Arc<World>>)>,
    /// The tick known to end the program or never to end, to stop short of.
    pub(super) breaks: Option<&'a Skip>,
}

impl<'a> Plan<'a> {
    /// The plan of somebody who only goes where others went.
    const fn nothing(habits: &'a Habits) -> Self {
        Self {
            number: 0,
            temper: Temper::Careful,
            ticks: 0,
            seed: 0,
            habits,
            script: None,
            guide: None,
            breaks: None,
        }
    }
}

/// A way through the game from the start of a world.
#[derive(Clone, Debug, Default)]
pub(super) struct Way {
    pub(super) seed: u64,
    pub(super) hands: Vec<Stretch>,
}

impl Way {
    pub(super) fn ticks(&self) -> u64 {
        let ticks = self.hands.iter().map(|stretch| u64::from(stretch.ticks));
        ticks.sum()
    }
}

/// What came of a way played from the start.
#[derive(Default)]
pub(super) struct Walked {
    pub(super) digest: String,
    pub(super) ticks: u64,
    pub(super) trouble: Option<Trouble>,
    pub(super) looks: Vec<Look>,
    /// How long each tick took, in nanoseconds.
    pub(super) took: Vec<u64>,
}

type Goal = (String, Condition);

/// What becomes of a part of a play that may break.
type Broken<T> = std::result::Result<T, Trouble>;

pub(super) struct Player {
    make: fn() -> Game,
    ask: Arc<Ask>,
    pub(super) known: Arc<Known>,
    game: Option<TestGame>,
    pub(super) eyes: Eyes,
    held: Vec<Option<Set>>,
    beat: Arc<Beat>,
    began: Instant,
    /// Whether every tick is told, because one of them ends the program.
    slowly: bool,
    /// What the game's own scenarios call a goal.
    goals: Vec<Goal>,
    /// What the caller calls one, unless a scenario has it by that name.
    asked: Option<Aim>,
}

/// Held by an attempt that has to be played alone.
static ALONE: Mutex<()> = Mutex::new(());

thread_local! {
    static PANICKED: std::cell::RefCell<Option<(String, Option<String>)>> =
        const { std::cell::RefCell::new(None) };
}

/// Keep the words and the line of a panic for the thread it happened on, and print nothing.
pub(super) fn listen_for_panics() {
    std::panic::set_hook(Box::new(|panic| {
        let words = panic.payload_as_str().unwrap_or("a panic with no message");
        let at = panic
            .location()
            .map(|at| format!("{}:{}:{}", at.file(), at.line(), at.column()));
        PANICKED.with_borrow_mut(|first| {
            first.get_or_insert_with(|| (words.to_owned(), at));
        });
    }));
}

/// Do something of the search's own, and make an error of a panic in it. A thread that ended without
/// a word would be waited for.
pub(super) fn or_say<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        let (what, line) = PANICKED.take().unwrap_or_default();
        let line = line.map_or_else(String::new, |line| format!(", at {line}"));
        Err(crate::Error::invalid(
            "the search",
            format!("it panicked: {what}{line}"),
        ))
    })
}

impl Player {
    pub(super) fn new(
        make: fn() -> Game,
        ask: Arc<Ask>,
        known: Arc<Known>,
        beat: Arc<Beat>,
        began: Instant,
    ) -> Self {
        Self {
            make,
            ask,
            known,
            game: None,
            eyes: Eyes::default(),
            held: Vec::new(),
            beat,
            began,
            slowly: false,
            goals: Vec::new(),
            asked: None,
        }
    }

    /// A game at the start of the world with this seed.
    fn begin(&mut self, seed: u64) -> Result<TestGame> {
        let game = (self.make)();
        let mut test = Playtest::bare(seed);
        self.goals.clear();
        for scenario in &game.description.playtests {
            let name = scenario.known()?;
            if self
                .ask
                .scenario
                .as_ref()
                .is_some_and(|asked| asked != name)
            {
                continue;
            }
            let mut told = scenario.play(seed);
            for number in std::mem::take(&mut told.numbers) {
                if let Source::Goal { met, .. } = number.source {
                    self.goals.push((number.name, met));
                }
            }
            if self.ask.scenario.is_some() {
                test.scene = told.scene.take();
            }
        }
        let asked = self.ask.goal.as_deref();
        let own = |asked: &&str| self.goals.iter().all(|(name, _)| name != asked);
        self.asked = asked.filter(own).map(Aim::read);
        let (mut world, _) = game.start_play(&mut test, &self.ask.settings)?;
        // There is a game on every core already.
        world
            .runtime
            .set_execution_mode(thrum_core::sim::ExecutionMode::Serial);
        self.held.clear();
        Ok(world)
    }

    pub(super) fn seed(&self) -> u64 {
        self.ask.seed
    }

    /// The start of the world with this seed.
    pub(super) fn start(&mut self, seed: u64) -> Result<(World, Look)> {
        let mut game = self.begin(seed)?;
        game.hold_on();
        let look = self.look(&game, true);
        let world = game.keep_world();
        self.game = Some(game);
        Ok((world, look))
    }

    /// The game with this world in it.
    fn at(&mut self, world: &World) -> Result<&mut TestGame> {
        let mut game = match self.game.take() {
            Some(game) => game,
            None => self.begin(self.ask.seed)?,
        };
        game.put_back(world)?;
        self.held.clear();
        Ok(self.game.insert(game))
    }

    /// Look at the world. `stands` says whether the player does.
    fn look(&mut self, game: &TestGame, stands: bool) -> Look {
        let known = Arc::clone(&self.known);
        let mut reading = self.eyes.read(game, &known);
        let met = self.goals.iter().map(|(name, met)| {
            let met = met(game).unwrap_or(false);
            (name.as_str(), met)
        });
        reading.add_goals(met, self.asked.as_ref());
        let at = game.player_at(&known.body, &self.eyes).map(|(_, at)| at);
        Look {
            reading,
            at,
            stands: stands && at.is_some(),
            out: false,
            put: false,
            tick: game.committed_tick(),
        }
    }

    /// Play on from a kept world by the way that leads from it, and then as the plan has it.
    pub(super) fn attempt(
        &mut self,
        world: &World,
        way: &[Stretch],
        plan: &Plan<'_>,
        watching: &mut impl Watching,
    ) -> Result<Played> {
        self.at(world)?;
        // This part was played before and went well.
        if self.follow(way, &mut |_, _, _| Ok(())).is_err() {
            self.game = None;
            return Err(crate::Error::invalid(
                "kept world",
                "the way back to it broke, and did not the first time",
            ));
        }
        self.beat.attempt.store(plan.number, Ordering::Relaxed);
        let mut game = self.game.take().expect("a game with a world in it");
        let slowly = self
            .ask
            .slowly
            .filter(|[from, to]| (*from..*to).contains(&plan.number));
        let _alone = slowly.map(|_| ALONE.lock().unwrap_or_else(PoisonError::into_inner));
        self.slowly = slowly.is_some();
        let mut run = Run::new(plan);
        let first = self.look(&game, false);
        run.here = Some(super::sight::spot(&first.reading, first.at, &self.known));
        // Being put somewhere in the very first tick is seen by where it was before that.
        run.feet.step(first.at, self.known.height);
        let bounds = Bounds::of(&game, &self.known);
        run.entity = game
            .player_at(&self.known.body, &self.eyes)
            .map(|(entity, _)| entity);
        watching.seen(first, None);
        let ended = self.run(&mut game, plan, watching, &bounds, &mut run);
        self.beat.attempt.store(NO_ATTEMPT, Ordering::Relaxed);
        self.slowly = false;
        if let Err(trouble) = ended {
            let broke = matches!(trouble.fault, Fault::Broke(_));
            let ticked = !trouble.drawing;
            run.played.trouble = Some(trouble);
            if broke {
                // The tick that broke is part of what was played, or the play would not show it.
                if let Some(last) = run.played.hands.last_mut().filter(|_| ticked) {
                    last.ticks += 1;
                }
                // A panic can leave a lock of the game's poisoned. The next attempt has another.
            } else {
                self.game = Some(game);
            }
        } else {
            self.game = Some(game);
        }
        Ok(run.played)
    }

    fn run(
        &mut self,
        game: &mut TestGame,
        plan: &Plan<'_>,
        watching: &mut impl Watching,
        bounds: &Bounds,
        run: &mut Run,
    ) -> Broken<()> {
        let known = Arc::clone(&self.known);
        // A screen that offers nothing to press when an attempt begins mostly offers nothing until
        // the game is somewhere else, and drawing it takes longer than a tick.
        let place = |game: &TestGame| (game.authority.state.scene, game.authority.state.phase);
        let mut here = place(game);
        let began = run.here.map(|here| here.state);
        let mut screen = known.screen || !self.offered(game, plan, run)?.is_empty();
        let mut script = plan.script.unwrap_or_default().iter();
        let mut led = Led {
            guide: plan.guide,
            ..Led::default()
        };
        while run.played.ticks < plan.ticks {
            let stretch = if plan.script.is_some() {
                let Some(next) = script.next() else { break };
                next.clone()
            } else if let Some(mut next) = led.next(run) {
                next.fresh = run.played.ticks == 0;
                next
            } else {
                if !screen && here != place(game) {
                    here = place(game);
                    screen = !self.offered(game, plan, run)?.is_empty();
                }
                let (habits, dice) = (plan.habits, &mut run.dice);
                let mut stretch =
                    hands::choose(&known.controls, habits, plan.temper, &self.held, dice);
                if screen {
                    let labels = self.offered(game, plan, run)?;
                    stretch.shown = something_to_press(&labels, &mut run.dice, known.screen);
                }
                stretch.fresh = run.played.ticks == 0;
                stretch
            };
            let ticks = u64::from(stretch.ticks).min(plan.ticks - run.played.ticks);
            run.begin_stretch(&stretch);
            self.take_up(game, &stretch, run)?;
            for _ in 0..ticks {
                stop_short(plan, run, false)?;
                self.tick(game, run)?;
                run.at = run.entity.and_then(|entity| game.stands_at(entity));
                run.feet.step(run.at, known.height);
                if let Some(at) = run.at.filter(|at| !bounds.is_outside(*at)) {
                    run.inside = Some(at);
                }
                if run.played.ticks.is_multiple_of(LOOK) {
                    let mut look = self.look(game, run.feet.stands);
                    look.put = std::mem::take(&mut run.feet.put);
                    look.out = look.at.is_some_and(|at| bounds.is_far_out(at, &known));
                    if run.at.is_none() {
                        let player = game.player_at(&known.body, &self.eyes);
                        run.entity = player.map(|(entity, _)| entity);
                        run.at = player.map(|(_, at)| at);
                    }
                    nowhere(game, run)?;
                    let here = super::sight::spot(&look.reading, look.at, &known);
                    run.here = Some(here);
                    let kept = watching.keeps(&look).then(|| {
                        let hands = std::mem::take(&mut run.since);
                        let last = hands.last().expect("a stretch that is being played");
                        run.since.push(Stretch {
                            ticks: 0,
                            fresh: false,
                            again: true,
                            sets: last.sets.clone(),
                            shown: None,
                        });
                        let played = |stretch: &Stretch| stretch.ticks > 0 || !stretch.again;
                        let hands = hands.into_iter().filter(played).collect();
                        (hands, game.keep_world())
                    });
                    watching.seen(look, kept);
                }
                if let Some(trouble) = bounds.left(run, &known) {
                    return Err(self.see_whether_it_ends(game, run, bounds, trouble));
                }
                if led.is_past(run) {
                    break;
                }
            }
        }
        // Nobody may begin again at what is new here, and its picture may break as well.
        if plan.script.is_none() && run.here.map(|here| here.state) != began {
            self.offered(game, plan, run)?;
        }
        Ok(())
    }

    /// The player is outside of the level. Let go of everything for a while, to see whether it falls
    /// or the game takes it back.
    fn see_whether_it_ends(
        &mut self,
        game: &mut TestGame,
        run: &mut Run,
        bounds: &Bounds,
        trouble: Trouble,
    ) -> Trouble {
        let rest = Stretch {
            ticks: 60,
            ..super::meet::resting(0)
        };
        let from = run.at;
        run.begin_stretch(&rest);
        if self.take_up(game, &rest, run).is_err() {
            return trouble;
        }
        for _ in 0..rest.ticks {
            if let Err(broke) = self.tick(game, run) {
                return broke;
            }
            run.at = run.entity.and_then(|entity| game.stands_at(entity));
        }
        let back = run.at.is_none_or(|at| !bounds.is_outside(at));
        let falls = from
            .zip(run.at)
            .is_some_and(|(from, at)| from[1] - at[1] > 1.0);
        let fault = match (back, falls) {
            // The game took it back, so that is what it does with whoever goes there.
            (true, _) => {
                return Trouble {
                    fault: Fault::LeftLevel,
                    what: String::new(),
                    ..trouble
                };
            }
            (_, true) => Fault::FellOut,
            _ => Fault::LeftLevel,
        };
        Trouble { fault, ..trouble }
    }

    fn take_up(&mut self, game: &mut TestGame, stretch: &Stretch, run: &Run) -> Broken<()> {
        if stretch.fresh {
            game.hold_on();
            self.held.clear();
        }
        if let Some(shown) = &stretch.shown {
            self.may_break(run, true, || game.work_screen(shown))?;
        }
        if !stretch.again {
            let known = Arc::clone(&self.known);
            game.hold_all(&known.controls, &mut self.held, &stretch.sets)
                .map_err(|why| broke(FailureKind::Refused, why.to_string(), None, run))?;
        }
        Ok(())
    }

    /// Draw the screen, and say what it offers to press.
    fn offered(&mut self, game: &mut TestGame, plan: &Plan<'_>, run: &Run) -> Broken<Vec<String>> {
        stop_short(plan, run, true)?;
        let (labels, _) = self.may_break(run, true, || game.offered_labels())?;
        Ok(labels)
    }

    /// Run one tick, and say what broke in it.
    fn tick(&mut self, game: &mut TestGame, run: &mut Run) -> Broken<()> {
        let ((), took) = self.may_break(run, false, || game.step())?;
        if took > run.played.slowest.0 {
            run.played.slowest = (took, run.played.ticks);
        }
        run.ticked();
        Ok(())
    }

    /// Run the game's own code, a tick or its frame functions, and say what broke in it or how many
    /// nanoseconds it took. Whoever watches the beat stops the program if it never ends.
    fn may_break<T>(
        &self,
        run: &Run,
        drawing: bool,
        work: impl FnOnce() -> Result<T>,
    ) -> Broken<(T, u64)> {
        if self.slowly {
            say(&Said::At(Moment {
                after: run.played.ticks,
                drawing,
                ..self.beat.moment()
            }));
        }
        watched(&self.beat, self.began, run, drawing, work)
    }

    /// Begin the world with this seed. The rules that make it may break, and they may do so for one
    /// seed in a hundred.
    fn begin_or_break(&mut self, seed: u64) -> Broken<TestGame> {
        let (beat, began) = (Arc::clone(&self.beat), self.began);
        let run = Run::new(&Plan::nothing(&Habits::default()));
        watched(&beat, began, &run, false, || self.begin(seed)).map(|(game, _)| game)
    }

    /// The start of a world with a seed of its own, for an attempt that begins there.
    pub(super) fn start_elsewhere(&mut self, seed: u64, plan: &Plan<'_>) -> Broken<World> {
        stop_short(plan, &Run::new(plan), false)?;
        self.beat.attempt.store(plan.number, Ordering::Relaxed);
        let game = self.begin_or_break(seed);
        self.beat.attempt.store(NO_ATTEMPT, Ordering::Relaxed);
        let mut game = game?;
        game.hold_on();
        let world = game.keep_world();
        self.game = Some(game);
        Ok(world)
    }

    /// Play a part of a way as it was played before.
    fn follow(
        &mut self,
        hands: &[Stretch],
        each: &mut dyn FnMut(&mut Self, &mut TestGame, u64) -> Broken<()>,
    ) -> Broken<()> {
        let mut game = self.game.take().expect("a game with a world in it");
        let mut run = Run::new(&Plan::nothing(&Habits::default()));
        for stretch in hands {
            run.begin_stretch(stretch);
            self.take_up(&mut game, stretch, &run)?;
            for _ in 0..stretch.ticks {
                self.tick(&mut game, &mut run)?;
                each(self, &mut game, run.played.slowest.0)?;
                run.played.slowest = (0, 0);
            }
        }
        self.game = Some(game);
        Ok(())
    }

    /// Play a way from the start of its world in a game that has played nothing else, and say what
    /// came of it. The recording holds at most the last `last` ticks. `draws` has the screen drawn
    /// after every tick, for a way to where that breaks.
    pub(super) fn walk(
        &mut self,
        way: &Way,
        record: Option<(&Path, u64)>,
        looks: bool,
        draws: bool,
    ) -> Result<Walked> {
        let mut walked = Walked::default();
        let mut game = match self.begin_or_break(way.seed) {
            Ok(game) => game,
            Err(trouble) => {
                walked.trouble = Some(trouble);
                return Ok(walked);
            }
        };
        game.hold_on();
        let from = record.map_or(0, |(_, last)| way.ticks().saturating_sub(last));
        if let Some((file, _)) = record.filter(|_| from == 0) {
            game.record_to_file(file)?;
        }
        let mut feet = Feet::default();
        let nothing = Habits::default();
        let run = Run::new(&Plan::nothing(&nothing));
        let picture = |player: &Self, game: &mut TestGame| {
            let drawn = player.may_break(&run, true, || game.offered_labels());
            drawn.map(drop)
        };
        if draws && let Err(trouble) = picture(self, &mut game) {
            walked.trouble = Some(trouble);
            return Ok(walked);
        }
        self.game = Some(game);
        let done = {
            let walked = &mut walked;
            self.follow(&way.hands, &mut |player, game, took| {
                walked.ticks += 1;
                walked.took.push(took);
                if let Some((file, _)) = record.filter(|_| from > 0 && walked.ticks == from) {
                    let _unwritten = game.record_to_file(file);
                }
                if looks {
                    let body = player.known.body.clone();
                    let at = game.player_at(&body, &player.eyes).map(|(_, at)| at);
                    feet.step(at, player.known.height);
                    if walked.ticks.is_multiple_of(LOOK) {
                        walked.looks.push(player.look(game, feet.stands));
                    }
                }
                if draws { picture(player, game) } else { Ok(()) }
            })
        };
        if let Err(mut trouble) = done {
            trouble.after = walked.ticks;
            walked.trouble = Some(trouble);
        }
        // A rule that broke leaves the last whole tick, which the recording ends with.
        if let Some(game) = &self.game {
            walked.digest = format!("{:016x}", game.digest());
        }
        self.game = None;
        Ok(walked)
    }

    /// The game with this world in it, to look at.
    pub(super) fn game_at(&mut self, world: &World) -> Result<&TestGame> {
        self.at(world).map(|game| &*game)
    }

    /// Play these stretches from a world and hand each tick's game to `each`.
    pub(super) fn try_out(
        &mut self,
        world: &World,
        hands: &[Stretch],
        mut each: impl FnMut(&mut Self, &TestGame),
    ) -> Result<bool> {
        self.at(world)?;
        let done = self.follow(hands, &mut |player, game, _| {
            each(player, game);
            Ok(())
        });
        if done.is_err() {
            self.game = None;
        }
        Ok(done.is_ok())
    }

    pub(super) fn read(&mut self, game: &TestGame) -> Reading {
        self.eyes.read(game, &self.known)
    }

    /// Whether what the screen shows depends on where the pointer is.
    pub(super) fn reads_pointer(&mut self, world: &World) -> Result<bool> {
        let game = self.at(world)?;
        let scene = game.authority.state.scene;
        let needs = game.frames[scene].iter().flat_map(|frame| &frame.needs);
        let mut needs = needs.map(|need| need.kind);
        let reads = needs.any(|kind| matches!(kind, crate::frame::NeedKind::Pointer));
        Ok(reads)
    }
}

/// Being led to a place by what others did on the way there.
///
/// The hands of whoever went from here to the next place are played until the player is in another
/// place, and then those that lead on from there. So it does not matter that it stands a little
/// otherwise than they did.
#[derive(Default)]
struct Led<'a> {
    guide: Option<(&'a Guide, &'a Archive<Stretch, Arc<World>>)>,
    /// The place these hands are for, and what of them is left.
    from: Option<Spot>,
    hands: VecDeque<Stretch>,
    /// How often nobody had been here before, or it went on and on.
    lost: u32,
}

impl Led<'_> {
    /// What to do next. None to do as it comes.
    fn next(&mut self, run: &Run) -> Option<Stretch> {
        /// The longest somebody is led, in ticks.
        const LONGEST: u64 = 900;
        let (guide, archive) = self.guide?;
        let here = run.here?;
        if guide.is_there(here) || self.lost > 4 || run.played.ticks > LONGEST {
            self.guide = None;
            return None;
        }
        if self.from != Some(here) || self.hands.is_empty() {
            self.from = Some(here);
            self.hands.clear();
            let Some(node) = guide.next(here) else {
                self.lost += 1;
                return None;
            };
            self.hands.extend(archive.node(node).hands.iter().cloned());
        }
        let mut next = self.hands.pop_front()?;
        if next.again {
            // What was pressed was pressed before these ticks began.
            for set in &mut next.sets {
                if *set == Set::Press {
                    *set = Set::Rest;
                }
            }
            next.again = false;
        }
        Some(next)
    }

    /// Whether the player is where other hands know better how to go on.
    fn is_past(&self, run: &Run) -> bool {
        self.guide.is_some() && self.from.is_some() && self.from != run.here
    }
}

/// Whether the player stands, from where it was the last few ticks.
///
/// What holds it is not asked, because a game may hold it any way. A body on the ground, on a slope
/// or on a lift goes up or down as fast as the tick before. One in the air goes slower or faster,
/// also at the top of a jump, and one that has long been falling goes fast.
#[derive(Clone, Copy, Default)]
struct Feet {
    at: Option<[f32; 3]>,
    rise: Option<f32>,
    stands: bool,
    /// How far it went in the last tick.
    went: f32,
    /// Whether it was put somewhere since the last look.
    put: bool,
}

impl Feet {
    /// Take in where a player as tall as this is after a tick. One that goes farther than half its
    /// height at once, and much farther than the tick before, did not walk there and did not fall.
    fn step(&mut self, at: Option<[f32; 3]>, height: f32) {
        let went = self.at.zip(at).map_or(0.0, |(from, to)| {
            let far = (0..3).map(|axis| (to[axis] - from[axis]).powi(2));
            far.sum::<f32>().sqrt()
        });
        self.put |= went > 0.5 * height && went > 3.0 * self.went;
        self.went = went;
        let rise = self.at.zip(at).map(|(from, to)| to[1] - from[1]);
        self.stands = rise
            .zip(self.rise)
            .is_some_and(|(now, before)| (now - before).abs() < 0.0015 && now.abs() < 0.1);
        (self.at, self.rise) = (at, rise);
    }
}

/// An attempt while it is played.
struct Run {
    dice: Dice,
    played: Played,
    /// What was played since the last world that was kept.
    since: Vec<Stretch>,
    entity: Option<crate::Entity>,
    at: Option<[f32; 3]>,
    /// The place it is in.
    here: Option<Spot>,
    feet: Feet,
    /// Where the player last was inside the level.
    inside: Option<[f32; 3]>,
    falling: u32,
    last_y: f32,
}

impl Run {
    fn new(plan: &Plan<'_>) -> Self {
        Self {
            dice: Dice::of(&[plan.seed, plan.number, 1]),
            played: Played {
                hands: Vec::new(),
                ticks: 0,
                trouble: None,
                slowest: (0, 0),
            },
            since: Vec::new(),
            entity: None,
            at: None,
            here: None,
            feet: Feet::default(),
            inside: None,
            falling: 0,
            last_y: f32::MAX,
        }
    }

    fn begin_stretch(&mut self, stretch: &Stretch) {
        let begun = Stretch {
            ticks: 0,
            ..stretch.clone()
        };
        self.played.hands.push(begun.clone());
        self.since.push(begun);
    }

    fn ticked(&mut self) {
        self.played.ticks += 1;
        for hands in [&mut self.played.hands, &mut self.since] {
            if let Some(stretch) = hands.last_mut() {
                stretch.ticks += 1;
            }
        }
    }
}

fn broke(kind: FailureKind, what: String, line: Option<String>, run: &Run) -> Trouble {
    Trouble {
        fault: Fault::Broke(kind),
        what,
        line,
        at: run.at,
        after: run.played.ticks,
        drawing: false,
    }
}

/// Run the game's own code while somebody watches that it comes to an end.
fn watched<T>(
    beat: &Beat,
    since: Instant,
    run: &Run,
    drawing: bool,
    work: impl FnOnce() -> Result<T>,
) -> Broken<(T, u64)> {
    beat.after.store(run.played.ticks, Ordering::Relaxed);
    beat.drawing.store(drawing, Ordering::Relaxed);
    // An old panic that nobody asked about is not this one.
    let _old = PANICKED.take();
    let began = Instant::now();
    let now = (began - since).as_millis();
    beat.since
        .store(u64::try_from(now).unwrap_or(0).max(1), Ordering::Release);
    let done = catch_unwind(AssertUnwindSafe(|| crate::fault::quietly(work)));
    let took = u64::try_from(began.elapsed().as_nanos()).unwrap_or(u64::MAX);
    beat.since.store(0, Ordering::Release);
    // The panic of a rule comes back as an error that names the rule and its line.
    let (kind, what, line) = match (done, PANICKED.take()) {
        (Ok(Ok(done)), _) => return Ok((done, took)),
        (Ok(Err(why)), first) => {
            let line = why.fault().and_then(|fault| fault.line.clone());
            let kind = if first.is_some() || why.code() == "T0307" {
                FailureKind::Panicked
            } else {
                FailureKind::Refused
            };
            let line = line.or_else(|| first.and_then(|(_, line)| line));
            (kind, why.to_string(), line)
        }
        (Err(_), first) => {
            let (what, line) = first.unwrap_or_else(|| ("a panic with no message".into(), None));
            (FailureKind::Panicked, what, line)
        }
    };
    let what = if drawing && kind == FailureKind::Panicked {
        format!("as the screen was drawn: {what}")
    } else {
        what
    };
    Err(Trouble {
        drawing,
        ..broke(kind, what, line, run)
    })
}

/// Stop short of what is known to end the program or never to end.
fn stop_short(plan: &Plan<'_>, run: &Run, drawing: bool) -> Broken<()> {
    let here = |skip: &&Skip| skip.after == run.played.ticks && skip.drawing == drawing;
    plan.breaks.filter(here).map_or(Ok(()), |skip| {
        Err(Trouble {
            drawing,
            ..broke(skip.how, skip.what.clone(), None, run)
        })
    })
}

/// A label on the screen to press, or a place for the pointer.
fn something_to_press(labels: &[String], dice: &mut Dice, points: bool) -> Option<Shown> {
    if !labels.is_empty() && dice.chance(0.6) {
        return Some(Shown::Click(labels[dice.below(labels.len())].clone()));
    }
    #[expect(clippy::cast_possible_truncation, reason = "a share needs no more")]
    let share = |dice: &mut Dice| dice.share() as f32;
    (points && dice.chance(0.6)).then(|| Shown::Point([share(dice), share(dice)]))
}

fn is_nowhere(at: [f32; 3]) -> bool {
    at.iter()
        .any(|axis| !axis.is_finite() || axis.abs() > NOWHERE)
}

/// Refuse a world in which something stands nowhere.
fn nowhere(game: &TestGame, run: &Run) -> Broken<()> {
    // Every one of a crowd would cost as much as the tick. The player is looked at each time.
    let checked = run.played.ticks.is_multiple_of(LOOK * 8);
    let found = run
        .at
        .filter(|at| is_nowhere(*at))
        .map(|_| "the player".to_owned());
    let found = found.or_else(|| checked.then(|| game.somewhere_else(is_nowhere)).flatten());
    found.map_or(Ok(()), |what| {
        Err(Trouble {
            fault: Fault::Infinite,
            what,
            line: None,
            at: run.at.filter(|at| !is_nowhere(*at)),
            after: run.played.ticks,
            drawing: false,
        })
    })
}

/// Where the level ends, as far as it says so.
struct Bounds {
    low: [f32; 3],
    high: [f32; 3],
    known: bool,
    /// Whether ground without an end lies under it.
    ground: bool,
}

impl Bounds {
    fn of(game: &TestGame, known: &Known) -> Self {
        let state = &game.authority.state;
        let flat = game.level2d();
        let mut own = Self {
            low: [0.0; 3],
            high: [0.0; 3],
            known: false,
            ground: false,
        };
        if flat.piece_count() > 0 {
            let bounds = flat.bounds();
            own.low = [bounds.min.x.float(), bounds.min.y.float(), 0.0];
            own.high = [bounds.max.x.float(), bounds.max.y.float(), 0.0];
            own.known = true;
        } else if state.space3d && state.level3d.recipe.piece_count() > 0 {
            let bounds = game.level3d().bounds();
            own.low = [bounds.min.x, bounds.min.y, bounds.min.z].map(crate::Num::float);
            own.high = [bounds.max.x, bounds.max.y, bounds.max.z].map(crate::Num::float);
            let middle = [0, 2].map(|axis| own.low[axis].midpoint(own.high[axis]));
            let far = |x: f32, z: f32| {
                game.level3d()
                    .ground_height(crate::num(x), crate::num(z))
                    .is_some()
            };
            // Beyond the pieces a rule added, only the scene's own ground is solid.
            let beyond = own.high[0] + 2.0 * known.height;
            own.ground = far(beyond, middle[1]);
            own.known = own.low.iter().chain(&own.high).all(|axis| axis.is_finite());
        }
        own
    }

    fn is_outside(&self, at: [f32; 3]) -> bool {
        self.known && (0..3).any(|axis| at[axis] < self.low[axis] || at[axis] > self.high[axis])
    }

    /// Whether a place is under the level, or more than a step over its edge with no ground there.
    fn is_far_out(&self, at: [f32; 3], known: &Known) -> bool {
        let beside = 1.5 * known.cell;
        let aside =
            |axis: usize| at[axis] < self.low[axis] - beside || at[axis] > self.high[axis] + beside;
        self.known && (at[1] < self.low[1] || !self.ground && (aside(0) || aside(2)))
    }

    /// Whether the player left the level, by falling out of it or over its edge.
    fn left(&self, run: &mut Run, known: &Known) -> Option<Trouble> {
        // Whoever is nowhere did not leave by an edge, and the next look tells of it.
        let at = run.at.filter(|at| self.known && !is_nowhere(*at))?;
        let under = at[1] < self.low[1] - known.height;
        run.falling = if under && at[1] < run.last_y {
            run.falling + 1
        } else {
            0
        };
        run.last_y = at[1];
        let far = 4.0 * known.height.max(known.cell);
        let aside = !self.ground
            && [0, 2]
                .iter()
                .any(|&axis| at[axis] < self.low[axis] - far || at[axis] > self.high[axis] + far);
        let deep = under && at[1] < self.low[1] - 3.0 * far;
        (run.falling >= FALLING || aside || deep).then(|| Trouble {
            fault: Fault::LeftLevel,
            what: "the player".into(),
            line: None,
            // Where it left says where the edge or the hole is. Where it is now does not.
            at: run.inside,
            after: run.played.ticks,
            drawing: false,
        })
    }
}

/// How often a word took a value it had before in the same attempt, for finding the ones that only
/// flicker.
#[derive(Clone, Debug, Default)]
pub(super) struct Flicker {
    pub(super) ticks: u64,
    /// Times a word came back to a value, and times it changed, by the word's number.
    pub(super) back: HashMap<u64, u64>,
}

impl Flicker {
    pub(super) fn add(&mut self, other: &Self) {
        self.ticks += other.ticks;
        for (name, times) in &other.back {
            *self.back.entry(*name).or_default() += times;
        }
    }
}
