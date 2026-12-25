//! Characters with a mind of their own: [`Walker3d`] is told where to go, and [`step`] finds the way
//! over the level, steers everybody clear of each other, moves them and looks and listens for them.
//! ```
//! use thrum::prelude::*;
//! const GROUND: Layer = Layer::new("ground");
//! fn meet(mut walkers: Query<&mut Walker3d>) {
//!     for walker in &mut walkers {
//!         walker.walk_to(vec3(0, 0, 0));
//!     }
//! }
//! fn square(scene: &mut Scene) {
//!     scene.ground(Ground::flat().on(GROUND));
//!     scene.rules((meet, walkers3d::step));
//! }
//! # Game::new("Square").scene(square).test().unwrap();
//! ```

use std::panic::Location;

use crate::{
    Body3d, Collider3d, DoorUsed3d, Emit, Entity, Layer, Layers, Num, Params, Players, Query,
    Ragdoll, Result, Seconds, Tick, Transform3d, Vec3, Without, num,
};

mod doors;
mod ground;
mod held;
mod notice;
mod orders;
mod senses;
mod told;
mod walk;
mod walkable;
#[cfg(feature = "dev")]
pub(crate) mod words;

pub use ground::WalkersGround3d;
pub(crate) use ground::take_over;
pub use senses::{Noises3d, Noticed3d, Senses3d};
pub use walkable::{Walkable3d, WalkableLoan, Workers};

use doors::{Doors, Gates, Hand};
use ground::On;
use orders::{Leg, Mind, Order};
use told::{Aside, Told};

/// How far short of somebody an order ends that says nothing of it, in metres.
const SHORT: Num = num(1.0);

/// Where an order sends a walker: a place, an entity, whose place it follows, or what somebody noticed.
/// ```
/// use thrum::prelude::*;
/// assert_eq!(Goal3d::from(vec3(1, 0, 2)), Goal3d::Place(vec3(1, 0, 2)));
/// ```
#[derive(crate::Data, Copy)]
pub enum Goal3d {
    /// A place on the ground, or near it.
    /// ```
    /// use thrum::prelude::*;
    /// const HOME: fn(Vec3) -> Goal3d = Goal3d::Place;
    /// ```
    Place(Vec3),
    /// An entity, wherever it is.
    /// ```
    /// use thrum::prelude::*;
    /// const PREY: fn(Entity) -> Goal3d = Goal3d::Entity;
    /// ```
    Entity(Entity),
    /// Whom or what somebody noticed: to within a metre of whom he sees, and to the place of anybody or
    /// anything else, which he does not forget on the way.
    /// ```
    /// use thrum::prelude::*;
    /// const THIEF: fn(Noticed3d) -> Goal3d = Goal3d::Noticed;
    /// ```
    Noticed(Noticed3d),
}

impl Goal3d {
    /// The place it is, unless an entity has to be asked.
    const fn place(&self) -> Option<Vec3> {
        match self {
            Self::Place(place) => Some(*place),
            Self::Entity(_) => None,
            Self::Noticed(noticed) => Some(noticed.place),
        }
    }
}

impl From<Vec3> for Goal3d {
    fn from(place: Vec3) -> Self {
        Self::Place(place)
    }
}

impl From<Entity> for Goal3d {
    fn from(entity: Entity) -> Self {
        Self::Entity(entity)
    }
}

impl From<Noticed3d> for Goal3d {
    fn from(noticed: Noticed3d) -> Self {
        Self::Noticed(noticed)
    }
}

/// How a walker's order goes, from [`Walker3d::going`].
/// ```
/// use thrum::prelude::*;
/// fn stuck(walker: &Walker3d) -> bool { matches!(walker.going(), Going::Waiting | Going::NoWay) }
/// ```
#[derive(crate::Data, Copy, Default, Eq)]
#[non_exhaustive]
pub enum Going {
    /// It stands where it was sent, or was never sent anywhere.
    /// ```
    /// use thrum::prelude::*;
    /// fn at_his_post(guard: &Walker3d) -> bool { guard.going() == Going::Arrived }
    /// assert!(at_his_post(&Walker3d::new()));
    /// ```
    #[default]
    Arrived,
    /// It is on its way.
    /// ```
    /// use thrum::prelude::*;
    /// fn clip(walker: &Walker3d) -> &'static str {
    ///     if walker.going() == Going::Walking { "Walk" } else { "Idle" }
    /// }
    /// assert_eq!(clip(&Walker3d::new()), "Idle");
    /// ```
    Walking,
    /// Its way is shut for now, or not found yet.
    /// ```
    /// use thrum::prelude::*;
    /// fn looks_round(walker: &Walker3d) -> bool { walker.going() == Going::Waiting }
    /// assert!(!looks_round(&Walker3d::new()));
    /// ```
    Waiting,
    /// No way leads there. It goes as near as it can, and sets off again when a way opens.
    /// ```
    /// use thrum::prelude::*;
    /// fn give_up(mut lost: Query<&mut Walker3d>) {
    ///     for walker in &mut lost {
    ///         if walker.going() == Going::NoWay {
    ///             walker.walk_to(vec3(0, 0, 0));
    ///         }
    ///     }
    /// }
    /// ```
    NoWay,
    /// It stands at a shut door, which it opens, tries or forces, as it does with doors.
    /// ```
    /// use thrum::prelude::*;
    /// fn reaches_out(walker: &Walker3d) -> bool { matches!(walker.going(), Going::AtDoor(_)) }
    /// assert!(!reaches_out(&Walker3d::new()));
    /// ```
    AtDoor(Entity),
    /// It is in the air, or slid off the ground it can walk on.
    /// ```
    /// use thrum::prelude::*;
    /// fn shouts(walker: &Walker3d) -> bool { walker.going() == Going::Falling }
    /// assert!(!shouts(&Walker3d::new()));
    /// ```
    Falling,
}

/// Somebody who finds his own way: a guard, a shopper, a deer. He stands on the ground with an upright
/// [`Collider3d::capsule`] and goes where a rule tells him once [`step`] is among the scene's rules.
///
/// An order stands until another is given. The same word again is the same order, and only its goal
/// moves, so a rule gives its orders every tick.
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// #[derive(Component)] struct Guard;
/// fn post(mut entities: Entities) {
///     entities.spawn((
///         Transform3d::at(4, 0, 0),
///         Collider3d::capsule(0.35, 1.8).standing(),
///         Walker3d::new().walks(1.4).runs(4),
///         Guard,
///     ));
/// }
/// fn guard(mut guards: Query<&mut Walker3d, With<Guard>>) {
///     for walker in &mut guards {
///         walker.walk_to(vec3(-4, 0, 0));
///     }
/// }
/// fn yard(scene: &mut Scene) {
///     scene.ground(Ground::flat().on(GROUND));
///     scene.on_enter(post);
///     scene.rules((guard, walkers3d::step));
/// }
/// # fn main() -> Result {
/// let mut game = Game::new("Guard").scene(yard).test()?;
/// let guard = { game.step()?; game.single::<With<Guard>>()? };
/// game.step_until(seconds(8), |game| Ok(game.get::<Walker3d>(guard)?.arrived()))
/// # }
/// ```
#[derive(crate::Component)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own about the order"
)]
pub struct Walker3d {
    walks: Num,
    runs: Num,
    on: On,
    /// Whether more layers were named than there is room for.
    crowded: bool,
    room: Num,
    order: Option<Order>,
    runs_there: bool,
    /// Whether the next order is to be run, and how near it goes to somebody, as a rule said before
    /// giving it.
    hurries: bool,
    nears: Option<Num>,
    /// How near his order goes to somebody.
    short: Num,
    /// Whether the order was given since the last step.
    fresh: bool,
    /// The tick the order was given in.
    since: u64,
    face: Option<Vec3>,
    thrown: Vec3,
    going: Going,
    stood: Seconds,
    velocity: Vec3,
    /// How much it turned in the tick it last steered, in turns, which it goes on to while it glides.
    turns: Num,
    /// The place it goes to, as its order last had it, and how far off that was when it last stopped.
    goal: Vec3,
    left: Num,
    /// Ticks it has got nowhere, up to a few seconds.
    slow: u8,
    /// How many people away what does not give is, when it is held up by that.
    shut: Option<u8>,
    /// Where a round or a search has come to, and the memory that waits for him to get there.
    leg: Leg,
    mind: Mind,
    /// What he does with doors.
    doors: Hand,
    notes: Aside<Told>,
}

impl Default for Walker3d {
    fn default() -> Self {
        Self::new()
    }
}

impl Walker3d {
    /// Somebody who walks at 1.4 m a second, runs at 4 and stands until he is told to go somewhere.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Walker3d::new().going(), Going::Arrived);
    /// ```
    pub const fn new() -> Self {
        Self {
            walks: num(1.4),
            runs: num(4.0),
            on: [None; 4],
            crowded: false,
            room: num(0.15),
            order: None,
            runs_there: false,
            hurries: false,
            nears: None,
            short: SHORT,
            fresh: false,
            since: 0,
            face: None,
            thrown: Vec3::ZERO,
            going: Going::Arrived,
            stood: Seconds::ZERO,
            velocity: Vec3::ZERO,
            turns: Num::ZERO,
            goal: Vec3::ZERO,
            left: Num::ZERO,
            slow: 0,
            shut: None,
            leg: Leg::NONE,
            mind: Mind::NONE,
            doors: Hand::NEW,
            notes: Told::NONE,
        }
    }

    /// Set how fast it walks, in metres a second.
    /// ```
    /// use thrum::prelude::*;
    /// let _stroller = Walker3d::new().walks(1.1);
    /// ```
    #[must_use]
    pub fn walks(mut self, speed: impl Into<Num>) -> Self {
        self.walks = speed.into().max(0);
        self
    }

    /// Set how fast it runs, in metres a second.
    /// ```
    /// use thrum::prelude::*;
    /// let _guard = Walker3d::new().walks(1.4).runs(4);
    /// ```
    #[must_use]
    pub fn runs(mut self, speed: impl Into<Num>) -> Self {
        self.runs = speed.into().max(0);
        self
    }

    /// Choose the layers whose solid pieces are ground and wall to it, up to four. Without this every
    /// solid piece of the level is.
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// const GLASS: Layer = Layer::new("glass");
    /// let _visitor = Walker3d::new().on((GROUND, GLASS));
    /// ```
    #[must_use]
    pub fn on(mut self, layers: impl Into<Layers>) -> Self {
        let layers: Layers = layers.into();
        let mut named: Vec<Layer> = layers.iter().collect();
        named.sort_unstable();
        named.dedup();
        self.crowded = named.len() > self.on.len();
        self.on = std::array::from_fn(|index| named.get(index).copied());
        self
    }

    /// Set how much room it likes round it, in metres. It is 0.15 without this.
    /// ```
    /// use thrum::prelude::*;
    /// let _shy = Walker3d::new().apart(0.5);
    /// ```
    #[must_use]
    pub fn apart(mut self, room: impl Into<Num>) -> Self {
        self.room = room.into().clamp(0, 2);
        self
    }

    /// Walk to a place and stand there, or a metre short of an entity or of whom he sees.
    /// [`within`](Self::within) brings him nearer.
    /// ```
    /// use thrum::prelude::*;
    /// fn come(mut walkers: Query<&mut Walker3d>) {
    ///     for walker in &mut walkers { walker.walk_to(vec3(0, 0, 5)); }
    /// }
    /// ```
    #[track_caller]
    pub fn walk_to(&mut self, goal: impl Into<Goal3d>) {
        let runs = std::mem::take(&mut self.hurries);
        self.obey(Order::Go(goal.into()), runs, Location::caller());
    }

    /// Run to a place and stand there, or a metre short of an entity or of whom he sees. One who is to
    /// catch somebody comes [`within`](Self::within) reach of him.
    /// ```
    /// use thrum::prelude::*;
    /// fn chase(mut dogs: Query<&mut Walker3d>, thief: Entity) {
    ///     for dog in &mut dogs { dog.run_to(thief); }
    /// }
    /// ```
    #[track_caller]
    pub fn run_to(&mut self, goal: impl Into<Goal3d>) {
        self.hurries = false;
        self.obey(Order::Go(goal.into()), true, Location::caller());
    }

    /// Have the order that follows be run and not walked.
    /// ```
    /// use thrum::prelude::*;
    /// fn hurry(walker: &mut Walker3d, home: Vec3) { walker.running().walk_to(home); }
    /// ```
    pub fn running(&mut self) -> &mut Self {
        self.hurries = true;
        self
    }

    /// Have the order that follows end so near to somebody, in metres between their middles, and not a
    /// metre short of him. With zero he goes on until they touch. `run_to(thief.place)` runs to the spot
    /// and not to the man.
    /// ```
    /// use thrum::prelude::*;
    /// fn hunt(mut wolves: Query<(&mut Walker3d, &Senses3d)>) {
    ///     for (walker, senses) in &mut wolves {
    ///         if let Some(deer) = senses.sees() { walker.within(0.6).run_to(deer); }
    ///     }
    /// }
    /// ```
    pub fn within(&mut self, metres: impl Into<Num>) -> &mut Self {
        self.nears = Some(metres.into().clamp(0, 100));
        self
    }

    /// Stand still, wherever it is.
    /// ```
    /// use thrum::prelude::*;
    /// fn halt(mut walkers: Query<&mut Walker3d>) {
    ///     for walker in &mut walkers { walker.stop(); }
    /// }
    /// ```
    #[track_caller]
    pub fn stop(&mut self) {
        self.hurries = false;
        self.nears = None;
        if self.order.is_some() {
            self.given_up(Location::caller());
            self.order = None;
            if self.going != Going::Falling {
                self.going = Going::Arrived;
            }
            self.stood = Seconds::ZERO;
            self.slow = 0;
            self.shut = None;
        }
    }

    /// Look toward a place whatever it does, also when only the place it is sent to changes, which is the
    /// same order. Another order, or one given after [`Self::stop`], ends it.
    /// ```
    /// use thrum::prelude::*;
    /// fn watch(walker: &mut Walker3d, door: Vec3) { walker.stop(); walker.face(door); }
    /// ```
    pub fn face(&mut self, place: Vec3) {
        self.face = Some(place);
    }

    /// Throw it, by a velocity in metres a second added to its own. It lands, and then goes on with
    /// its order. A push needs some lift, as here, or its feet stop it at once.
    /// ```
    /// use thrum::prelude::*;
    /// fn kick(walker: &mut Walker3d, away: Vec3) { walker.push(away * 3 + vec3(0, 3, 0)); }
    /// ```
    pub fn push(&mut self, velocity: Vec3) {
        self.thrown += velocity;
    }

    /// How its order goes.
    /// ```
    /// use thrum::prelude::*;
    /// fn lost(walker: &Walker3d) -> bool { walker.going() == Going::NoWay }
    /// ```
    pub const fn going(&self) -> Going {
        self.going
    }

    /// Whether it stands where it was sent. Whoever is stopped by those who have arrived has too. One who
    /// is then moved more than a metre farther off walks back.
    /// ```
    /// use thrum::prelude::*;
    /// assert!(Walker3d::new().arrived());
    /// ```
    pub fn arrived(&self) -> bool {
        self.going == Going::Arrived
    }

    /// How long it has stood where it was sent, or as near as any way leads. Zero while it goes.
    /// ```
    /// use thrum::prelude::*;
    /// fn bored(walker: &Walker3d) -> bool { walker.stood() > seconds(4) }
    /// ```
    pub const fn stood(&self) -> Seconds {
        self.stood
    }

    /// How it moves, in metres a second: across the ground as it walks, and any way as it falls.
    /// What draws it reads this, with [`Self::going`], to choose between standing, walking and running.
    /// ```
    /// use thrum::prelude::*;
    /// fn pace(walker: &Walker3d) -> Num { walker.velocity().length() }
    /// ```
    pub const fn velocity(&self) -> Vec3 {
        self.velocity
    }

    /// Whether its order is to be run.
    /// ```
    /// use thrum::prelude::*;
    /// assert!(!Walker3d::new().is_running());
    /// ```
    pub fn is_running(&self) -> bool {
        self.order.is_some() && self.runs_there
    }

    fn set_off(&mut self) {
        if self.going != Going::Falling {
            self.going = Going::Walking;
        }
        self.stood = Seconds::ZERO;
        self.slow = 0;
    }

    /// The corners of the way it has in mind, for a picture.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(crate) fn way(
        &self,
        ground: &WalkersGround3d,
        collider: &Collider3d,
        at: &Transform3d,
    ) -> Option<Vec<thrum_sim3d::Vector3>> {
        self.order.filter(|_| !self.stands())?;
        let size = walk::size(self, collider, at).ok()?;
        let tried: Vec<Entity> = self.doors.tried().collect();
        let barred = ground.numbers(&tried);
        ground.way_from(size, &self.on, at.position, self.goal, &barred)
    }

    /// Whether its order ends short of somebody.
    fn meets(&self) -> bool {
        self.order.is_some_and(|order| order.meets())
    }

    /// Stand from now on where it is, at its goal or as near as any way leads.
    fn stay(&mut self, going: Going, at: Vec3) {
        self.going = going;
        self.left = at.distance(self.goal);
        self.stood = Seconds::lit(0.000_001);
        self.slow = 0;
        self.shut = None;
    }

    /// Whether it stands, and not only for a moment.
    fn stands(&self) -> bool {
        self.stood > Seconds::ZERO || self.going == Going::Arrived
    }
}

/// How a scene's walkers are worked out, set with [`Scene::walkers3d`](crate::Scene::walkers3d).
/// ```
/// use thrum::prelude::*;
/// let mut scene = Scene::<()>::default();
/// scene.walkers3d(Walkers3d::default().in_full(800));
/// ```
#[derive(crate::Resource, Copy)]
pub struct Walkers3d {
    full: u32,
}

impl Default for Walkers3d {
    fn default() -> Self {
        Self { full: 400 }
    }
}

impl Walkers3d {
    /// Forget the ground this program has made in any scene, so that a measurement makes it anew.
    /// ```
    /// thrum::Walkers3d::__forget_ground();
    /// ```
    #[doc(hidden)]
    pub fn __forget_ground() {
        ground::forget();
    }

    /// Steer this many walkers every tick, those nearest a player. The rest steer 15 times a second
    /// and glide between. It is 400 without this.
    /// ```
    /// use thrum::prelude::*;
    /// let _stadium = Walkers3d::default().in_full(2_000);
    /// ```
    #[must_use]
    pub const fn in_full(mut self, walkers: u32) -> Self {
        self.full = walkers;
        self
    }
}

/// The walkers' step, named once in a scene's rules after the rules that give orders and before
/// `physics3d::step`. It takes in what has changed in the level, finds the ways asked for, steers
/// everybody, moves them, and then looks and listens for whoever has [`Senses3d`]. A rule before it
/// reads how orders went and what was noticed a tick ago, and a rule after it sees where people are now.
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// fn orders(mut walkers: Query<&mut Walker3d>) {
///     for walker in &mut walkers { walker.walk_to(vec3(3, 0, 0)); }
/// }
/// fn yard(scene: &mut Scene) {
///     scene.ground(Ground::flat().on(GROUND));
///     scene.rules((orders, walkers3d::step, physics3d::step));
/// }
/// Game::new("Yard").scene(yard).test().unwrap().step().unwrap();
/// ```
/// # Errors
/// A walker has no standing capsule, a scene has a fifth sort of walker, or an order names a mark that is
/// not set.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn step(
    mut walkers: Walkers<'_, '_, '_, '_, '_, '_>,
    others: Others<'_, '_, '_, '_>,
    mut watchers: Watchers<'_, '_, '_, '_>,
    places: Query<'_, &Transform3d, Without<Walker3d>>,
    footing: Footing<'_>,
    players: Players<'_>,
    tick: Tick,
) -> Result {
    let Footing {
        mut ground,
        mut noises,
        mut doors,
        mut used,
        settings,
        level,
        family,
        random,
        workers,
        ragdolls,
    } = footing;
    // Whoever has fallen goes nowhere, sees nothing and hears nothing until he is up again.
    let down = ragdolls.iter().filter(|(_, doll)| !doll.is_up());
    let mut down: Vec<Entity> = down.map(|(who, _)| who).collect();
    down.sort_unstable();
    let gates = Gates::gather(&doors, &mut ground, &level);
    let world = walk::World {
        level: &level,
        family: &family,
        settings: *settings,
        random: &random,
        workers,
        tick,
        down: &down,
        gates: &gates,
    };
    let mut hands = (&mut doors, &mut used);
    walk::step(
        &mut walkers,
        &others,
        &places,
        &mut ground,
        &world,
        players,
        &mut hands,
    )?;
    // Who is shut off from whom matters only to what is heard.
    let rooms = if noises.0.is_empty() {
        None
    } else {
        ground.rooms(&gates.shut())
    };
    notice::step(
        &mut walkers,
        &others,
        &mut watchers,
        &mut noises,
        (&level, &family, &down, rooms.as_ref()),
        tick,
    )
}

/// The step's walkers, whose references each have a lifetime of their own.
type Walkers<'t, 'a, 'b, 'c, 'd, 'e> = Query<
    't,
    (
        Entity,
        &'a mut Walker3d,
        &'b mut Transform3d,
        &'c Collider3d,
        Option<&'d Body3d>,
        Option<&'e mut Senses3d>,
    ),
>;

/// Everything else with a collider.
type Others<'t, 'a, 'b, 'c> =
    Query<'t, (Entity, &'a Transform3d, &'b Collider3d, Option<&'c Body3d>), Without<Walker3d>>;

/// Whoever has senses and does not walk, such as a camera on a wall.
type Watchers<'t, 'a, 'b, 'c> = Query<
    't,
    (
        Entity,
        &'a Transform3d,
        &'b mut Senses3d,
        Option<&'c Collider3d>,
    ),
    Without<Walker3d>,
>;

/// What the step walks on and hears: the ground, the level it is made of, the noises, the doors, the
/// scene's settings, its chances and the workers that make the ground.
#[doc(hidden)]
///
/// ```
/// use thrum::prelude::*;
/// fn yard(scene: &mut Scene) { scene.rules(walkers3d::step); }
/// ```
#[derive(Params)]
pub struct Footing<'t> {
    ground: crate::ResMut<'t, WalkersGround3d>,
    noises: crate::ResMut<'t, Noises3d>,
    doors: Doors<'t>,
    used: Emit<'t, DoorUsed3d>,
    settings: crate::Res<'t, Walkers3d>,
    level: crate::Level3d<'t>,
    family: crate::Family<'t>,
    random: crate::Random,
    workers: Workers,
    ragdolls: Query<'t, (Entity, &'t Ragdoll)>,
}

/// Refuse walkers, or a question about their ground, in a scene that never moves them.
pub(crate) fn unstepped(rule: &str) -> crate::Error {
    crate::Error::refused(
        "T0627",
        rule,
        "the scene has walkers, senses or noises, and none of its rules is walkers3d::step",
        "Name walkers3d::step in scene.rules, after the rules that give orders and before physics3d::step.",
    )
}
