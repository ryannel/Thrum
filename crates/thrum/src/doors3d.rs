//! Doors that people open: a [`Door3d`] beside a leaf's collider swings, slides or lifts out of the way,
//! and [`step`] moves the leaf, keeps it off whoever stands there and says what happened to it.
//! ```
//! use thrum::prelude::*;
//! const GROUND: Layer = Layer::new("ground");
//! fn hang(mut entities: Entities) {
//!     let leaf = Model::cuboid(0.9, 2.1, 0.05).standing();
//!     let solid = Collider3d::cuboid(0.9, 2.1, 0.05).standing().on(GROUND);
//!     entities.spawn((Transform3d::at(0, 0, -3), leaf, solid, Door3d::swings()));
//! }
//! fn house(scene: &mut Scene) {
//!     scene.ground(Ground::flat().on(GROUND));
//!     scene.on_enter(hang);
//!     scene.rules(doors3d::step);
//! }
//! # fn main() -> Result {
//! let mut game = Game::new("House").scene(house).test()?;
//! game.step()?;
//! let door = game.single::<With<Door3d>>()?;
//! game.run(|mut doors: Query<&mut Door3d>| doors.iter_mut().for_each(|door| door.open(Vec3::ZERO)))?;
//! game.step_until(seconds(1), |game| Ok(game.get::<Door3d>(door)?.is_open()))
//! # }
//! ```

use crate::{Angle, Entity, Num, Result, Seconds, Transform3d, Vec3, num, vec3};

mod hand;
mod leaf;

pub use hand::Doors3d;
pub(crate) use leaf::unstepped;
pub use leaf::{Doorposts, Hung};

/// The name [`step`] is registered by.
pub(crate) const STEP_NAME: &str = "thrum::doors3d::step";

/// How far a swinging leaf turns unless told otherwise: a little past the wall it stands square to.
const TURNS: Num = num(98.0 / 360.0);
/// How far a leaf has turned when somebody can walk through, and the most of its way that takes.
const CLEARS: Num = num(65.0 / 360.0);
const NEARLY: Num = num(0.85);

/// How much of a sound a shut leaf takes, where a wall takes all of what `muffled` can.
const SHUTS_OUT: f32 = 0.7;

/// The way a leaf goes.
#[derive(crate::Data, Copy)]
enum Goes {
    /// About its hinge, by so many turns.
    Swings(Num),
    /// Along the wall, by its own width.
    Slides,
    /// Up, by its own height.
    Lifts,
}

/// What a rule or a walker asked of a door since the last step.
#[derive(crate::Data, Copy)]
enum Asked {
    /// To be opened away from a place, and whether that is by force.
    Open {
        from: Vec3,
        by: Option<Entity>,
        burst: bool,
    },
    Shut {
        by: Option<Entity>,
    },
}

/// The opening that a leaf shuts, in the world.
#[derive(crate::Data, Copy)]
pub(crate) struct Doorway {
    /// The middle of the sill.
    pub(crate) sill: Vec3,
    /// Along the shut leaf, one long and level.
    pub(crate) along: Vec3,
    /// Half the leaf's width, and its height.
    pub(crate) half: Num,
    pub(crate) height: Num,
    /// The middle of the leaf where it is now.
    pub(crate) leaf: Vec3,
}

impl Doorway {
    const NONE: Self = Self {
        sill: Vec3::ZERO,
        along: Vec3::ZERO,
        half: Num::ZERO,
        height: Num::ZERO,
        leaf: Vec3::ZERO,
    };

    /// The way the door faces, one long and level.
    pub(crate) fn faces(&self) -> Vec3 {
        vec3(self.along.z, 0, -self.along.x)
    }

    /// How much of a line is gone where it goes through the doorway, if it does. `room` is what the
    /// line's ends may miss it by at the side, and by how much they may lie below the sill.
    pub(crate) fn crossed(&self, from: Vec3, to: Vec3, [aside, below]: [Num; 2]) -> Option<Num> {
        let faces = self.faces();
        let [a, b] = [from, to].map(|at| (at - self.sill).dot(faces));
        if a == b || a * b > 0 {
            return None;
        }
        let part = a / (a - b);
        let at = from + (to - from) * part - self.sill;
        let inside = at.dot(self.along).abs() <= self.half + aside;
        (inside && at.y > -below && at.y < self.height).then_some(part)
    }
}

/// A door: the entity is its leaf, spawned where it stands shut, with a box for a [`Collider3d`] and a
/// [`Model`] of the same size. [`step`] moves the leaf from then on. Whoever has a [`Walker3d`] opens it
/// by himself, and a rule opens it for a player.
///
/// Two leaves whose free ends meet when they are shut are one double door: they open, shut and lock
/// together.
///
/// [`Collider3d`]: crate::Collider3d
/// [`Model`]: crate::Model
/// [`Walker3d`]: crate::Walker3d
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// fn hang(mut entities: Entities) {
///     let leaf = || Model::cuboid(0.9, 2.1, 0.05).standing().material(Color::hex(0x6b4a33));
///     let solid = Collider3d::cuboid(0.9, 2.1, 0.05).standing().on(GROUND);
///     entities.spawn((Transform3d::at(0, 0, 0), leaf(), solid, Door3d::swings()));
///     // A double door.
///     entities.spawn((Transform3d::at(4.55, 0, 0), leaf(), solid, Door3d::swings()));
///     entities.spawn((Transform3d::at(5.45, 0, 0), leaf(), solid, Door3d::swings().on_the_right()));
/// }
/// ```
#[derive(crate::Component)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own about the door"
)]
pub struct Door3d {
    goes: Goes,
    /// Whether its hinge, or the end it slides toward, is on the right.
    right: bool,
    one_way: bool,
    takes: Seconds,
    shuts_after: Option<Seconds>,
    locked: bool,
    /// Whether a rule has turned the lock since the last step, which the other leaf follows.
    turned: bool,
    /// Its own transform when it is shut, and as the last step left it.
    shut: Option<Transform3d>,
    posed: Transform3d,
    /// Whether it opens to the side it faces.
    ahead: bool,
    /// How much of its way is free, and how much of that it has gone.
    most: Num,
    share: Num,
    wanted: bool,
    /// Whether it was forced, and flies open.
    burst: bool,
    asked: Option<Asked>,
    /// Who asked last.
    by: Option<Entity>,
    /// How long something has kept it from moving, and whether that is a thing which stays.
    waits: Seconds,
    jammed: bool,
    /// How long it has stood open with nobody in the doorway.
    stood: Seconds,
    /// Whether somebody is in the leaf, so that it is not solid for now.
    yields: bool,
    /// The other leaf of a double door.
    twin: Option<Entity>,
    way: Doorway,
}

impl Door3d {
    const fn new(goes: Goes) -> Self {
        Self {
            goes,
            right: false,
            one_way: false,
            takes: Seconds::lit(0.6),
            shuts_after: None,
            locked: false,
            turned: false,
            shut: None,
            posed: Transform3d::ORIGIN,
            ahead: true,
            most: Num::ONE,
            share: Num::ZERO,
            wanted: false,
            burst: false,
            asked: None,
            by: None,
            waits: Seconds::ZERO,
            jammed: false,
            stood: Seconds::ZERO,
            yields: false,
            twin: None,
            way: Doorway::NONE,
        }
    }

    /// A door on a hinge at its left edge. It opens away from whoever opens it, a little more than
    /// square to the wall and no farther than the level lets it, in 0.6 seconds.
    /// ```
    /// use thrum::prelude::*;
    /// assert!(Door3d::swings().is_shut());
    /// ```
    pub const fn swings() -> Self {
        Self::new(Goes::Swings(TURNS))
    }

    /// A door that slides to its left by its own width, into the wall or along it.
    /// ```
    /// use thrum::prelude::*;
    /// let _lift = [Door3d::slides(), Door3d::slides().on_the_right()];
    /// ```
    pub const fn slides() -> Self {
        Self::new(Goes::Slides)
    }

    /// A door that goes up by its own height, as a portcullis does.
    /// ```
    /// use thrum::prelude::*;
    /// let _gate = Door3d::lifts().takes(seconds(3));
    /// ```
    pub const fn lifts() -> Self {
        Self::new(Goes::Lifts)
    }

    /// Hang it by its right edge, or have it slide to the right. The left is where -x is before it is
    /// turned, for somebody who looks the way it faces.
    /// ```
    /// use thrum::prelude::*;
    /// let _pair = [Door3d::swings(), Door3d::swings().on_the_right()];
    /// ```
    #[must_use]
    pub const fn on_the_right(mut self) -> Self {
        self.right = true;
        self
    }

    /// Have it swing only the way it faces, whichever side it is opened from. Whoever stands there steps
    /// back first.
    /// ```
    /// use thrum::prelude::*;
    /// let _cupboard = Door3d::swings().one_way();
    /// ```
    #[must_use]
    pub const fn one_way(mut self) -> Self {
        self.one_way = true;
        self
    }

    /// Set how far it swings.
    /// ```
    /// use thrum::prelude::*;
    /// let _shed = Door3d::swings().turns(Angle::degrees(170));
    /// ```
    #[must_use]
    pub fn turns(mut self, angle: Angle) -> Self {
        if let Goes::Swings(turns) = &mut self.goes {
            *turns = angle.turns_now();
        }
        self
    }

    /// Set how long it takes to open, which is 0.6 seconds without this.
    /// ```
    /// use thrum::prelude::*;
    /// let _vault = Door3d::swings().takes(seconds(4));
    /// ```
    #[must_use]
    pub const fn takes(mut self, time: Seconds) -> Self {
        self.takes = time;
        self
    }

    /// Have it shut by itself once nobody has been in the doorway for so long.
    /// ```
    /// use thrum::prelude::*;
    /// let _shop = Door3d::slides().shuts_after(seconds(2));
    /// ```
    #[must_use]
    pub const fn shuts_after(mut self, time: Seconds) -> Self {
        self.shuts_after = Some(time);
        self
    }

    /// Have it locked. [`Self::unlock`] ends that, and so does force.
    /// ```
    /// use thrum::prelude::*;
    /// assert!(Door3d::swings().locked().is_locked());
    /// ```
    #[must_use]
    pub const fn locked(mut self) -> Self {
        self.locked = true;
        self.turned = true;
        self
    }

    /// Have it stand open from the start.
    /// ```
    /// use thrum::prelude::*;
    /// assert!(Door3d::swings().opened().is_open());
    /// ```
    #[must_use]
    pub const fn opened(mut self) -> Self {
        self.wanted = true;
        self.share = Num::ONE;
        self
    }

    /// Open it, away from a place, which is where whoever opens it stands. One that is locked stays shut,
    /// and [`DoorUse::Locked`] says so.
    /// ```
    /// use thrum::prelude::*;
    /// fn let_in(mut doors: Query<&mut Door3d>, bell: Vec3) {
    ///     for door in &mut doors { door.open(bell); }
    /// }
    /// ```
    pub const fn open(&mut self, from: Vec3) {
        self.asked = Some(Asked::Open {
            from,
            by: None,
            burst: false,
        });
    }

    /// Shut it. The leaf waits for whoever stands in its way.
    /// ```
    /// use thrum::prelude::*;
    /// fn curfew(mut doors: Query<&mut Door3d>) {
    ///     for door in &mut doors { door.shut(); }
    /// }
    /// ```
    pub const fn shut(&mut self) {
        self.asked = Some(Asked::Shut { by: None });
    }

    /// Open it away from a place if it is shut, and shut it if it is not: what a hand does.
    /// ```
    /// use thrum::prelude::*;
    /// fn hand(door: &mut Door3d, me: &Transform3d) { door.toggle(me.position); }
    /// ```
    pub const fn toggle(&mut self, from: Vec3) {
        if self.wanted {
            self.shut();
        } else {
            self.open(from);
        }
    }

    /// Force it open away from a place, locked or not. It flies open and is locked no longer.
    /// ```
    /// use thrum::prelude::*;
    /// fn kick(door: &mut Door3d, me: &Transform3d) { door.burst(me.position); }
    /// ```
    pub const fn burst(&mut self, from: Vec3) {
        self.asked = Some(Asked::Open {
            from,
            by: None,
            burst: true,
        });
    }

    /// Lock it. One that is open can be shut, and is then locked.
    /// ```
    /// use thrum::prelude::*;
    /// fn lock_up(door: &mut Door3d) { door.shut(); door.lock(); }
    /// ```
    pub const fn lock(&mut self) {
        self.locked = true;
        self.turned = true;
    }

    /// Unlock it. It stays shut until somebody opens it.
    /// ```
    /// use thrum::prelude::*;
    /// fn use_key(door: &mut Door3d, me: &Transform3d) { door.unlock(); door.open(me.position); }
    /// ```
    pub const fn unlock(&mut self) {
        self.locked = false;
        self.turned = true;
    }

    /// Whether it is locked.
    /// ```
    /// use thrum::prelude::*;
    /// fn says(door: &Door3d) -> &'static str { if door.is_locked() { "Locked" } else { "Open the door" } }
    /// ```
    pub const fn is_locked(&self) -> bool {
        self.locked
    }

    /// Whether the leaf is all the way shut, and hides what is behind it.
    /// ```
    /// use thrum::prelude::*;
    /// fn safe(doors: Query<&Door3d>) -> bool { doors.iter().all(|door| door.is_shut()) }
    /// ```
    pub fn is_shut(&self) -> bool {
        self.share == 0
    }

    /// Whether somebody can walk through.
    /// ```
    /// use thrum::prelude::*;
    /// fn way_out(door: &Door3d) -> bool { door.is_open() }
    /// ```
    pub fn is_open(&self) -> bool {
        self.gone(self.share) >= self.clears()
    }

    /// The middle of the doorway at the height of its handle, where it is heard and a prompt is shown.
    /// It is known once [`step`] has run.
    /// ```
    /// use thrum::prelude::*;
    /// fn creaks(door: &Door3d, mut audio: Audio) { audio.play(SoundAsset::new("sounds/door")).at(door.place()); }
    /// ```
    pub fn place(&self) -> Vec3 {
        self.way.sill + Vec3::UP * (self.way.height / 2).min(num(1.05))
    }

    /// How much of its whole way the leaf has gone when it has had this share of its time. It starts and
    /// stops softly, but for one that is forced.
    fn gone(&self, share: Num) -> Num {
        let soft = if self.burst {
            share * (2 - share)
        } else {
            share * share * (3 - share * 2)
        };
        soft * self.most
    }

    /// The part of its whole way that the leaf has gone when somebody can walk through.
    fn clears(&self) -> Num {
        match self.goes {
            Goes::Swings(turns) => (CLEARS / turns.abs().max(num(0.01))).min(NEARLY),
            Goes::Slides | Goes::Lifts => NEARLY,
        }
    }

    /// How much the leaf muffles what is behind it, from 0 for a door that somebody can walk through.
    pub(crate) fn muffles(&self) -> f32 {
        let gap = (self.gone(self.share) / self.clears()).float();
        SHUTS_OUT * (1.0 - gap).clamp(0.0, 1.0)
    }

    pub(crate) const fn doorway(&self) -> Option<&Doorway> {
        if self.shut.is_some() {
            Some(&self.way)
        } else {
            None
        }
    }

    /// Whether it is open, or on its way there.
    pub(crate) const fn opens(&self) -> bool {
        self.wanted || matches!(self.asked, Some(Asked::Open { .. }))
    }

    /// Whether something that stays where it is keeps the leaf from opening.
    pub(crate) const fn is_jammed(&self) -> bool {
        self.jammed
    }

    /// Whether the leaf comes to the side that a place is on, or would if it were opened from there.
    pub(crate) fn comes_to(&self, place: Vec3) -> bool {
        if !matches!(self.goes, Goes::Swings(_)) {
            return false;
        }
        let ahead = (place - self.way.sill).dot(self.way.faces()) > 0;
        if self.opens() || !self.is_shut() {
            self.ahead == ahead
        } else {
            self.one_way && ahead
        }
    }

    /// The foot of the hinge, if it has one.
    pub(crate) fn hinge(&self) -> Option<Vec3> {
        let out = if self.right {
            self.way.half
        } else {
            -self.way.half
        };
        matches!(self.goes, Goes::Swings(_)).then(|| self.way.sill + self.way.along * out)
    }

    /// Have somebody open it, or force it.
    pub(crate) const fn opened_by(&mut self, who: Entity, from: Vec3, burst: bool) {
        self.asked = Some(Asked::Open {
            from,
            by: Some(who),
            burst,
        });
    }

    pub(crate) const fn shut_by(&mut self, who: Entity) {
        self.asked = Some(Asked::Shut { by: Some(who) });
    }

    /// Keep it from shutting by itself, as somebody is about to come through.
    pub(crate) fn hold(&mut self) {
        if self.stood != Seconds::ZERO {
            self.stood = Seconds::ZERO;
        }
    }
}

/// What happened at a door, for the rules after the step and for what is heard.
/// ```
/// use thrum::prelude::*;
/// fn alarm(used: Events<DoorUsed3d>, mut noises: ResMut<Noises3d>) {
///     for used in used.read() {
///         if used.how == DoorUse::Burst { noises.make(used.place, 30); }
///     }
/// }
/// ```
#[derive(crate::Event, Copy)]
#[non_exhaustive]
pub struct DoorUsed3d {
    /// The door. For a double one it is the leaf that was asked.
    /// ```
    /// use thrum::prelude::*;
    /// fn of(used: &DoorUsed3d, front: Entity) -> bool { used.door == front }
    /// ```
    pub door: Entity,
    /// The walker who did it, or nobody when a rule did, or the door itself.
    /// ```
    /// use thrum::prelude::*;
    /// fn guards(used: &DoorUsed3d) -> bool { used.by.is_some() }
    /// ```
    pub by: Option<Entity>,
    /// Where it is, as [`Door3d::place`] says.
    /// ```
    /// use thrum::prelude::*;
    /// fn creak(used: Events<DoorUsed3d>, mut audio: Audio) {
    ///     for used in used.read() { audio.play(SoundAsset::new("sounds/creak")).at(used.place); }
    /// }
    /// ```
    pub place: Vec3,
    /// What was done to it.
    /// ```
    /// use thrum::prelude::*;
    /// fn rattles(used: &DoorUsed3d) -> bool { used.how == DoorUse::Locked }
    /// ```
    pub how: DoorUse,
}

/// What was done to a door, in a [`DoorUsed3d`].
/// ```
/// use thrum::prelude::*;
/// fn loud(how: DoorUse) -> bool { matches!(how, DoorUse::Struck | DoorUse::Burst) }
/// ```
#[derive(crate::Data, Copy, Eq)]
#[non_exhaustive]
pub enum DoorUse {
    /// A walker stands at it and is about to open it.
    /// ```
    /// use thrum::prelude::*;
    /// fn knocks(used: &DoorUsed3d) -> bool { used.how == DoorUse::Reached }
    /// ```
    Reached,
    /// It leaves its frame.
    /// ```
    /// use thrum::prelude::*;
    /// fn creaks(used: &DoorUsed3d) -> bool { used.how == DoorUse::Opened }
    /// ```
    Opened,
    /// It is back in its frame.
    /// ```
    /// use thrum::prelude::*;
    /// fn clicks(used: &DoorUsed3d) -> bool { used.how == DoorUse::Shut }
    /// ```
    Shut,
    /// Somebody tried it, and it is locked.
    /// ```
    /// use thrum::prelude::*;
    /// fn rattles(used: &DoorUsed3d) -> bool { used.how == DoorUse::Locked }
    /// ```
    Locked,
    /// Somebody who means to force it beat on it.
    /// ```
    /// use thrum::prelude::*;
    /// fn pounds(used: &DoorUsed3d) -> bool { used.how == DoorUse::Struck }
    /// ```
    Struck,
    /// It was forced, and flies open.
    /// ```
    /// use thrum::prelude::*;
    /// fn crashes(used: &DoorUsed3d) -> bool { used.how == DoorUse::Burst }
    /// ```
    Burst,
    /// Something behind it, such as a crate, keeps it from opening.
    /// ```
    /// use thrum::prelude::*;
    /// fn thuds(used: &DoorUsed3d) -> bool { used.how == DoorUse::Blocked }
    /// ```
    Blocked,
}

/// The doors' step, named once in a scene's rules after the rules that open and shut them and before
/// `walkers3d::step`. It moves the leaves and says what happened as [`DoorUsed3d`] events.
///
/// A leaf goes no farther than what stands in its way. When it opens onto a person he has a second to
/// step aside, and then it goes on through him, solid again once he is clear. When it shuts it waits
/// until he has gone. A crate keeps it as it is.
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// fn yard(scene: &mut Scene) {
///     scene.ground(Ground::flat().on(GROUND));
///     scene.rules((doors3d::step, walkers3d::step));
/// }
/// Game::new("Yard").scene(yard).test().unwrap().step().unwrap();
/// ```
/// # Errors
/// A door has no collider.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn step(
    mut leaves: leaf::Leaves<'_, '_, '_, '_>,
    bodies: leaf::Bodies<'_, '_, '_, '_, '_>,
    posts: Doorposts<'_>,
) -> Result {
    leaf::step(&mut leaves, &bodies, posts)
}
