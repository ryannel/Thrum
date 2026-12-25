//! Scenarios that `thrum playtest` plays over many seeds.
//!
//! The declarations below are part of every build, so a game writes one beside its rules without a
//! build choice. What plays them is only in the development builds the tool makes.

use std::path::PathBuf;

use super::{Game, TestGame};
#[cfg(feature = "dev")]
use crate::Error;
use crate::{Event, Random, Result, SceneType, Seconds, runtime::ValueRef};

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
mod explore;
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
mod worker;

type Bot = Box<dyn FnMut(&mut TestGame, &mut Random) -> Result>;
type Condition = Box<dyn Fn(&TestGame) -> Result<bool>>;
type Reading = Box<dyn Fn(&TestGame) -> Result<Option<f64>>>;

/// A registered scenario. Its function runs again for each play, so a bot starts afresh.
#[cfg(feature = "dev")]
pub(super) struct Scenario {
    name: Result<&'static str>,
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "a page plays no trials")
    )]
    describe: Box<dyn Fn(&mut Playtest) + Send + Sync>,
}

/// One play of a scenario: where it starts, who plays, when it ends and what is worth reading.
///
/// A scenario is an ordinary function that a game registers with [`Game::playtest`]. The tool's
/// `thrum playtest` calls it afresh for every seed. A shipped game never plays one.
///
/// ```
/// use thrum::{Playtest, prelude::*};
/// # #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
/// # #[derive(Event)] struct Landed;
/// # #[derive(Resource, Default)] struct Run { coins: u32, cleared: bool }
/// # fn rules(_: Inputs<'_, Controls>, _: Emit<'_, Landed>) {}
/// fn rooftops(test: &mut Playtest) {
///     test.lasts(seconds(30));
///     // A bot sees the game and its own chances before each tick.
///     test.bot(|game, random| {
///         if random.chance(num(0.05)) {
///             game.press(Controls::JUMP);
///         }
///         Ok(())
///     });
///     test.goal("cleared", |game| Ok(game.resource::<Run>()?.cleared));
///     test.number("coins", |game| Ok(game.resource::<Run>()?.coins)).more_is_better();
///     test.count::<Landed>("landings");
/// }
///
/// let _game = Game::new("Skylark")
///     .resource(Run::default())
///     .scene(|scene: &mut Scene| scene.rules(rules))
///     .playtest(rooftops);
/// ```
pub struct Playtest {
    seed: u64,
    scene: Option<ValueRef>,
    lasts: Seconds,
    bot: Option<Bot>,
    recording: Option<PathBuf>,
    /// Pictures are made between the ticks, so that the numbers can ask what was heard.
    #[cfg(feature = "sound")]
    listens: bool,
    ends: Vec<Condition>,
    numbers: Vec<PlaytestNumber>,
}

/// A number a scenario reads from each play, as [`Playtest::number`] returns it.
///
/// ```
/// fn sail(test: &mut thrum::Playtest) {
///     test.number("tick", |game| Ok(game.committed_tick())).less_is_better();
/// }
/// ```
#[cfg_attr(
    any(not(feature = "dev"), target_arch = "wasm32"),
    expect(dead_code, reason = "only the tool's native builds play a scenario")
)]
pub struct PlaytestNumber {
    name: String,
    more_is_better: Option<bool>,
    source: Source,
}

#[cfg_attr(
    any(not(feature = "dev"), target_arch = "wasm32"),
    expect(dead_code, reason = "only the tool's native builds play a scenario")
)]
enum Source {
    /// Ends the play once it holds.
    Goal { met: Condition, reached: bool },
    /// Read once, when the play is over.
    Last(Reading),
    /// Events so far. The function returns how many are waiting to be read.
    Events {
        waiting: fn(&TestGame) -> usize,
        before: usize,
        count: u64,
    },
    /// Times the condition has become true.
    Times {
        met: Condition,
        held: bool,
        count: u64,
    },
}

/// A value a scenario can report as a number.
///
/// ```
/// use thrum::__derive::Measured;
/// assert_eq!(thrum::num(1.5).measured(), Some(1.5));
/// assert_eq!(None::<u32>.measured(), None);
/// ```
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a playtest cannot read `{Self}` as a number",
    note = "return a Num, Seconds, an integer, a float, or an Option of one for a play that has none"
)]
pub trait Measured {
    /// The value as a report holds it, or `None` when this play has none.
    ///
    /// ```
    /// use thrum::{__derive::Measured, seconds};
    /// assert_eq!(seconds(2).measured(), Some(2.0));
    /// ```
    fn measured(self) -> Option<f64>;
}

macro_rules! measured {
    ($($ty:ty),+) => {$(
        impl Measured for $ty {
            fn measured(self) -> Option<f64> {
                Some(f64::from(self))
            }
        }
    )+};
}
measured!(u8, u16, u32, i8, i16, i32, f32, f64);

macro_rules! measured_wide {
    ($($ty:ty),+) => {$(
        impl Measured for $ty {
            #[expect(clippy::cast_precision_loss, reason = "a report shows a few figures")]
            fn measured(self) -> Option<f64> {
                Some(self as f64)
            }
        }
    )+};
}
measured_wide!(u64, i64, usize);

impl Measured for crate::Num {
    fn measured(self) -> Option<f64> {
        Some(f64::from(self.float()))
    }
}

impl Measured for Seconds {
    fn measured(self) -> Option<f64> {
        self.num().measured()
    }
}

impl<T: Measured> Measured for Option<T> {
    fn measured(self) -> Option<f64> {
        self.and_then(Measured::measured)
    }
}

impl Playtest {
    /// The seed of this play, for a scene value that depends on it.
    ///
    /// ```
    /// use thrum::{Playtest, prelude::*};
    /// #[derive(Scene)] struct Cave { layout: u32 }
    /// fn caves(test: &mut Playtest) {
    ///     let layout = u32::try_from(test.seed() % 12).unwrap_or(0);
    ///     test.scene(Cave { layout });
    /// }
    /// ```
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Start in this scene. The game's first scene and its default value are used otherwise.
    ///
    /// ```
    /// use thrum::{Playtest, prelude::*};
    /// #[derive(Scene)] struct Wave(u32);
    /// fn tenth_wave(test: &mut Playtest) { test.scene(Wave(10)); }
    /// ```
    pub fn scene(&mut self, value: impl SceneType) {
        self.scene = Some(std::sync::Arc::new(value));
    }

    /// The longest a play may last, in the game's time. Sixty seconds unless this says otherwise.
    ///
    /// ```
    /// use thrum::{Playtest, seconds};
    /// fn sprint(test: &mut Playtest) { test.lasts(seconds(20)); }
    /// ```
    pub fn lasts(&mut self, time: impl Into<Seconds>) {
        self.lasts = time.into();
    }

    /// Let this bot play. It runs before every tick, reads the game and works its controls.
    ///
    /// The bot plays as a person does, through [`TestGame::press`], [`TestGame::hold`],
    /// [`TestGame::steer`] and the like. One that changes the world itself is refused, because its
    /// play could not be opened again. Draw its hesitations from the [`Random`] it is given: that
    /// follows the play's seed and leaves the world's own chances alone.
    ///
    /// ```
    /// use thrum::{Playtest, prelude::*};
    /// # #[derive(Actions)] struct Pilot { #[bind(Keys::A_D)] steer: Axis }
    /// fn weave(test: &mut Playtest) {
    ///     let mut left = 0;
    ///     test.bot(move |game, random| {
    ///         if left == 0 {
    ///             left = 10 + random.below(20);
    ///             game.steer(Pilot::STEER, random.between(num(-1.0), num(1.0)));
    ///         }
    ///         left -= 1;
    ///         Ok(())
    ///     });
    /// }
    /// ```
    pub fn bot(&mut self, play: impl FnMut(&mut TestGame, &mut Random) -> Result + 'static) {
        self.bot = Some(Box::new(play));
    }

    /// Play the input of a run recorded with `thrum run --record best.thrum-rec`, from the scene it
    /// started in.
    ///
    /// The path starts at the game's folder. The world follows this play's seed and settings, so the
    /// same hands meet different worlds. The play ends with the recording's last tick.
    ///
    /// ```
    /// fn my_best_run(test: &mut thrum::Playtest) { test.recording("runs/best.thrum-rec"); }
    /// ```
    pub fn recording(&mut self, file: impl Into<PathBuf>) {
        self.recording = Some(file.into());
    }

    /// Hear this play, so that a number can ask what a player would have heard. It takes longer: a
    /// picture's frame functions run after every tick. See [`TestGame::listen`].
    ///
    /// ```
    /// use thrum::{Playtest, prelude::*};
    /// const VOICE: SoundAsset = SoundAsset::new("sounds/voice");
    /// fn night(test: &mut Playtest) {
    ///     test.listens();
    ///     test.number("voice", |game| Ok(game.heard().of(VOICE).came_through())).more_is_better();
    /// }
    /// ```
    #[cfg(feature = "sound")]
    pub const fn listens(&mut self) {
        self.listens = true;
    }

    /// End the play once this holds after a tick.
    ///
    /// ```
    /// use thrum::{Playtest, prelude::*};
    /// # #[derive(Resource)] struct Lives(u32);
    /// fn survival(test: &mut Playtest) {
    ///     test.ends_when(|game| Ok(game.resource::<Lives>()?.0 == 0));
    /// }
    /// ```
    pub fn ends_when(&mut self, over: impl Fn(&TestGame) -> Result<bool> + 'static) {
        self.ends.push(Box::new(over));
    }

    /// Count how often plays reach a goal. Reaching it ends the play.
    ///
    /// ```
    /// use thrum::{Playtest, prelude::*};
    /// # #[derive(Phase)] enum Stage { Playing, Cleared }
    /// fn rooftops(test: &mut Playtest) {
    ///     test.goal("cleared", |game| Ok(game.phase::<Stage>()? == Stage::Cleared));
    /// }
    /// ```
    pub fn goal(
        &mut self,
        name: impl Into<String>,
        met: impl Fn(&TestGame) -> Result<bool> + 'static,
    ) {
        let met = Box::new(met);
        self.read(
            name,
            Source::Goal {
                met,
                reached: false,
            },
        )
        .more_is_better();
    }

    /// Read a number when the play is over: a `Num`, a time, any plain number, or an `Option` of one
    /// for a play that may have none.
    ///
    /// ```
    /// use thrum::{Playtest, prelude::*};
    /// # #[derive(Resource)] struct Score { gold: u32, best_time: Option<Seconds> }
    /// fn haul(test: &mut Playtest) {
    ///     test.number("gold", |game| Ok(game.resource::<Score>()?.gold)).more_is_better();
    ///     test.number("time", |game| Ok(game.resource::<Score>()?.best_time)).less_is_better();
    /// }
    /// ```
    pub fn number<T: Measured>(
        &mut self,
        name: impl Into<String>,
        read: impl Fn(&TestGame) -> Result<T> + 'static,
    ) -> &mut PlaytestNumber {
        let last = Source::Last(Box::new(move |game| read(game).map(Measured::measured)));
        self.read(name, last)
    }

    /// Count the events of one type that the rules send.
    ///
    /// ```
    /// use thrum::{Playtest, prelude::*};
    /// #[derive(Event)] struct Jumped;
    /// fn rooftops(test: &mut Playtest) { test.count::<Jumped>("jumps"); }
    /// ```
    pub fn count<E: Event>(&mut self, name: impl Into<String>) -> &mut PlaytestNumber {
        let events = Source::Events {
            waiting: |game| game.authority.events.read::<E>().len(),
            before: 0,
            count: 0,
        };
        self.read(name, events)
    }

    /// Count how many times this becomes true.
    ///
    /// ```
    /// use thrum::{Playtest, prelude::*};
    /// # #[derive(Component)] struct Hero { down: bool }
    /// fn rooftops(test: &mut Playtest) {
    ///     test.times("falls", |game| {
    ///         Ok(game.get::<Hero>(game.character(Player::FIRST)?)?.down)
    ///     })
    ///     .less_is_better();
    /// }
    /// ```
    pub fn times(
        &mut self,
        name: impl Into<String>,
        met: impl Fn(&TestGame) -> Result<bool> + 'static,
    ) -> &mut PlaytestNumber {
        let times = Source::Times {
            met: Box::new(met),
            held: false,
            count: 0,
        };
        self.read(name, times)
    }

    fn read(&mut self, name: impl Into<String>, source: Source) -> &mut PlaytestNumber {
        self.numbers.push(PlaytestNumber {
            name: name.into(),
            more_is_better: None,
            source,
        });
        self.numbers.last_mut().expect("the number just added")
    }
}

impl PlaytestNumber {
    /// Judge a variant better when this number is larger.
    ///
    /// ```
    /// fn rooftops(test: &mut thrum::Playtest) {
    ///     test.number("tick", |game| Ok(game.committed_tick())).more_is_better();
    /// }
    /// ```
    pub const fn more_is_better(&mut self) {
        self.more_is_better = Some(true);
    }

    /// Judge a variant better when this number is smaller.
    ///
    /// ```
    /// fn rooftops(test: &mut thrum::Playtest) {
    ///     test.number("tick", |game| Ok(game.committed_tick())).less_is_better();
    /// }
    /// ```
    pub const fn less_is_better(&mut self) {
        self.more_is_better = Some(false);
    }
}

impl Game {
    /// Register a scenario for `thrum playtest`, which plays it over many seeds and says what
    /// happened. It is known by its function's name. A shipped game contains none of it.
    ///
    /// ```
    /// use thrum::{Playtest, prelude::*};
    /// fn rooftops(test: &mut Playtest) { test.lasts(seconds(30)); }
    /// let _game = Game::new("Skylark").scene(|_: &mut Scene| {}).playtest(rooftops);
    /// ```
    pub fn playtest<F>(mut self, scenario: F) -> Self
    where
        F: Fn(&mut Playtest) + Send + Sync + 'static,
    {
        #[cfg(feature = "dev")]
        {
            let path = crate::names::type_name::<F>();
            let name = path.rsplit("::").next().unwrap_or(path);
            let name = if name.starts_with('{') || name.contains(['(', '<']) {
                Err(Error::invalid(
                    "playtest",
                    "a scenario is known by its function's name, and this one has none. Pass a named function",
                ))
            } else if self
                .description
                .playtests
                .iter()
                .any(|known| known.name.as_ref().is_ok_and(|known| *known == name))
            {
                Err(Error::invalid(
                    format!("playtest {name}"),
                    "two scenarios have this name. Rename one",
                ))
            } else {
                Ok(name)
            };
            self.description.playtests.push(Scenario {
                name,
                describe: Box::new(scenario),
            });
        }
        #[cfg(not(feature = "dev"))]
        let _unused = (&mut self, scenario);
        self
    }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl Scenario {
    /// What this scenario asks of the play of one seed.
    fn play(&self, seed: u64) -> Playtest {
        let mut test = Playtest::bare(seed);
        (self.describe)(&mut test);
        test
    }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl Playtest {
    /// A play that starts as the game does and that nobody said anything about.
    fn bare(seed: u64) -> Self {
        Self {
            seed,
            scene: None,
            lasts: crate::seconds(60),
            bot: None,
            recording: None,
            #[cfg(feature = "sound")]
            listens: false,
            ends: Vec::new(),
            numbers: Vec::new(),
        }
    }
}
