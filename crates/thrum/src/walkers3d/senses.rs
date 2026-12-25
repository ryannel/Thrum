//! What somebody sees, hears and remembers, and the noises that rules make.

use crate::{
    Angle, Data, Entity, Layers, Num, Seconds, Vec3,
    data::{DataReader, DataWriter, InvalidData},
    num,
};

use super::{ground::On, told::Sensed};

/// How many people he keeps apart in his mind.
const KNOWS: usize = 4;
/// The most noises a tick takes in.
const NOISES: usize = 1_024;

/// Somebody or something that was noticed, from [`Senses3d::sees`], [`Senses3d::lost`] and
/// [`Senses3d::heard`]. Give the whole of it to an order of a [`Walker3d`](crate::Walker3d), as in
/// `walker.search(noise, 3)`, and he does not forget it on the way there.
/// ```
/// use thrum::prelude::*;
/// fn alarmed(senses: &Senses3d) -> bool {
///     senses.sees().is_some_and(|thief| thief.distance < 5 && thief.since > seconds(0.4))
/// }
/// ```
#[derive(crate::Data, Copy)]
#[non_exhaustive]
pub struct Noticed3d {
    /// Who it is. A noise has nobody.
    /// ```
    /// use thrum::prelude::*;
    /// fn is_the_hero(thief: Noticed3d, hero: Entity) -> bool { thief.who == Some(hero) }
    /// ```
    pub who: Option<Entity>,
    /// Where: at the feet of somebody seen now, or where he was last known to be, or where it sounded.
    /// ```
    /// use thrum::prelude::*;
    /// fn look_there(walker: &mut Walker3d, noise: Noticed3d) { walker.stop(); walker.face(noise.place); }
    /// ```
    pub place: Vec3,
    /// How many metres off that was at the last [`step`](super::step).
    /// ```
    /// use thrum::prelude::*;
    /// fn caught(thief: Noticed3d) -> bool { thief.distance < 1.2 }
    /// ```
    pub distance: Num,
    /// How long he has been in sight, how long ago he was lost, or how long ago it sounded.
    /// ```
    /// use thrum::prelude::*;
    /// fn sure(thief: Noticed3d) -> bool { thief.since > seconds(0.4) }
    /// ```
    pub since: Seconds,
    /// Which memory of his it is, so that an order can keep it.
    pub(super) memory: u32,
    /// Whether somebody stands there now.
    pub(super) seen: bool,
}

/// How somebody is known.
#[derive(crate::Data, Copy, Eq)]
pub(super) enum How {
    /// He is in sight.
    Seen,
    /// He was, and is no longer.
    Lost,
    /// Somebody else said so.
    Told,
}

/// Somebody known, or a noise.
#[derive(crate::Data, Copy)]
pub(super) struct Known {
    pub(super) who: Option<Entity>,
    pub(super) place: Vec3,
    pub(super) how: How,
    /// How long it has been so.
    pub(super) since: Seconds,
    /// How long it is still remembered once he may forget it.
    pub(super) left: Seconds,
    /// Which memory this is, by the count of all he ever had.
    pub(super) memory: u32,
}

/// Eyes, ears and a memory, for a [`Walker3d`](crate::Walker3d) or for a thing that stands still, such
/// as a camera on a wall. [`step`](super::step) looks and listens for it after it has moved everybody.
///
/// He sees whoever has a collider on the layers named in [`of`](Self::of), stands in his cone and is not
/// hidden by the level, a crate or a door.
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// const PEOPLE: Layer = Layer::new("people");
/// #[derive(Component)] struct Guard;
/// fn post(mut entities: Entities) {
///     let body = Collider3d::capsule(0.35, 1.8).standing();
///     entities.spawn((Transform3d::ORIGIN, body, Walker3d::new(), Senses3d::of(PEOPLE), Guard));
///     entities.spawn((Transform3d::at(0, 0, -6), body.on(PEOPLE)));
/// }
/// fn guard(mut guards: Query<(&mut Walker3d, &Senses3d), With<Guard>>) {
///     for (walker, senses) in &mut guards {
///         if let Some(thief) = senses.sees() { walker.run_to(thief); }
///     }
/// }
/// fn yard(scene: &mut Scene) {
///     scene.ground(Ground::flat().on(GROUND));
///     scene.on_enter(post);
///     scene.rules((guard, walkers3d::step));
/// }
/// # fn main() -> Result {
/// let mut game = Game::new("Guard").scene(yard).test()?;
/// game.step()?;
/// let guard = game.single::<With<Guard>>()?;
/// assert!(game.get::<Senses3d>(guard)?.sees().is_some());
/// # Ok(())
/// # }
/// ```
#[derive(crate::Component)]
pub struct Senses3d {
    pub(super) of: On,
    /// Whether more layers were named than there is room for.
    pub(super) crowded: bool,
    /// The layers that hide what is behind them, if they were named.
    pub(super) walls: Option<On>,
    pub(super) reach: Num,
    /// Half of the cone, in turns.
    pub(super) half: Num,
    pub(super) hears: Num,
    pub(super) remembers: Seconds,
    /// Where he was when he last looked and listened.
    pub(super) at: Vec3,
    /// The tick he last looked round in.
    pub(super) looked: Option<u64>,
    /// How many memories he has had.
    pub(super) memories: u32,
    pub(super) known: [Option<Known>; KNOWS],
    pub(super) noise: Option<Known>,
    pub(super) notes: Sensed,
}

/// Up to four layers, in an order of their own, and whether that was all of them.
pub(super) fn four(layers: &Layers) -> (On, bool) {
    let mut named: Vec<crate::Layer> = layers.iter().collect();
    named.sort_unstable();
    named.dedup();
    let on: On = std::array::from_fn(|index| named.get(index).copied());
    (on, named.len() <= on.len())
}

impl Senses3d {
    /// Somebody who watches for whoever has a collider on these layers, up to four. He sees 20 metres far
    /// in a cone of 120 degrees, hears as well as anybody and remembers for 10 seconds.
    /// ```
    /// use thrum::prelude::*;
    /// const PEOPLE: Layer = Layer::new("people");
    /// let _guard = Senses3d::of(PEOPLE);
    /// ```
    pub fn of(layers: impl Into<Layers>) -> Self {
        let (of, all) = four(&layers.into());
        Self {
            of,
            crowded: !all,
            walls: None,
            reach: num(20.0),
            half: Num::ratio(1, 6),
            hears: Num::ONE,
            remembers: Seconds::lit(10.0),
            at: Vec3::ZERO,
            looked: None,
            memories: 0,
            known: [None; KNOWS],
            noise: None,
            notes: Sensed::default(),
        }
    }

    /// Set how many metres far he sees, and how wide the whole cone is that he sees in. A full turn is all
    /// round him. Within 1.5 metres he notices anybody, and nobody when he sees 0 metres far: a rule that sets
    /// that on one who sees somebody has him lose that one.
    /// ```
    /// use thrum::prelude::*;
    /// const PEOPLE: Layer = Layer::new("people");
    /// let _guard = Senses3d::of(PEOPLE).sight(18, Angle::degrees(110));
    /// fn fall_asleep(mut guards: Query<&mut Senses3d>) {
    ///     for senses in &mut guards { *senses = senses.sight(0, Angle::degrees(110)).hearing(0); }
    /// }
    /// ```
    #[must_use]
    pub fn sight(mut self, metres: impl Into<Num>, cone: Angle) -> Self {
        self.reach = metres.into().max(0);
        // A full turn is written as none.
        let whole = cone.turns_now();
        self.half = if whole > 0 { whole / 2 } else { num(0.5) };
        self
    }

    /// Set how well he hears: with 2 he hears a noise twice as far off as it carries, with 0 none.
    /// ```
    /// use thrum::prelude::*;
    /// const PEOPLE: Layer = Layer::new("people");
    /// let _hound = Senses3d::of(PEOPLE).hearing(2);
    /// ```
    #[must_use]
    pub fn hearing(mut self, times: impl Into<Num>) -> Self {
        self.hears = times.into().max(0);
        self
    }

    /// Set how long he remembers whom he lost and what he heard. While he is on his way there by an order
    /// that was given the whole of what he noticed, the time does not run.
    /// ```
    /// use thrum::prelude::*;
    /// const PEOPLE: Layer = Layer::new("people");
    /// let _guard = Senses3d::of(PEOPLE).remembers(seconds(12));
    /// ```
    #[must_use]
    pub const fn remembers(mut self, time: Seconds) -> Self {
        self.remembers = time;
        self
    }

    /// Choose the layers that hide what is behind them, up to four: of the level, unseen boxes too, and of
    /// crates and doors. Without this every solid piece hides that is drawn, and every crate and door.
    /// ```
    /// use thrum::prelude::*;
    /// const PEOPLE: Layer = Layer::new("people");
    /// const GROUND: Layer = Layer::new("ground");
    /// const HEDGE: Layer = Layer::new("hedge");
    /// let _guard = Senses3d::of(PEOPLE).walls((GROUND, HEDGE));
    /// ```
    #[must_use]
    pub fn walls(mut self, layers: impl Into<Layers>) -> Self {
        let (walls, all) = four(&layers.into());
        self.crowded |= !all;
        self.walls = Some(walls);
        self
    }

    fn noticed(&self, known: &Known) -> Noticed3d {
        Noticed3d {
            who: known.who,
            place: known.place,
            distance: known.place.distance(self.at),
            since: known.since,
            memory: known.memory,
            seen: known.how == How::Seen,
        }
    }

    /// The nearest one he sees now.
    /// ```
    /// use thrum::prelude::*;
    /// fn guard(mut guards: Query<(&mut Walker3d, &Senses3d)>) {
    ///     for (walker, senses) in &mut guards {
    ///         if let Some(thief) = senses.sees() { walker.run_to(thief); }
    ///     }
    /// }
    /// ```
    pub fn sees(&self) -> Option<Noticed3d> {
        let seen = self.known.iter().flatten();
        let seen = seen.filter(|known| known.how == How::Seen);
        seen.map(|known| self.noticed(known)).reduce(|best, next| {
            if next.distance < best.distance {
                next
            } else {
                best
            }
        })
    }

    /// Whom he saw and no longer sees, or was told of by a cry, until he forgets him: the one he lost last,
    /// where he was half a second after.
    /// ```
    /// use thrum::prelude::*;
    /// fn guard(mut guards: Query<(&mut Walker3d, &Senses3d)>) {
    ///     for (walker, senses) in &mut guards {
    ///         if let Some(thief) = senses.lost() { walker.running().search(thief, 8); }
    ///     }
    /// }
    /// ```
    pub fn lost(&self) -> Option<Noticed3d> {
        let lost = self.known.iter().flatten();
        let lost = lost.filter(|known| known.how != How::Seen);
        lost.reduce(
            |last, next| {
                if next.since < last.since { next } else { last }
            },
        )
        .map(|known| self.noticed(known))
    }

    /// The last noise he heard, until he forgets it.
    /// ```
    /// use thrum::prelude::*;
    /// fn guard(mut guards: Query<(&mut Walker3d, &Senses3d)>) {
    ///     for (walker, senses) in &mut guards {
    ///         if let Some(noise) = senses.heard() { walker.search(noise, 3); }
    ///     }
    /// }
    /// ```
    pub fn heard(&self) -> Option<Noticed3d> {
        self.noise.as_ref().map(|noise| self.noticed(noise))
    }
}

/// A noise, or a cry that says what the caller noticed.
#[derive(crate::Data, Copy)]
pub(super) struct Noise {
    pub(super) place: Vec3,
    pub(super) carries: Num,
    /// Who made it, and does not hear it.
    pub(super) by: Option<Entity>,
    /// Whom or what it tells of, where that was, and how long ago.
    pub(super) tells: Option<(Option<Entity>, Vec3, Seconds)>,
}

/// The noises that nobody has heard yet. A rule makes one, and whoever has [`Senses3d`] and is near enough
/// hears it in the walkers' [`step`](super::step), through walls too.
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// #[derive(Component)] struct Bell;
/// fn ring(bells: Query<&Transform3d, With<Bell>>, tick: Tick, mut noises: ResMut<Noises3d>) {
///     for at in &bells {
///         if tick.every(seconds(5)) { noises.make(at.position, 30); }
///     }
/// }
/// fn square(scene: &mut Scene) {
///     scene.ground(Ground::flat().on(GROUND));
///     scene.rules((ring, walkers3d::step));
/// }
/// Game::new("Square").scene(square).test().unwrap().step().unwrap();
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Noises3d(pub(super) Vec<Noise>);

impl crate::Resource for Noises3d {}

impl Noises3d {
    /// Make a noise that carries so many metres. Everybody within them hears it. For the steps of one who
    /// listens himself, use [`make_by`](Self::make_by).
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Runs(bool);
    /// fn footsteps(walkers: Query<(&Transform3d, &Runs)>, tick: Tick, mut noises: ResMut<Noises3d>) {
    ///     for (at, runs) in &walkers {
    ///         if runs.0 && tick.every(seconds(0.3)) { noises.make(at.position, 12); }
    ///     }
    /// }
    /// ```
    pub fn make(&mut self, place: Vec3, carries: impl Into<Num>) {
        self.push(Noise {
            place,
            carries: carries.into().max(0),
            by: None,
            tells: None,
        });
    }

    /// As [`make`](Self::make), for a noise that somebody makes himself and so does not hear.
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Guard;
    /// fn boots(guards: Query<(Entity, &Transform3d), With<Guard>>, tick: Tick, mut noises: ResMut<Noises3d>) {
    ///     for (guard, at) in &guards {
    ///         if tick.every(seconds(0.5)) { noises.make_by(guard, at.position, 6); }
    ///     }
    /// }
    /// ```
    pub fn make_by(&mut self, who: Entity, place: Vec3, carries: impl Into<Num>) {
        self.push(Noise {
            place,
            carries: carries.into().max(0),
            by: Some(who),
            tells: None,
        });
    }

    /// Cry out what somebody noticed. Whoever hears it and watches for such people has then lost that one
    /// where and when the caller did, or just now if the caller sees him, unless he knows better. To others it
    /// is a noise. News that is passed on grows old, so those who tell what they were told forget it in time.
    /// ```
    /// use thrum::prelude::*;
    /// fn alarm(guards: Query<(&Transform3d, &Senses3d)>, tick: Tick, mut noises: ResMut<Noises3d>) {
    ///     for (at, senses) in &guards {
    ///         if let Some(thief) = senses.sees() && tick.every(seconds(1)) {
    ///             noises.tell(at.position, 30, thief);
    ///         }
    ///     }
    /// }
    /// ```
    pub fn tell(&mut self, place: Vec3, carries: impl Into<Num>, what: Noticed3d) {
        let ago = if what.seen { Seconds::ZERO } else { what.since };
        self.push(Noise {
            place,
            carries: carries.into().max(0),
            by: None,
            tells: Some((what.who, what.place, ago)),
        });
    }

    fn push(&mut self, noise: Noise) {
        if self.0.len() < NOISES {
            self.0.push(noise);
        }
    }
}

impl Data for Noises3d {
    fn provided() -> Option<Self> {
        Some(Self::default())
    }

    const SCHEMA: &'static str = "thrum::walkers3d::Noises3d(place, carries, by, tells)";

    fn same_encoding(&self, other: &Self) -> bool {
        let mut pairs = self.0.iter().zip(&other.0);
        self.0.len() == other.0.len() && pairs.all(|(one, two)| one.same_encoding(two))
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        u32::try_from(self.0.len()).unwrap_or(0).write(writer);
        for noise in &self.0 {
            noise.write(writer);
        }
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let count = u32::read(reader)?;
        if usize::try_from(count).map_or(true, |count| count > NOISES) {
            return Err(InvalidData);
        }
        let noises = (0..count).map(|_| Noise::read(reader));
        noises.collect::<Result<_, _>>().map(Self)
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        self.0.iter().map(Data::dev_read).collect()
    }
}
