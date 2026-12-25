//! The windowless program that plays trials for `thrum playtest`.

use std::{
    collections::BTreeMap,
    io::{self, BufRead as _, Write as _},
    num::NonZeroUsize,
    panic::{AssertUnwindSafe, catch_unwind},
    process::ExitCode,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
};

use thrum_playtest::protocol::{
    Answer, BEAT, Better, End, Failure, FailureKind, MARK, Measure, Offered, Play, Settings, Trial,
};

use super::{Playtest, PlaytestNumber, Scenario, Source};
use crate::{
    Error, Random, Result,
    game::{Game, TestGame, recording::Hands, restart},
    runtime::Resources,
    settings::{self, Owner, Panel, SettingValue},
};

/// The play and tick this program is in, for the beat.
static PLAY: AtomicUsize = AtomicUsize::new(0);
static TICK: AtomicU64 = AtomicU64::new(0);
/// The words and source line of the first panic of this play.
static PANIC: Mutex<Option<(String, Option<String>)>> = Mutex::new(None);

/// Why a play went no further, and whose code said so.
struct Broken {
    who: Option<String>,
    why: Box<Error>,
}

impl From<Error> for Broken {
    fn from(why: Error) -> Self {
        let why = Box::new(why);
        Self { who: None, why }
    }
}

fn by(who: impl Into<String>) -> impl FnOnce(Error) -> Broken {
    let who = Some(who.into());
    move |why| Broken {
        who,
        why: Box::new(why),
    }
}

impl Game {
    /// Be the worker program of `thrum playtest`, whose arguments say which part of it.
    ///
    /// ```no_run
    /// use thrum::{Game, Scene};
    /// fn game() -> Game { Game::new("Skylark").scene(|_: &mut Scene| {}) }
    /// game().__playtest_worker(game);
    /// ```
    #[doc(hidden)]
    pub fn __playtest_worker(self, game: fn() -> Self) -> ExitCode {
        let mut arguments = std::env::args().skip(1);
        let (part, input) = (arguments.next(), arguments.next().unwrap_or_default());
        let done = match part.as_deref() {
            Some("check") => self.check_candidate(&input),
            Some("offer") => self.offer(&input).map(|offered| say(&offered)),
            Some("play") => self.play_trials(game),
            Some("explore") => {
                let (name, rate) = (self.description.name.clone(), self.description.rate);
                super::explore::explore(name, rate, game, &input)
            }
            _ => Err(Error::invalid(
                "playtest worker",
                "expected check, offer, play or explore",
            )),
        };
        match done {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                let _told = writeln!(io::stderr().lock(), "{error}");
                ExitCode::FAILURE
            }
        }
    }

    fn check_candidate(self, pass: &str) -> Result {
        let pass = serde_json::from_str(pass).map_err(|why| unread(&why))?;
        self.verify_dev_rules(&pass)?;
        self.__check_play()
    }

    /// Say what this game has to play, and what the settings asked about come to.
    fn offer(&self, asked: &str) -> Result<Offered> {
        let rules = self.identity()?;
        let (mut scenarios, mut unready) = (Vec::new(), BTreeMap::new());
        for scenario in &self.description.playtests {
            let name = scenario.known()?;
            let test = scenario.play(0);
            test.check(name)?;
            if let Some(Err(why)) = test.recording.as_deref().map(Hands::read) {
                unready.insert(name.to_owned(), why.to_string());
            }
            scenarios.push(name.to_owned());
        }
        let asked: Vec<Settings> = serde_json::from_str(asked).map_err(|why| unread(&why))?;
        let settings = asked
            .into_iter()
            .map(|asked| {
                let (_, panel) = self.with_settings(&asked)?;
                let held = |key: &String| Some((key.clone(), panel.value(key)?.json()));
                Ok(asked.keys().filter_map(held).collect())
            })
            .collect::<Result<_>>()?;
        let (_, panel) = self.with_settings(&Settings::new())?;
        let value = |spec: &thrum_controls::Spec| {
            Some((spec.key().to_owned(), panel.value(spec.key())?.json()))
        };
        Ok(Offered {
            game: self.description.name.clone(),
            rules,
            tick_rate: self.description.rate,
            scenarios,
            unready,
            defaults: panel.controls.specs().iter().filter_map(value).collect(),
            settings,
        })
    }

    /// The rule set's identity, which every recording of a play will hold.
    fn identity(&self) -> Result<String> {
        self.require_rules_module()?;
        let digest = self.__rules_digest().map(str::to_owned);
        digest.ok_or_else(super::super::recording::unchecked)
    }

    fn play_trials(self, game: fn() -> Self) -> Result {
        let rules = self.identity()?;
        std::panic::set_hook(Box::new(|panic| {
            let words = panic.payload_as_str().unwrap_or("a panic with no message");
            let at = panic
                .location()
                .map(|at| format!("{}:{}:{}", at.file(), at.line(), at.column()));
            // A thread that passes a panic on would report it again; the first has the line.
            let mut first = PANIC.lock().unwrap_or_else(PoisonError::into_inner);
            first.get_or_insert_with(|| (words.to_owned(), at));
        }));
        crate::fault::tell_hangs(|error| {
            let id = PLAY.load(Ordering::Acquire);
            say(&Answer::Hangs { id, error });
        });
        say(&Answer::Ready { rules });
        let (asked, plays) = mpsc::channel::<String>();
        // The tool closes this program's input when it goes, which must also end a play that hangs.
        thread::spawn(move || {
            for line in io::stdin().lock().lines().map_while(io::Result::ok) {
                if asked.send(line).is_err() {
                    break;
                }
            }
            std::process::exit(0);
        });
        thread::spawn(|| {
            let mut told = (usize::MAX, 0);
            loop {
                thread::sleep(BEAT);
                let now = (PLAY.load(Ordering::Acquire), TICK.load(Ordering::Relaxed));
                if now != told && now.1 > 0 {
                    say(&Answer::Tick {
                        id: now.0,
                        tick: now.1,
                    });
                    told = now;
                }
            }
        });
        while let Ok(line) = plays.recv() {
            let play: Play = serde_json::from_str(&line).map_err(|why| unread(&why))?;
            TICK.store(0, Ordering::Relaxed);
            PLAY.store(play.id, Ordering::Release);
            let trial = trial(game, &play);
            // The beat stays quiet between plays, so it never speaks for one that is over.
            TICK.store(0, Ordering::Relaxed);
            say(&Answer::Played { id: play.id, trial });
        }
        Ok(())
    }

    /// The game's shared resources with these settings set, and the controls that hold them.
    fn with_settings(&self, asked: &Settings) -> Result<(Vec<crate::runtime::ValueRef>, Panel)> {
        let mut world = Resources::default();
        for resource in &self.description.resources {
            world.install(resource.as_ref(), false);
        }
        let mut panel = Panel::default();
        let shared = || self.description.shared_settings.iter().copied();
        for setting in shared() {
            panel.register(Owner::Shared(setting), |panel| {
                setting.declare(&world, &[], panel)
            })?;
        }
        let mut changed = Vec::new();
        for (key, value) in asked {
            let (_, field) = settings::split(key)?;
            let held = settings::edit_value(&mut panel, key, value)?;
            if let (SettingValue::Number(held), Some(asked)) = (held, value.as_f64()) {
                #[expect(clippy::cast_possible_truncation, reason = "a setting is an f32")]
                let away = (held - asked as f32).abs();
                if away > 0.001 * held.abs().max(1.0) {
                    let why = format!(
                        "{asked} is outside its range or between its steps. The nearest is {held}"
                    );
                    return Err(Error::invalid(key, why));
                }
            }
            let Some(Owner::Shared(setting)) = panel.owner(key) else {
                return Err(Error::invalid(key, "not a shared setting"));
            };
            let next = (setting.edit)(&world, &[], field, held)?;
            world.install(next.as_ref(), false);
            changed.push(next);
        }
        Ok((changed, panel))
    }

    /// Start the world of one play: this scene, seed and these settings, or the recording's start.
    pub(super) fn start_play(
        mut self,
        test: &mut Playtest,
        settings: &Settings,
    ) -> Result<(TestGame, Option<Hands>)> {
        let (changed, _) = self.with_settings(settings)?;
        let set = !changed.is_empty();
        self.description.resources.extend(changed);
        let one = NonZeroUsize::MIN;
        let (mut world, hands) = if let Some(file) = &test.recording {
            let hands = Hands::read(file)?;
            (hands.start(self, test.seed, one)?, Some(hands))
        } else {
            let first = test.scene.take().unwrap_or_else(|| (self.first)());
            let entry = restart::Entry::Ordinary;
            (self.start_with_entry(first, test.seed, one, &entry)?, None)
        };
        if set {
            // A recording begun at the game's entry replays its defaults. This one starts from an
            // image of the world, which holds the settings.
            world.initial_entry = None;
        }
        Ok((world, hands))
    }
}

impl Scenario {
    pub(super) fn known(&self) -> Result<&'static str> {
        match &self.name {
            Ok(name) => Ok(name),
            Err(error) => Err(Error::invalid("playtest", error.why())),
        }
    }
}

impl Playtest {
    /// Refuse a scenario that asks for two things at once, before anything is played.
    fn check(&self, name: &str) -> Result {
        let refuse = |why: String| Err(Error::invalid(format!("playtest {name}"), why));
        if self.recording.is_some() && (self.bot.is_some() || self.scene.is_some()) {
            return refuse(
                "a recording brings its own scene and its own hands. Leave out scene and bot"
                    .into(),
            );
        }
        for (index, number) in self.numbers.iter().enumerate() {
            if number.name == "seconds"
                || self.numbers[..index].iter().any(|n| n.name == number.name)
            {
                return refuse(format!(
                    "`{}` names two numbers. Every play already has `seconds`",
                    number.name
                ));
            }
        }
        Ok(())
    }

    fn step(
        &mut self,
        world: &mut TestGame,
        chances: &mut Random,
        hands: &mut Option<Hands>,
    ) -> std::result::Result<Option<End>, Broken> {
        if let Some(bot) = &mut self.bot {
            let before = (world.committed_tick(), world.edits);
            bot(world, chances).map_err(by("the bot"))?;
            if (world.committed_tick(), world.edits) != before {
                let why = Error::invalid(
                    "bot",
                    "it changed the world or stepped it. A bot only reads the game and works its controls",
                );
                return Err(by("the bot")(why));
            }
        }
        for number in &mut self.numbers {
            if let Source::Events {
                waiting, before, ..
            } = &mut number.source
            {
                *before = waiting(world);
            }
        }
        match hands {
            Some(hands) => {
                if !hands.step(world)? {
                    return Ok(Some(End::InputOver));
                }
            }
            None => world.step()?,
        }
        // Every number sees the tick that ends the play, wherever its goal was declared.
        let mut reached = None;
        for number in &mut self.numbers {
            let end = number
                .after_tick(world)
                .map_err(|why| by(number.name.as_str())(why))?;
            reached = reached.or(end);
        }
        if reached.is_some() {
            return Ok(reached);
        }
        for over in &self.ends {
            if over(world).map_err(by("ends_when"))? {
                return Ok(Some(End::Ended));
            }
        }
        Ok(None)
    }
}

impl PlaytestNumber {
    fn after_tick(&mut self, world: &TestGame) -> Result<Option<End>> {
        match &mut self.source {
            Source::Goal { met, reached } => {
                *reached = met(world)?;
                return Ok(reached.then(|| End::Goal(self.name.clone())));
            }
            Source::Events {
                waiting,
                before,
                count,
            } => {
                *count += waiting(world).saturating_sub(*before) as u64;
            }
            Source::Times { met, held, count } => {
                let holds = met(world)?;
                *count += u64::from(holds && !*held);
                *held = holds;
            }
            Source::Last(_) => {}
        }
        Ok(None)
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a play's events are far below 2^53"
    )]
    fn at_end(self, world: &TestGame) -> std::result::Result<Measure, Broken> {
        let goal = matches!(self.source, Source::Goal { .. });
        let value = match self.source {
            Source::Goal { reached, .. } => Some(f64::from(u8::from(reached))),
            Source::Last(read) => read(world).map_err(by(self.name.as_str()))?,
            Source::Events { count, .. } | Source::Times { count, .. } => Some(count as f64),
        };
        Ok(Measure {
            name: self.name,
            goal,
            better: self
                .more_is_better
                .map(|more| if more { Better::More } else { Better::Less }),
            value,
        })
    }
}

/// Play one trial to its end, whatever that is.
fn trial(game: fn() -> Game, play: &Play) -> Trial {
    *PANIC.lock().unwrap_or_else(PoisonError::into_inner) = None;
    let mut world = None;
    // Thousands of plays would say it thousands of times. The trace of one tick shows what it says.
    let play = || crate::fault::quietly(|| run(game, play, &mut world));
    let ended = catch_unwind(AssertUnwindSafe(play));
    let tick = TICK.load(Ordering::Relaxed);
    // A rule's panic leaves the last finished tick as it was. A check's comes after its own tick.
    let ticks = world.as_ref().map_or(0, TestGame::committed_tick);
    let digest = catch_unwind(AssertUnwindSafe(|| {
        let world: &TestGame = world.as_ref()?;
        Some(format!("{:016x}", world.digest()))
    }));
    let digest = digest.ok().flatten().unwrap_or_default();
    let first = PANIC.lock().unwrap_or_else(PoisonError::into_inner).take();
    let (kind, message, at) = match ended {
        Ok(Ok((end, measures))) => {
            return Trial {
                ticks,
                digest,
                end,
                measures,
            };
        }
        Ok(Err(Broken { who, why })) => {
            let message = who.map_or_else(|| why.to_string(), |who| format!("{who}: {why}"));
            // The world turns a rule's panic into an error that names the rule and the line.
            let line = why.fault().and_then(|fault| fault.line.clone());
            match first {
                Some((_, at)) => (FailureKind::Panicked, message, line.or(at)),
                None if why.code() == "T0307" => (FailureKind::Panicked, message, line),
                None => (FailureKind::Refused, message, line),
            }
        }
        Err(_) => {
            let (message, at) = first.unwrap_or_else(|| ("a panic with no message".into(), None));
            (FailureKind::Panicked, message, at)
        }
    };
    Trial::failed(
        Failure {
            kind,
            message,
            at,
            tick,
        },
        ticks,
        digest,
    )
}

fn run(
    game: fn() -> Game,
    play: &Play,
    world: &mut Option<TestGame>,
) -> std::result::Result<(End, Vec<Measure>), Broken> {
    let game = game();
    let known = game.description.playtests.iter();
    let scenario = known
        .clone()
        .find(|scenario| {
            scenario
                .name
                .as_ref()
                .is_ok_and(|name| *name == play.scenario)
        })
        .ok_or_else(|| {
            let known = known.filter_map(|scenario| scenario.name.as_ref().ok().copied());
            crate::error::unknown_name("playtest", &play.scenario, known)
        })?;
    let mut test = scenario.play(play.seed);
    test.check(&play.scenario)?;
    let last = test.lasts.ticks(game.description.rate).max(1);
    let (started, mut hands) = game.start_play(&mut test, &play.settings)?;
    let world = world.insert(started);
    #[cfg(feature = "sound")]
    if test.listens {
        world.listen()?;
    }
    let mut chances = Random::for_bot(play.seed);
    let mut end = End::TimeUp;
    for tick in 1..=last {
        TICK.store(tick, Ordering::Relaxed);
        if let Some(record) = &play.record {
            if tick == record.from + 1 {
                world.record_to_file(&record.file)?;
            } else if record.until.is_some_and(|last| tick == last + 1) {
                world.recording = None;
                world.recorded_file = None;
            }
        }
        if let Some(over) = test.step(world, &mut chances, &mut hands)? {
            end = over;
            break;
        }
    }
    let numbers = std::mem::take(&mut test.numbers);
    let measures = numbers.into_iter().map(|number| number.at_end(world));
    Ok((end, measures.collect::<std::result::Result<_, _>>()?))
}

/// Write one marked line. What the game printed before it may have left a line open.
pub(super) fn say(value: &impl serde::Serialize) {
    if let Ok(json) = serde_json::to_string(value) {
        let mut out = io::stdout().lock();
        let _told = out.write_all(format!("\n{MARK}{json}\n").as_bytes());
        let _sent = out.flush();
    }
}

pub(super) fn unread(why: &serde_json::Error) -> Error {
    Error::invalid("playtest worker", why.to_string())
}
