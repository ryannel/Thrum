//! The lamps of a 3D scene. Who owns what is as in [`light`](super::light): a [`Light3d`] is world
//! state that a rule owns, and a dressing (`Shown<Light3d>`) is this screen's for one picture.
//! After the frame functions run, `ScreenLights3d::gather` collects the picture's lights where the
//! picture shows them. The test screen and the play host both read that list.
use std::{cell::RefCell, collections::HashMap, hash::BuildHasherDefault};

use thrum_core::{Handle, sim::PublicationPage};

use super::{
    EventCursor, FrameArgument, FrameContext,
    light::LightIndex,
    look::{Color, IdentityHasher, Looks, Shown},
    model::Solid,
    standing::Stood,
};
use crate::{Angle, Entity, Model, Num, Transform3d, data::Stored, made::Made};

/// The size of a light on an entity that shows no model, in metres.
const BARE_BULB: f32 = 0.1;
/// The least and the most a lamp's body measures along any axis, in metres.
const BODY: [f32; 2] = [0.002, 200.0];
/// How far from the middle of a cone its light is whole, as a share of its half angle.
const WHOLE_CONE: f32 = 0.6;
/// How near the light of a carried lamp goes on growing, in metres: about as far as the lamp swings
/// and sways in the hand, so that a wall it is held up to does not burn white.
const HAND_SOFT: f32 = 0.7;
/// How far a flame that wavers wholly moves about, in metres.
const FLAME: f32 = 0.05;

/// A lamp on an entity, at its `Transform3d`. It lights what is round it, or what is ahead of it
/// for a [`cone`](Self::cone), and fades to nothing at its reach.
///
/// Its brightness is in lumens, as on a bulb's box: a candle gives 12, a household bulb 800 and a
/// street lamp 5,000. On an entity that also shows a [`Model`], the light leaves the whole model, so
/// the model does not shade it.
///
/// It is world state: a rule lights it, moves it and puts it out, the same on every machine, and
/// saves keep it. A frame function dresses it for one picture through `Shown<Light3d>`, for a
/// flicker. A 2D scene has [`Light2d`](crate::Light2d) instead.
///
/// ```
/// use thrum::prelude::*;
/// const WARM: Color = Color::rgb(1.0, 0.75, 0.45);
/// fn street(mut entities: Entities) {
///     // A lamp head that glows and lights the street below it.
///     entities.spawn((
///         Transform3d::at(0, 4, 0),
///         Model::sphere(0.15).material(Material::glowing(WARM)),
///         Light3d::glow(12).lumens(3000),
///     ));
/// }
/// ```
#[derive(crate::Component)]
pub struct Light3d {
    /// `None` takes the colour of the entity's model.
    pub(crate) color: Option<Color>,
    /// How much light the lamp gives, in lumens. Zero is out.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn put_out(light: &mut Light3d) { light.lumens = num(0.0); }
    /// ```
    pub lumens: Num,
    /// How far the lamp reaches, in metres. The light is gone there.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn widen(light: &mut Light3d) { light.reach += num(1.0); }
    /// ```
    pub reach: Num,
    pub(crate) cone: Option<Angle>,
}

impl Light3d {
    /// The most lamps one picture shows unless the game's [`Look`](crate::Look) says otherwise.
    ///
    /// ```
    /// assert_eq!(thrum::Light3d::MOST, 64);
    /// ```
    pub const MOST: u32 = 64;

    /// A lamp of a level file: as bright towards what it lights as it is there, in candela, and in a
    /// cone of these half angles, if it is one.
    pub(crate) fn from_file(
        color: Color,
        candela: f32,
        reach: f32,
        cone: Option<[f32; 2]>,
    ) -> Self {
        let wide = cone.map(|[_, outer]| outer * 2.0);
        let angle = wide.map(|wide| Angle::degrees(crate::num(wide.to_degrees())));
        let lumens = candela * solid(wide.map(rim));
        Self::new(Some(color), crate::num(reach), angle).lumens(crate::num(lumens))
    }

    fn new(color: Option<Color>, reach: Num, cone: Option<Angle>) -> Self {
        Self {
            color,
            lumens: Num::ratio(800, 1),
            reach,
            cone,
        }
    }

    /// A lamp that shines all round, in a colour, as far as `reach` metres.
    ///
    /// ```
    /// let _bulb = thrum::Light3d::point(thrum::Color::rgb(1.0, 0.8, 0.5), 8);
    /// ```
    pub fn point(color: Color, reach: impl Into<Num>) -> Self {
        Self::new(Some(color), reach.into(), None)
    }

    /// A lamp that shines the way its entity faces, in a cone `angle` wide between its sides.
    /// Turn it with [`Transform3d::facing`]. The same lumens in a narrower cone are brighter. An
    /// [`Angle`] counts less than a whole turn, so 360 degrees is no cone at all: for light all
    /// round use [`point`](Self::point).
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _torch = Light3d::cone(Color::WHITE, 20, Angle::degrees(40));
    /// let _ceiling = (
    ///     Transform3d::at(0, 3, 0).facing(vec3(0, -1, 0)),
    ///     Light3d::cone(Color::WHITE, 6, Angle::degrees(100)),
    /// );
    /// ```
    pub fn cone(color: Color, reach: impl Into<Num>, angle: Angle) -> Self {
        Self::new(Some(color), reach.into(), Some(angle))
    }

    /// A lamp in the colour of the [`Model`] on the same entity. The two are one thing: a tint of
    /// the model colours the light, and dimming or hiding the light dims the model's glow too.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn ember(mut entities: Entities) {
    ///     let coal = Model::sphere(0.1).material(Material::glowing(Color::hex(0xff5a1f)));
    ///     entities.spawn((Transform3d::at(1, 0, 0), coal, Light3d::glow(3).lumens(60)));
    /// }
    /// ```
    pub fn glow(reach: impl Into<Num>) -> Self {
        Self::new(None, reach.into(), None)
    }

    /// Set how much light the lamp gives, in lumens. It is 800, a household bulb, unless set.
    ///
    /// ```
    /// let _candle = thrum::Light3d::point(thrum::Color::rgb(1.0, 0.6, 0.3), 3).lumens(12);
    /// ```
    #[must_use]
    pub fn lumens(mut self, lumens: impl Into<Num>) -> Self {
        self.lumens = lumens.into().max(Num::ZERO);
        self
    }
}

/// A frame function's dressing of one entity's light, for one picture.
#[derive(Clone, Copy)]
struct Dressing {
    strength: f32,
    flicker: f32,
    reach: Option<f32>,
    hidden: bool,
}

impl Default for Dressing {
    fn default() -> Self {
        Self {
            strength: 1.0,
            flicker: 0.0,
            reach: None,
            hidden: false,
        }
    }
}

/// What sets a lamp in somebody's hand apart from one that hangs in a room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CarriedLamp {
    pub(crate) soft: f32,
    /// Where its flame is drawn in the hand of the player whose screen this is.
    pub(crate) hand: Option<[f32; 3]>,
    pub(crate) carrier: Option<Carrier>,
}

/// The upright cylinder that whoever carries a lamp stands in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Carrier {
    pub(crate) who: Entity,
    pub(crate) foot: [f32; 3],
    pub(crate) radius: f32,
    pub(crate) height: f32,
}

impl Carrier {
    /// The one round a model that is shown there. A person's arms may reach further to the sides.
    pub(crate) fn round(who: Entity, model: &Model, stood: &Stood<Transform3d>) -> Self {
        let (size, middle) = (model.size.f32(), model.centre().f32());
        let [across, height, through] =
            std::array::from_fn(|axis| size[axis] * stood.scale[axis].abs());
        let mut foot = stood.pose.position;
        foot[1] += middle[1] * stood.scale[1] - height / 2.0;
        Self {
            who,
            foot,
            radius: (across.max(through) / 2.0).min(height * 0.3) + 0.05,
            height,
        }
    }
}

/// How a flame has it at a moment, from minus one to one: breathing slowly, trembling fast, and
/// ducking now and then as a draught catches it. Two entities are never in step.
fn waver(seconds: f64, entity: Entity) -> f32 {
    let own = f64::from(u16::try_from(entity.0 % 997).unwrap_or(0)) * 0.731;
    let wave = |rate: f64, turn: f64| ((seconds + own) * rate + own * turn).sin();
    let breath = 0.4 * wave(2.9, 1.3) + 0.3 * wave(7.3, 2.1);
    let tremble = 0.2 * wave(17.9, 3.7) + 0.1 * wave(31.7, 0.7);
    let draught = (wave(0.83, 5.9) * wave(1.37, 4.3)).max(0.6) - 0.6;
    #[expect(clippy::cast_possible_truncation, reason = "within a few of zero")]
    let all = (breath + tremble - 2.0 * draught) as f32;
    all.clamp(-1.0, 1.0)
}

/// One lamp of a 3D picture, as the test screen reports it and as the renderer draws it.
///
/// ```
/// fn bright(light: &thrum::LightLook3d) -> bool { light.lumens > 1000.0 }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct LightLook3d {
    /// The entity whose [`Light3d`] this is, or `None` for one that [`Draw3d`](crate::Draw3d) drew.
    ///
    /// ```
    /// fn drawn(light: &thrum::LightLook3d) -> bool { light.entity.is_none() }
    /// ```
    pub entity: Option<Entity>,
    /// The world place the light leaves from, at the pose this picture shows.
    ///
    /// ```
    /// fn height(light: &thrum::LightLook3d) -> f32 { light.at[1] }
    /// ```
    pub at: [f32; 3],
    /// Its colour, or its model's as this picture shows it.
    ///
    /// ```
    /// fn white(light: &thrum::LightLook3d) -> bool { light.color == thrum::Color::WHITE }
    /// ```
    pub color: Color,
    /// How much light it gives in this picture, in lumens.
    ///
    /// ```
    /// fn out(light: &thrum::LightLook3d) -> bool { light.lumens == 0.0 }
    /// ```
    pub lumens: f32,
    /// How far it reaches in this picture, in metres.
    ///
    /// ```
    /// fn reach(light: &thrum::LightLook3d) -> f32 { light.reach }
    /// ```
    pub reach: f32,
    /// The way a cone shines, a unit direction, or `None` for a light all round.
    ///
    /// ```
    /// fn beam(light: &thrum::LightLook3d) -> bool { light.toward.is_some() }
    /// ```
    pub toward: Option<[f32; 3]>,
    /// The angle between a cone's sides in radians, a full turn for a light all round.
    ///
    /// ```
    /// fn narrow(light: &thrum::LightLook3d) -> bool { light.angle < 0.5 }
    /// ```
    pub angle: f32,
    /// The box round the body the light leaves: the way from [`Self::at`] to three of its faces.
    pub(crate) body: [[f32; 3]; 3],
    pub(crate) carried: Option<CarriedLamp>,
    /// The surface of that body, in square metres.
    pub(crate) surface: f32,
    /// The light and the entity's model are one thing.
    pub(crate) glow: bool,
    /// The line that drew it, if no entity has it.
    pub(crate) made: Made,
}

impl CarriedLamp {
    const OURS: Self = Self {
        soft: HAND_SOFT,
        hand: None,
        carrier: None,
    };
}

impl LightLook3d {
    /// Let its flame waver by up to `amount` of its light. One that somebody carries moves about
    /// too, and the shadows round it with it. The shadows of one that stands still are kept.
    fn flicker(&mut self, amount: f32, seconds: f64) {
        let Some(entity) = self.entity.filter(|_| amount > 0.0) else {
            return;
        };
        self.lumens *= 1.0 + amount * waver(seconds, entity);
        if self.carried.is_some() {
            for (axis, at) in (0_u8..).zip(&mut self.at) {
                let late = f64::from(axis) * 1.7 + 0.4;
                *at += amount * FLAME * waver(seconds * 0.8 + late, entity);
            }
        }
    }

    /// A light that a frame function drew at a place, or `None` for one that gives no light.
    pub(crate) fn drawn(light: &Light3d, at: [f32; 3], toward: [f32; 3]) -> Option<Self> {
        let (lumens, reach) = (light.lumens.float(), light.reach.float());
        if !(lumens > 0.0 && lumens.is_finite() && reach > 0.0 && reach.is_finite()) {
            return None;
        }
        let half = BARE_BULB / 2.0;
        Some(Self {
            entity: None,
            made: Made::default(),
            at,
            color: light.color.unwrap_or(Color::WHITE),
            lumens,
            reach,
            toward: light.cone.map(|_| toward),
            angle: turn_of(light),
            body: [[half, 0.0, 0.0], [0.0, half, 0.0], [0.0, 0.0, half]],
            surface: surface(Solid::Sphere, [BARE_BULB; 3]),
            carried: None,
            glow: false,
        })
    }

    /// How much it matters to a picture taken from `eye`.
    pub(crate) fn matters(&self, eye: [f32; 3]) -> f32 {
        let away: f32 = (0..3).map(|i| (self.at[i] - eye[i]).powi(2)).sum();
        self.lumens / (1.0 + away)
    }

    /// The intensity along the middle of the light, in candela.
    pub(crate) fn candela(&self) -> f32 {
        self.lumens / solid(self.cone())
    }

    /// The angles from the middle of a cone to where its light starts to fall and where it ends.
    pub(crate) fn cone(&self) -> Option<[f32; 2]> {
        self.toward.map(|_| rim(self.angle))
    }
}

/// The half angles within which a cone as wide as `angle` is at its full strength, and lights.
fn rim(angle: f32) -> [f32; 2] {
    let outer = (angle / 2.0).clamp(0.02, std::f32::consts::PI);
    [outer * WHOLE_CONE, outer]
}

/// The light a cone holds, or a lamp that shines all round, as a solid angle at its full strength:
/// whole to its inner angle, then falling as the square of the cosine's share, whose integral over
/// the rim is a third of the rim's solid angle.
fn solid(cone: Option<[f32; 2]>) -> f32 {
    cone.map_or(2.0, |[inner, outer]| {
        let (inner, outer) = (inner.cos(), outer.cos());
        (1.0 - inner) + (inner - outer) / 3.0
    }) * std::f32::consts::TAU
}

/// The lamps of one screen: what frame functions dressed, and the picture's lights.
#[derive(Default)]
pub(crate) struct ScreenLights3d {
    dressing: HashMap<Entity, Dressing, BuildHasherDefault<IdentityHasher>>,
    /// The picture's lights, the most important first when there are more than it shows, and then
    /// the lamps that are out and whose models go dark with them.
    pub(crate) lights: Vec<LightLook3d>,
    /// How many of them give light. The rest are out, and stand after these.
    pub(crate) lit: usize,
    /// Whoever carries one of them, and all that is attached to those, in order.
    pub(crate) carried: Vec<Entity>,
    /// Lights the last picture left out for the limit.
    pub(crate) dropped: usize,
    index: LightIndex<Light3d>,
    limit_reported: bool,
}

/// What gathering a 3D picture's lights needs from the screen and the world.
pub(crate) struct LightScene3d<'a> {
    pub(crate) label: &'a str,
    pub(crate) page: &'a PublicationPage,
    pub(crate) eye: [f32; 3],
    pub(crate) limit: usize,
    pub(crate) models: &'a super::model::ModelDressings,
    /// The level, whose file may have lamps.
    pub(crate) level: &'a crate::level3d::Recipe,
    /// Where this picture shows an entity's model, or `None` for one that is disabled or has no
    /// place.
    pub(crate) place: &'a dyn Fn(Handle, Entity) -> Option<Stood<Transform3d>>,
    /// The person or walker that an entity is attached to.
    pub(crate) carrier: &'a dyn Fn(Entity) -> Option<Carrier>,
    /// All that is attached to these entities, and to that.
    pub(crate) attached: &'a dyn Fn(&[Entity]) -> Vec<Entity>,
    /// The time that a flame wavers in.
    pub(crate) seconds: f64,
}

impl ScreenLights3d {
    /// The entities whose lamp a frame function dressed in this picture.
    pub(crate) fn dressed(&self) -> impl Iterator<Item = Entity> + '_ {
        self.dressing.keys().copied()
    }

    /// Whether an entity is somebody who carries a lamp in this picture, or is worn or held by them.
    pub(crate) fn carries(&self, entity: Entity) -> bool {
        self.carried.binary_search(&entity).is_ok()
    }

    pub(crate) fn begin(&mut self) {
        self.dressing.clear();
    }

    /// Gather this picture's lights: the lamps of the world, up to the most a picture shows, and
    /// after those that are lit the `drawn` ones, which take no lamp's place. Returns the
    /// diagnostic to publish.
    pub(crate) fn gather(
        &mut self,
        scene: &LightScene3d<'_>,
        drawn: &[LightLook3d],
    ) -> Option<String> {
        let diagnostic = self.gather_lamps(scene);
        let carriers = self.lights[..self.lit].iter();
        self.carried.clear();
        self.carried
            .extend(carriers.filter_map(|look| Some(look.carried?.carrier?.who)));
        if !self.carried.is_empty() {
            self.carried.extend((scene.attached)(&self.carried));
            self.carried.sort_unstable();
            self.carried.dedup();
        }
        self.lights
            .splice(self.lit..self.lit, drawn.iter().copied());
        self.lit += drawn.len();
        diagnostic
    }

    fn gather_lamps(&mut self, scene: &LightScene3d<'_>) -> Option<String> {
        self.lights.clear();
        let page = scene.page;
        self.index.update(page);
        for &slot in self.index.slots() {
            let (Some(handle), Some(id)) = (page.handle(slot), page.stable_id(slot)) else {
                continue;
            };
            let entity = Entity(id.0);
            let Some(light) = page.component::<Stored<Light3d>>(handle) else {
                continue;
            };
            let Some(stood) = (scene.place)(handle, entity) else {
                continue;
            };
            let model = page
                .component::<Stored<Model>>(handle)
                .map(|model| &model.0);
            let dressing = self.dressing.get(&entity).copied();
            if let Some(mut look) = shown(entity, &light.0, stood, model, scene.models, dressing) {
                let hand = stood.held.is_some();
                let carrier = (scene.carrier)(entity).filter(|_| !hand);
                if hand || carrier.is_some() {
                    let carried = look.carried.get_or_insert(CarriedLamp::OURS);
                    carried.carrier = carrier;
                }
                look.flicker(dressing.map_or(0.0, |own| own.flicker), scene.seconds);
                self.lights.push(look);
            }
        }
        // A lamp of a level file is nobody's, and burns as the file has it.
        let level = scene.level.lamps().filter_map(|(light, pose)| {
            LightLook3d::drawn(light, pose.position.f32(), pose.rotation.forward().f32())
        });
        self.lights.extend(level);
        // A lamp that is out takes no place from one that is lit.
        self.lights.sort_by_key(|light| light.lumens <= 0.0);
        self.lit = self.lights.partition_point(|light| light.lumens > 0.0);
        self.dropped = self.lit.saturating_sub(scene.limit);
        if self.dropped == 0 {
            self.limit_reported = false;
            return None;
        }
        // Keep the lights that matter most where the picture is taken from.
        let matters = |light: &LightLook3d| light.matters(scene.eye);
        self.lights[..self.lit].sort_by(|a, b| {
            matters(b)
                .total_cmp(&matters(a))
                .then(a.entity.cmp(&b.entity))
        });
        self.lights.drain(scene.limit..self.lit);
        self.lit = scene.limit;
        (!std::mem::replace(&mut self.limit_reported, true)).then(|| {
            format!(
                "Light3d: the scene {} holds {} more lit lamps than the {} a picture shows, so the ones that matter least from the camera are out. Light fewer, or raise the count with Look::lamps(..).",
                scene.label, self.dropped, scene.limit
            )
        })
    }
}

fn shown(
    entity: Entity,
    light: &Light3d,
    stood: Stood<Transform3d>,
    model: Option<&Model>,
    models: &super::model::ModelDressings,
    dressing: Option<Dressing>,
) -> Option<LightLook3d> {
    let dressing = dressing.unwrap_or_default();
    let own = models.get(entity).copied().unwrap_or_default();
    // A glowing model shines as bright as the light it gives, whichever of the two is coloured.
    let glow = light.color.is_none()
        || model.is_some_and(|model| own.material(model.material).glow > Num::ZERO);
    let lumens = light.lumens.float() * dressing.strength;
    let reach = dressing.reach.unwrap_or(light.reach.float());
    if !reach.is_finite() || !lumens.is_finite() {
        return None;
    }
    let Stood {
        pose,
        scale,
        hidden,
        held,
    } = stood;
    let held = held.and_then(|fov| Some(models.hand()?.shrink(fov)));
    let mut at = pose.position;
    let (mut solid, mut size) = (Solid::Sphere, [BARE_BULB; 3]);
    if let Some(model) = model {
        solid = model.solid;
        let own = model.size.f32();
        size = std::array::from_fn(|axis| own[axis] * scale[axis].abs());
        let middle = model.centre().f32();
        let [x, y, z] = std::array::from_fn(|axis| middle[axis] * scale[axis]);
        let away = pose.rotation.rotate(crate::vec3(x, y, z)).f32();
        at = std::array::from_fn(|axis| at[axis] + away[axis]);
    }
    // The body in the hand is as small as it is drawn.
    let hand = held.map(|held| held.point(at));
    let small = held.map_or(1.0, |held| {
        at = held.lamp(at);
        held.small()
    });
    // A hidden or spent light stays in the list when its model is one with it, so that the
    // model goes dark too.
    let out = dressing.hidden || hidden || lumens <= 0.0 || reach <= 0.0;
    if out && !glow {
        return None;
    }
    let color = light
        .color
        .or_else(|| model.map(|model| own.material(model.material).color))
        .unwrap_or(Color::WHITE);
    Some(LightLook3d {
        entity: Some(entity),
        made: Made::default(),
        at,
        color,
        lumens: if out { 0.0 } else { lumens },
        reach,
        toward: light
            .cone
            .map(|_| pose.rotation.rotate(crate::vec3(0, 0, -1)).f32()),
        angle: turn_of(light),
        body: std::array::from_fn(|axis| {
            let mut unit = [0; 3];
            unit[axis] = 1;
            let [x, y, z] = unit;
            let [least, most] = BODY;
            let half = if size[axis].is_nan() {
                least
            } else {
                size[axis].clamp(least, most)
            } / 2.0
                * small;
            pose.rotation
                .rotate(crate::vec3(x, y, z))
                .f32()
                .map(|part| part * half)
        }),
        surface: surface(solid, size),
        carried: hand.map(|hand| CarriedLamp {
            hand: Some(hand),
            ..CarriedLamp::OURS
        }),
        glow,
    })
}

/// The angle between the sides of a light's cone in radians, a full turn for one all round.
fn turn_of(light: &Light3d) -> f32 {
    light.cone.map_or(std::f32::consts::TAU, |angle| {
        angle.turns_f32().rem_euclid(1.0) * std::f32::consts::TAU
    })
}

/// The surface of a shape as large as `size`, in square metres. A round shape that a frame function
/// stretched is taken as round again across the mean of its two widths.
fn surface(solid: Solid, [x, y, z]: [f32; 3]) -> f32 {
    use std::f32::consts::PI;
    let across = x.midpoint(z);
    match solid {
        Solid::Cuboid | Solid::Asset(_) | Solid::Made(_) => 2.0 * (x * y + y * z + z * x),
        Solid::Sphere => PI * (x * y + y * z + z * x) / 3.0,
        Solid::Capsule => PI * across * y.max(across),
        Solid::Cylinder => PI * across * (y + across / 2.0),
        Solid::Cone => PI * across / 2.0 * (across / 2.0 + y.hypot(across / 2.0)),
    }
}

impl Shown<'_, Light3d> {
    /// Dress one entity's lamp on this screen, for this picture.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Torch;
    /// fn flicker(torches: Query<Entity, With<Torch>>, mut shown: Shown<Light3d>, frame: Frame) {
    ///     let wave = (frame.seconds() * 11.0).sin() * 0.1 + (frame.seconds() * 23.7).sin() * 0.06;
    ///     for torch in &torches {
    ///         shown.of(torch).strength(1.0 + wave);
    ///     }
    /// }
    /// ```
    pub fn of(&mut self, entity: Entity) -> ShownLight3d<'_> {
        ShownLight3d {
            looks: self.looks,
            entity,
        }
    }
}

impl FrameArgument for Shown<'_, Light3d> {
    type Scratch = ();
    type Item<'a> = Shown<'a, Light3d>;

    fn needs(needs: &mut Vec<crate::frame::Need>) {
        needs.push(crate::frame::Need::of::<Shown<'static, Light3d>>(
            crate::frame::NeedKind::Deep,
        ));
    }

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> crate::Result<Self::Item<'a>> {
        Ok(Shown::new(context))
    }
}

/// A lamp dressed on the current screen, for this picture. The world never sees it.
///
/// ```
/// use thrum::prelude::*;
/// fn dress(mut shown: Shown<Light3d>, lamp: Entity) { shown.of(lamp).strength(0.5); }
/// ```
pub struct ShownLight3d<'a> {
    looks: &'a RefCell<Looks>,
    entity: Entity,
}

impl ShownLight3d<'_> {
    fn set(&mut self, change: impl FnOnce(&mut Dressing)) {
        change(
            self.looks
                .borrow_mut()
                .lamps
                .dressing
                .entry(self.entity)
                .or_default(),
        );
    }

    /// Multiply the lamp's lumens in this picture.
    ///
    /// ```
    /// fn dim(lamp: &mut thrum::ShownLight3d) { lamp.strength(0.5); }
    /// ```
    pub fn strength(&mut self, strength: f32) {
        self.set(|dressing| dressing.strength = strength.max(0.0));
    }

    /// Let the lamp waver as a flame does, by up to this share of its light: 0.15 for a candle or a
    /// lantern, 0.3 for a torch in a draught. In somebody's hand the flame moves about a little too,
    /// and the shadows with it. Each flame wavers by itself.
    ///
    /// ```
    /// fn burn(lamp: &mut thrum::ShownLight3d) { lamp.flicker(0.15); }
    /// ```
    pub fn flicker(&mut self, amount: f32) {
        self.set(|dressing| dressing.flicker = amount.clamp(0.0, 1.0));
    }

    /// Reach this many metres in this picture, in place of the lamp's own reach.
    ///
    /// ```
    /// fn shrink(lamp: &mut thrum::ShownLight3d) { lamp.reach(2.0); }
    /// ```
    pub fn reach(&mut self, metres: f32) {
        self.set(|dressing| dressing.reach = Some(metres.max(0.0)));
    }

    /// Leave the lamp out of this picture.
    ///
    /// ```
    /// fn out(lamp: &mut thrum::ShownLight3d) { lamp.hide(); }
    /// ```
    pub fn hide(&mut self) {
        self.set(|dressing| dressing.hidden = true);
    }
}

#[cfg(test)]
mod tests {
    use super::{super::standing::Placed, *};
    use crate::Material;

    fn lamp(model: Option<&Model>, at: Transform3d) -> LightLook3d {
        let light = Light3d::point(Color::WHITE, 8);
        let stood = Transform3d::stand(None, Transform3d::sample(at, at, 1.0));
        let models = super::super::model::ModelDressings::default();
        shown(Entity(1), &light, stood, model, &models, None).expect("a lit lamp")
    }

    #[test]
    fn a_lamp_shines_from_the_middle_of_a_model_from_a_file() {
        const POST: crate::ModelAsset =
            crate::ModelAsset::new("post", [-0.1, 0.0, -0.1], [0.1, 2.0, 0.5]);
        // Turned to face +x, what lies behind the post's origin lies towards -x.
        let at = Transform3d::at(3, 0, 0).facing(crate::vec3(1, 0, 0));
        let look = lamp(Some(&Model::new(POST)), at);
        for (axis, at) in [2.8, 1.0, 0.0].into_iter().enumerate() {
            assert!((look.at[axis] - at).abs() < 1e-4, "{:?}", look.at);
        }
    }

    #[test]
    fn a_flame_wavers_by_itself_and_never_goes_out() {
        let frames = |of: u128| (0..600).map(move |at| waver(f64::from(at) / 60.0, Entity(of)));
        let (one, other): (Vec<_>, Vec<_>) = (frames(1).collect(), frames(2).collect());
        let spread = |flame: &[f32]| {
            let low = flame.iter().copied().fold(f32::INFINITY, f32::min);
            [low, flame.iter().copied().fold(f32::NEG_INFINITY, f32::max)]
        };
        for flame in [&one, &other] {
            let [low, high] = spread(flame);
            assert!((-1.0..-0.4).contains(&low) && high > 0.4 && high <= 1.0);
            let jump = flame.windows(2).map(|pair| (pair[1] - pair[0]).abs());
            assert!(
                jump.fold(0.0, f32::max) < 0.3,
                "it trembles and does not strobe"
            );
        }
        let apart = one
            .iter()
            .zip(&other)
            .filter(|(a, b)| (**a - **b).abs() > 0.1);
        assert!(apart.count() > 300, "two of them are not in step");

        let mut lamp = lamp(None, Transform3d::ORIGIN);
        lamp.flicker(0.2, 1.0);
        assert_eq!(
            lamp.at, [0.0; 3],
            "one that hangs in a room keeps its shadows"
        );
        lamp.carried = Some(CarriedLamp::OURS);
        lamp.flicker(0.2, 1.0);
        let moved = lamp.at.iter().map(|axis| axis.abs()).fold(0.0, f32::max);
        assert!(moved > 0.0 && moved <= 0.2 * FLAME, "{moved}");
    }

    #[test]
    fn whoever_carries_a_lamp_stands_in_an_upright_cylinder() {
        const WIDE: crate::ModelAsset =
            crate::ModelAsset::new("wide", [-0.9, 0.0, -0.2], [0.9, 1.8, 0.2]);
        let person = Model::capsule(0.3, 1.8).standing();
        let at = Transform3d::at(4, 1, 2);
        let stood = Transform3d::stand(None, Transform3d::sample(at, at, 1.0));
        let carrier = Carrier::round(Entity(7), &person, &stood);
        assert!((carrier.foot[1] - 1.0).abs() < 1e-4, "{carrier:?}");
        assert!((carrier.height - 1.8).abs() < 1e-4 && (carrier.radius - 0.35).abs() < 1e-4);
        // A person whose arms are stretched out is no wider for it.
        let carrier = Carrier::round(Entity(7), &Model::new(WIDE), &stood);
        assert!((carrier.radius - 0.59).abs() < 1e-3, "{carrier:?}");
    }

    #[test]
    fn a_lamps_body_is_its_models_own_box_and_no_wider() {
        let tube = Model::cuboid(0.06, 0.06, 1.5).material(Material::glowing(Color::WHITE));
        // Turned to face +x, the tube lies along x.
        let look = lamp(
            Some(&tube),
            Transform3d::at(0, 1, 0).facing(crate::vec3(1, 0, 0)),
        );
        let reach = |along: [f32; 3]| {
            let across = |axis: &[f32; 3]| (0..3).map(|i| axis[i] * along[i]).sum::<f32>().abs();
            look.body.iter().map(across).fold(0.0, f32::max)
        };
        assert!((reach([1.0, 0.0, 0.0]) - 0.75).abs() < 1e-4);
        assert!((reach([0.0, 1.0, 0.0]) - 0.03).abs() < 1e-4);
        assert!((reach([0.0, 0.0, 1.0]) - 0.03).abs() < 1e-4);
        assert!((look.surface - 0.3672).abs() < 1e-3, "{}", look.surface);

        let person = lamp(
            Some(&Model::capsule(0.25, 1.8).standing()),
            Transform3d::at(0, 0, 0),
        );
        assert!((person.at[1] - 0.9).abs() < 1e-5);
        assert!((person.body[1][1] - 0.9).abs() < 1e-5 && (person.body[0][0] - 0.25).abs() < 1e-5);
        let ball = lamp(Some(&Model::sphere(0.1)), Transform3d::ORIGIN);
        assert!((ball.surface - std::f32::consts::PI * 0.04).abs() < 1e-4);
        let bare = lamp(None, Transform3d::ORIGIN);
        assert!((bare.body[0][0] - BARE_BULB / 2.0).abs() < 1e-6);
    }
}
