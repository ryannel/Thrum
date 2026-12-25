//! What a [`Figure`](super::Figure) does besides going: how it stands, the clip it plays over its
//! walk, what its arms hold and what it looks and aims at.
use crate::{
    Component, Data, Entity, Rot3, Tick, Transform3d, Vec3,
    data::schema_id,
    entity::{Spawn, SpawnValue},
    frame::model::{ModelClip, Name, Play},
};
use thrum_core::sim::{EntityWriter, RegisteredWorldError};

/// A way that a figure stands and goes, such as crouched. The asset catalog has a constant for each
/// that the model has clips for.
///
/// ```
/// use thrum::prelude::*;
/// const CROUCHED: Stance = Stance::new("person", "CROUCHED");
/// fn sneak(figure: &mut Figure, low: bool) {
///     figure.stance = if low { CROUCHED } else { Stance::UPRIGHT };
/// }
/// ```
#[derive(Data, Copy, Default)]
pub struct Stance {
    pub(crate) name: Option<Name>,
}

impl Stance {
    /// Its own `Idle` and gaits, which every figure has.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Figure::new().stance, Stance::UPRIGHT);
    /// ```
    pub const UPRIGHT: Self = Self { name: None };

    /// Name a stance of a model in the asset catalog. The catalog writes this.
    ///
    /// ```
    /// const CROUCHED: thrum::Stance = thrum::Stance::new("person", "CROUCHED");
    /// ```
    pub const fn new(model: &'static str, name: &'static str) -> Self {
        Self {
            name: Some(Name {
                id: ModelClip::id(schema_id(model, &[]), name),
                label: Some(name),
            }),
        }
    }
}

/// A place on a figure's body that carries things: a hand, the head, or a joint that the model's
/// `.figure.ron` names. The asset catalog has a constant for each.
///
/// Give it to a part of the figure's prefab, and attach what it holds to that part. The part is
/// where the place is while the figure stands, which is what rules see. A picture has it, and
/// everything on it, where the figure's body has it.
///
/// ```
/// use thrum::prelude::*;
/// # const PERSON: ModelAsset = ModelAsset::new("person", [-0.4, 0.0, -0.2], [0.4, 1.8, 0.2]);
/// const RIGHT_HAND: Socket =
///     Socket::new("person", "RIGHT_HAND", [0.2, 0.9, -0.1], [0.0, 0.0, 0.0, 1.0]);
/// const HAND: Part = Part::new("hand");
/// fn hero() -> PrefabDef {
///     PrefabDef::new((Transform3d::ORIGIN, Model::new(PERSON), Figure::new()))
///         .part(HAND, RIGHT_HAND)
/// }
/// ```
#[derive(Component)]
pub struct Socket {
    pub(crate) name: Name,
    at: Vec3,
    turn: Rot3,
}

impl Socket {
    /// Name a place of a model in the asset catalog, and say where it is while the figure stands and
    /// how it is turned there, as a unit quaternion. The catalog writes this.
    ///
    /// ```
    /// const HEAD: thrum::Socket =
    ///     thrum::Socket::new("person", "HEAD", [0.0, 1.6, 0.0], [0.0, 0.0, 0.0, 1.0]);
    /// ```
    pub const fn new(
        model: &'static str,
        name: &'static str,
        [x, y, z]: [f32; 3],
        [i, j, k, real]: [f32; 4],
    ) -> Self {
        Self {
            name: Name {
                id: ModelClip::id(schema_id(model, &[]), name),
                label: Some(name),
            },
            at: Vec3::lit(x, y, z),
            turn: Rot3::from_quaternion(Vec3::lit(i, j, k), crate::num(real)),
        }
    }

    /// Where it is on a figure that stands, which a part has that is spawned with this alone. Give it
    /// too to a part that has more: `(HAND.place(), HAND, Reach(2))`.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const RIGHT_HAND: Socket =
    /// #     Socket::new("person", "RIGHT_HAND", [0.2, 0.9, -0.1], [0.0, 0.0, 0.0, 1.0]);
    /// assert_eq!(RIGHT_HAND.place().position, vec3(0.2, 0.9, -0.1));
    /// ```
    pub fn place(&self) -> Transform3d {
        Transform3d {
            position: self.at,
            rotation: self.turn,
            ..Transform3d::ORIGIN
        }
    }
}

impl Spawn for Socket {}
impl SpawnValue for Socket {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn fill(&self, writer: &mut EntityWriter<'_>) -> Result<(), RegisteredWorldError> {
        (self.place(), *self).fill(writer)
    }
    fn columns(&self, expect: &mut dyn FnMut(crate::rule::access::Column)) {
        (self.place(), *self).columns(expect);
    }
    fn fields(&self, add: &mut dyn FnMut(&dyn crate::prefab::Field)) {
        (self.place(), *self).fields(add);
    }
}

/// What a figure looks or aims at: an entity, a point of the world, or nothing. An `Option` of
/// either is one too.
///
/// ```
/// use thrum::prelude::*;
/// fn watch(guard: &mut Figure, thief: Option<Entity>, door: Vec3) {
///     guard.look_at(thief);
///     guard.aim_at(door);
/// }
/// ```
#[derive(Data, Copy, Default)]
pub struct LookTarget(pub(crate) Option<Seen>);

#[derive(Data, Copy)]
pub(crate) enum Seen {
    Entity(Entity),
    Point(Vec3),
}

impl From<Entity> for LookTarget {
    fn from(entity: Entity) -> Self {
        Self(Some(Seen::Entity(entity)))
    }
}

impl From<Vec3> for LookTarget {
    fn from(point: Vec3) -> Self {
        Self(Some(Seen::Point(point)))
    }
}

impl<T: Into<Self>> From<Option<T>> for LookTarget {
    fn from(target: Option<T>) -> Self {
        target.map_or(Self(None), Into::into)
    }
}

/// A clip that a figure plays once.
#[derive(Data, Copy)]
pub(crate) struct Act {
    pub(crate) play: Play,
    /// It has the whole body.
    pub(crate) whole: bool,
    pub(crate) since: u64,
}

impl Act {
    pub(crate) fn new(play: Play, whole: bool, tick: Tick) -> Self {
        Self {
            play: play.once(),
            whole,
            since: tick.number.0,
        }
    }

    /// Seconds into the clip at a tick of the game's clock, past its end once it is over.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "a clip that has played for longer than a number counts exactly is over"
    )]
    pub(crate) fn seconds(&self, tick: u64, rate: u32) -> f32 {
        let elapsed = tick.saturating_sub(self.since) as f64 / f64::from(rate);
        let begins = f64::from(self.play.start().float());
        (begins + elapsed * f64::from(self.play.speed.float())) as f32
    }

    pub(crate) fn over(&self, tick: u64, rate: u32) -> bool {
        let at = self.seconds(tick, rate);
        if self.play.speed < 0 {
            at <= 0.0
        } else {
            at >= self.play.clip.length().num().float()
        }
    }
}

/// What a [`Figure`](super::Figure) has beyond what one that only goes has.
#[derive(Data, Copy, Default)]
pub(crate) struct Does {
    pub(crate) stance: Stance,
    pub(crate) right_arm: Option<ModelClip>,
    pub(crate) left_arm: Option<ModelClip>,
    pub(crate) act: Option<Act>,
    pub(crate) look: LookTarget,
    pub(crate) aim: LookTarget,
}

impl Does {
    /// As one that only goes has it.
    pub(crate) const NOTHING: Self = Self {
        stance: Stance::UPRIGHT,
        right_arm: None,
        left_arm: None,
        act: None,
        look: LookTarget(None),
        aim: LookTarget(None),
    };

    /// What it names of its model.
    pub(crate) fn named(&self) -> Vec<(&'static str, Name)> {
        let stance = self.stance.name.map(|name| ("stance", name));
        let act = self.act.map(|act| act.play.clip);
        let clips = [self.right_arm, self.left_arm, act];
        let clips = clips.into_iter().flatten().map(|clip| ("clip", clip.clip));
        stance.into_iter().chain(clips).collect()
    }
}
