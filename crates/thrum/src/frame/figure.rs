//! A model with legs that walks by itself, and what a picture showed of one.
//!
//! [`Figure`] is world state and says little: what the figure stands on. Where its feet are belongs
//! to the screen that draws it, in `game/figures.rs`, and is never saved or sent.
use crate::{
    Component, Data, Layer, Layers, ModelClip, Play, Tick,
    data::{DataReader, DataWriter, InvalidData},
};

mod acts;
mod steps;

pub(crate) use acts::{Act, Does, Seen};
pub use acts::{LookTarget, Socket, Stance};
pub use steps::{Footstep, Footsteps, Underfoot};

/// The most layers a figure stands on by name.
const LAYERS: usize = 4;

/// Make a rigged [`Model`](crate::Model) walk, run, turn and stop as its entity moves.
///
/// The rules move the entity, and the figure works out the steps: which foot goes where, when to
/// break into a run and how to come to a stop. The model needs a clip named `Idle` and at least one
/// gait, such as `Walk` or `Run`. Nothing the figure does moves the entity.
///
/// ```
/// use thrum::prelude::*;
/// # const PERSON: ModelAsset = ModelAsset::new("person", [-0.4, 0.0, -0.2], [0.4, 1.8, 0.2]);
/// const PEOPLE: Layer = Layer::new("people");
/// fn arrive(mut entities: Entities) {
///     let body = Collider3d::capsule(0.35, 1.8).standing().on(PEOPLE);
///     entities.spawn((Transform3d::ORIGIN, body, Model::new(PERSON), Figure::new()));
/// }
/// ```
///
/// It does things while it goes: it [`play`](Self::play)s a clip over its walk, holds an arm in a
/// pose, looks at who passes and aims.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Figure {
    /// The layers it stands on, or none for everything that bears it.
    on: [Option<Layer>; LAYERS],
    /// Whether it is on a ladder, a wall or a rope. It plays its climb at the pace that the entity
    /// goes up or down, and looks for no ground until this is `false` again.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # #[derive(Component)] struct Rung;
    /// const RUNGS: Layer = Layer::new("rungs");
    /// fn grab(hero: Single<(&Transform3d, &mut Figure)>, space: Space3d) {
    ///     let (at, mut figure) = hero.into_inner();
    ///     figure.climbing = space.within(at.position, 0.6).on(RUNGS).any();
    /// }
    /// ```
    pub climbing: bool,
    /// How it stands and goes: upright, or as the clips of a stance have it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const CROUCHED: Stance = Stance::new("person", "CROUCHED");
    /// #[derive(Actions)]
    /// struct Walk { #[bind(Key::C)] crouch: Button }
    /// fn sneak(mut people: Query<(&Player, &mut Figure)>, input: Inputs<Walk>) {
    ///     for (player, figure) in &mut people {
    ///         let low = input.of(*player).crouch.held;
    ///         figure.stance = if low { CROUCHED } else { Stance::UPRIGHT };
    ///     }
    /// }
    /// ```
    pub stance: Stance,
    /// The clip that the right arm is held in, while the rest of the body goes on as it was. The
    /// same clip on both arms is one thing in two hands, and the left one stays on it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const CARRY: ModelClip = ModelClip::new("person", "Carry", 0.1);
    /// fn take(figure: &mut Figure) { figure.right_arm = Some(CARRY); }
    /// fn leave(figure: &mut Figure) { figure.right_arm = None; }
    /// ```
    pub right_arm: Option<ModelClip>,
    /// The clip that the left arm is held in.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const RIFLE: ModelClip = ModelClip::new("person", "Aim", 0.1);
    /// fn shoulder(figure: &mut Figure) {
    ///     figure.right_arm = Some(RIFLE);
    ///     figure.left_arm = Some(RIFLE);
    /// }
    /// ```
    pub left_arm: Option<ModelClip>,
    act: Option<Act>,
    look: LookTarget,
    aim: LookTarget,
}

impl Component for Figure {}
impl crate::data::WritableComponent for Figure {}
impl crate::data::FrameComponent for Figure {}

/// What a tool reads and writes of one: all of its fields by name.
#[derive(Data, Copy)]
struct Fields {
    on: [Option<Layer>; LAYERS],
    climbing: bool,
    does: Does,
}

/// Written by hand, so that one that only goes is the bytes it was before there was more to it. A
/// kept run, a save or a replay of such a game reads as it did.
impl Data for Figure {
    const SCHEMA: &'static str = "thrum::frame::figure::Figure";
    const SCHEMA_ID: u128 = SCHEMA_ID;
    const SAVED_ID: u128 = SAVED_ID;

    fn same_encoding(&self, other: &Self) -> bool {
        self.on.same_encoding(&other.on)
            && self.climbing == other.climbing
            && self.does().same_encoding(&other.does())
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.on.write(writer);
        let does = self.does();
        let more = !does.same_encoding(&Does::NOTHING);
        (u8::from(self.climbing) | u8::from(more) << 1).write(writer);
        if more {
            does.write(writer);
        }
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let on = reader.field("on")?;
        let bits = u8::read(reader)?;
        if bits > 0b11 {
            return Err(InvalidData);
        }
        let does = if bits & 0b10 == 0 {
            Does::NOTHING
        } else {
            reader.field("does")?
        };
        Ok(Self::from(Fields {
            on,
            climbing: bits & 1 == 1,
            does,
        }))
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        Fields::from(*self).dev_read()
    }

    #[cfg(feature = "dev")]
    fn dev_field(&self, field: &[String]) -> crate::Result<crate::dev::FieldValue> {
        Fields::from(*self).dev_field(field)
    }

    #[cfg(feature = "dev")]
    fn dev_edit(&mut self, field: &[String], value: &crate::dev::FieldValue) -> crate::Result {
        let mut fields = Fields::from(*self);
        fields.dev_edit(field, value)?;
        *self = fields.into();
        Ok(())
    }

    #[cfg(feature = "dev")]
    fn dev_decode(value: &crate::dev::FieldValue) -> crate::Result<Self> {
        Fields::dev_decode(value).map(Self::from)
    }

    #[cfg(feature = "dev")]
    fn dev_shape() -> crate::dev::FieldValue {
        Fields::dev_shape()
    }
}

/// What the component was known by before a figure did more than go.
const SCHEMA_ID: u128 = 0xe0f3_e64d_67c5_d835_0011_d488_333a_718d;
const SAVED_ID: u128 = 0x23a0_1e5e_3e7b_0312_779e_76c9_0c47_f893;

impl From<Figure> for Fields {
    fn from(figure: Figure) -> Self {
        Self {
            on: figure.on,
            climbing: figure.climbing,
            does: figure.does(),
        }
    }
}

impl From<Fields> for Figure {
    fn from(Fields { on, climbing, does }: Fields) -> Self {
        Self {
            on,
            climbing,
            stance: does.stance,
            right_arm: does.right_arm,
            left_arm: does.left_arm,
            act: does.act,
            look: does.look,
            aim: does.aim,
        }
    }
}

impl Figure {
    /// A figure that stands on the level and on every entity's collider but a sensor's or another
    /// figure's.
    ///
    /// ```
    /// let _figure = thrum::Figure::new();
    /// ```
    pub const fn new() -> Self {
        Self {
            on: [None; LAYERS],
            climbing: false,
            stance: Stance::UPRIGHT,
            right_arm: None,
            left_arm: None,
            act: None,
            look: LookTarget(None),
            aim: LookTarget(None),
        }
    }

    /// Play a clip once over the walk: the back, the head and the arms do it, and the legs go on. A
    /// wave, a swing, a reload. Each call starts it again, so call it in the one tick where it
    /// happens. An arm that the clip does not move goes on holding what it [holds](Self::right_arm).
    ///
    /// A clip decides nothing. When a blow lands 0.3 seconds into a swing, start a
    /// [`Timer`](crate::Timer) with it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const WAVE: ModelClip = ModelClip::new("person", "Wave", 1.6);
    /// #[derive(Actions)]
    /// struct Walk { #[bind(Key::G)] wave: Button }
    /// fn greet(mut people: Query<(&Player, &mut Figure)>, input: Inputs<Walk>, tick: Tick) {
    ///     for (player, figure) in &mut people {
    ///         if input.of(*player).wave.pressed { figure.play(WAVE, tick); }
    ///     }
    /// }
    /// ```
    pub fn play(&mut self, clip: impl Into<Play>, tick: Tick) {
        self.act = Some(Act::new(clip.into(), false, tick));
    }

    /// Play a clip once with the whole body, legs and all, and then go on. A roll, a lunge, a vault.
    /// The feet are where the clip has them, and the rules move the entity, as ever.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const ROLL: ModelClip = ModelClip::new("person", "Roll", 0.9);
    /// fn dodge(figure: &mut Figure, tick: Tick) { figure.perform(ROLL.speed(1.3), tick); }
    /// ```
    pub fn perform(&mut self, clip: impl Into<Play>, tick: Tick) {
        self.act = Some(Act::new(clip.into(), true, tick));
    }

    /// Whether a clip that [`play`](Self::play) or [`perform`](Self::perform) began is not over.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const RELOAD: ModelClip = ModelClip::new("person", "Reload", 2.0);
    /// fn reload(figure: &mut Figure, tick: Tick) {
    ///     if !figure.acts(tick) { figure.play(RELOAD, tick); }
    /// }
    /// ```
    pub fn acts(&self, tick: Tick) -> bool {
        self.act
            .is_some_and(|act| !act.over(tick.number.0, tick.rate))
    }

    /// Break off what [`play`](Self::play) or [`perform`](Self::perform) began.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn startle(figure: &mut Figure) { figure.rest(); }
    /// ```
    pub fn rest(&mut self) {
        self.act = None;
    }

    /// Turn the neck and the head to an entity or a point, as far as they go: 70 degrees to each
    /// side. A figure is looked in the face. What passes behind is watched on the side it was on.
    /// `None` lets go, and so does an entity that is gone.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # #[derive(Component)] struct Guard;
    /// const PEOPLE: Layer = Layer::new("people");
    /// fn notice(space: Space3d, mut guards: Query<(Entity, &Transform3d, &mut Figure), With<Guard>>) {
    ///     for (guard, at, figure) in &mut guards {
    ///         let near = space.within(at.position, 8).on(PEOPLE);
    ///         let near = near.iter().find(|near| near.entity != guard);
    ///         figure.look_at(near.map(|near| near.entity));
    ///     }
    /// }
    /// ```
    pub fn look_at(&mut self, target: impl Into<LookTarget>) {
        self.look = target.into();
    }

    /// Turn the chest to an entity or a point, and with it the arms that hold something, so that
    /// what they hold in a pose that points straight ahead points there. It reaches 70 degrees to
    /// each side: turn the entity for the rest. The head looks along, unless it
    /// [looks](Self::look_at) at something else.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const AIM: ModelClip = ModelClip::new("person", "Aim", 0.1);
    /// fn cover(guard: &mut Figure, thief: Entity) {
    ///     guard.right_arm = Some(AIM);
    ///     guard.aim_at(thief);
    /// }
    /// ```
    pub fn aim_at(&mut self, target: impl Into<LookTarget>) {
        self.aim = target.into();
    }

    pub(crate) const fn does(&self) -> Does {
        Does {
            stance: self.stance,
            right_arm: self.right_arm,
            left_arm: self.left_arm,
            act: self.act,
            look: self.look,
            aim: self.aim,
        }
    }

    /// Say what it stands on, when it passes through some of the level or the entities. It takes up
    /// to four layers. A lift that carries it is on one of them.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// const BRIDGE: Layer = Layer::new("bridge");
    /// let _figure = Figure::new().on((GROUND, BRIDGE));
    /// ```
    ///
    /// # Panics
    /// There are more than four layers.
    #[must_use]
    pub fn on(mut self, layers: impl Into<Layers>) -> Self {
        let layers = layers.into();
        assert!(
            layers.iter().count() <= LAYERS,
            "Figure::on: a figure names at most {LAYERS} layers to stand on"
        );
        self.on = [None; LAYERS];
        for (slot, layer) in self.on.iter_mut().zip(layers.iter()) {
            *slot = Some(layer);
        }
        self
    }

    /// The same figure, without what it does from tick to tick.
    #[cfg_attr(not(feature = "play"), expect(dead_code, reason = "a picture asks"))]
    pub(crate) const fn at_rest(self) -> Self {
        Self {
            on: self.on,
            ..Self::new()
        }
    }

    /// The layers it stands on, or `None` for all of them.
    #[cfg_attr(not(feature = "play"), expect(dead_code, reason = "a picture asks"))]
    pub(crate) fn layers(self) -> Option<Layers> {
        let mut named = self.on.into_iter().flatten();
        let first = Layers::of(named.next()?);
        Some(named.fold(first, Layers::with))
    }
}

/// How a [`Figure`] stood in the last picture, as
/// [`TestScreen::figure`](crate::TestScreen::figure) reads it.
///
/// ```
/// fn stands_firm(look: &thrum::FigureLook) -> bool {
///     look.planted().all(|foot| foot.slide < 0.01 && foot.gap.abs() < 0.02)
/// }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct FigureLook {
    /// The clip its legs play, as the model's file names it.
    ///
    /// ```
    /// fn runs(look: &thrum::FigureLook) -> bool { look.clip == "Run" }
    /// ```
    pub clip: String,
    /// The clip that it plays over its walk or with the whole body, by its name in the file.
    ///
    /// ```
    /// fn waves(look: &thrum::FigureLook) -> bool { look.act.as_deref() == Some("Wave") }
    /// ```
    pub act: Option<String>,
    /// How fast the body goes over the ground, in metres a second. On a lift or a deck, that is over
    /// the deck.
    ///
    /// ```
    /// fn stopped(look: &thrum::FigureLook) -> bool { look.speed < 0.05 }
    /// ```
    pub speed: f32,
    /// The way the picture has it facing, as a direction over the ground. It turns towards the
    /// way the rules face it as fast as a body could.
    ///
    /// ```
    /// fn faces_north(look: &thrum::FigureLook) -> bool { look.facing[2] < -0.9 }
    /// ```
    pub facing: [f32; 3],
    /// Whether it is off the ground.
    ///
    /// ```
    /// fn jumped(look: &thrum::FigureLook) -> bool { look.in_air }
    /// ```
    pub in_air: bool,
    /// Every foot, planted or not.
    ///
    /// ```
    /// fn on_two_legs(look: &thrum::FigureLook) -> bool { look.feet.len() == 2 }
    /// ```
    pub feet: Vec<FootLook>,
}

impl FigureLook {
    /// The feet that are down.
    ///
    /// ```
    /// fn carried_by(look: &thrum::FigureLook) -> usize { look.planted().count() }
    /// ```
    pub fn planted(&self) -> impl Iterator<Item = &FootLook> {
        self.feet.iter().filter(|foot| foot.planted)
    }
}

/// One foot of a [`FigureLook`].
///
/// ```
/// fn skates(foot: &thrum::FootLook) -> bool { foot.planted && foot.slide > 0.01 }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootLook {
    /// Whether it is down and carries the body.
    ///
    /// ```
    /// fn swings(foot: &thrum::FootLook) -> bool { !foot.planted }
    /// ```
    pub planted: bool,
    /// Where the picture has the ankle, in the world. It rises over a planted ball.
    ///
    /// ```
    /// fn height(foot: &thrum::FootLook) -> f32 { foot.place[1] }
    /// ```
    pub place: [f32; 3],
    /// How far the part of a planted foot that is down, its heel or its ball, has moved over the
    /// ground since it came down, in metres. On a deck it is over the deck.
    ///
    /// ```
    /// fn skates(foot: &thrum::FootLook) -> bool { foot.slide > 0.01 }
    /// ```
    pub slide: f32,
    /// How far a planted foot is over the ground, in metres, at its heel or its ball, whichever is
    /// lower. Under zero, it is in it.
    ///
    /// ```
    /// fn sinks(foot: &thrum::FootLook) -> bool { foot.gap < -0.02 }
    /// ```
    pub gap: f32,
}

#[cfg(test)]
mod tests {
    use thrum_core::profile::{StateBytes, StateReader};

    use super::*;
    use crate::vec3;

    fn bytes(figure: &Figure) -> Vec<u8> {
        let mut buffer = StateBytes::new(4_096);
        buffer.record(|digest| figure.write(&mut DataWriter::new(digest)));
        buffer.into_bytes().expect("small")
    }

    fn back(bytes: &[u8]) -> Result<Figure, InvalidData> {
        let mut reader = StateReader::new(bytes, 4_096).expect("small");
        Figure::read(&mut DataReader::new(&mut reader))
    }

    #[test]
    fn one_that_only_goes_is_the_bytes_that_it_was() {
        const GROUND: Layer = Layer::new("ground");
        for climbing in [false, true] {
            let mut figure = Figure::new().on(GROUND);
            figure.climbing = climbing;
            let mut buffer = StateBytes::new(4_096);
            buffer.record(|digest| {
                let mut writer = DataWriter::new(digest);
                [Some(GROUND), None, None, None].write(&mut writer);
                climbing.write(&mut writer);
            });
            assert_eq!(bytes(&figure), buffer.into_bytes().expect("small"));
            assert_eq!(back(&bytes(&figure)).ok(), Some(figure));
        }
    }

    #[test]
    fn everything_that_one_does_comes_back_from_its_bytes() {
        const CARRY: ModelClip = ModelClip::new("person", "Carry", 0.1);
        let tick = Tick::test(7);
        let mut figure = Figure::new();
        figure.stance = Stance::new("person", "CROUCHED");
        figure.right_arm = Some(CARRY);
        figure.perform(CARRY.speed(2), tick);
        figure.look_at(vec3(1, 2, 3));
        figure.aim_at(None::<crate::Entity>);
        let whole = bytes(&figure);
        assert_eq!(back(&whole).ok(), Some(figure));
        // An unknown bit is refused, and not left out.
        let mut other = bytes(&Figure::new());
        let last = other.len() - 1;
        other[last] = 4;
        assert!(back(&other).is_err());
    }
}
