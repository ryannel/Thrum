//! The lamps of a 3D scene. Who owns what is as in [`light`](super::light): a [`Light3d`] is world
//! state that a rule owns, and a dressing (`Shown<Light3d>`) is this screen's for one picture.
//! After the frame functions run, `ScreenLights3d::gather` collects the picture's lights where the
//! picture shows them. The test screen and the play host both read that list.
use std::{cell::RefCell, collections::HashMap, hash::BuildHasherDefault};

use thrum_core::sim::PublicationPage;

use super::{
    EventCursor, FrameArgument, FrameContext,
    light::LightIndex,
    look::{Color, IdentityHasher, Looks, Shown},
};
use crate::{Angle, Entity, Model, Num, Pose3d, Transform3d, data::Stored};

/// The radius of a light on an entity that shows no model, in metres.
const BARE_BULB: f32 = 0.05;
/// How far from the middle of a cone its light is whole, as a share of its half angle.
const WHOLE_CONE: f32 = 0.6;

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
    /// Turn it with [`Transform3d::facing`]. The same lumens in a narrower cone are brighter.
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
    reach: Option<f32>,
    hidden: bool,
}

/// One lamp of a 3D picture, as the test screen reports it and as the renderer draws it.
///
/// ```
/// fn bright(light: &thrum::LightLook3d) -> bool { light.lumens > 1000.0 }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct LightLook3d {
    /// The entity whose [`Light3d`] this is.
    ///
    /// ```
    /// fn whose(light: &thrum::LightLook3d) -> thrum::Entity { light.entity }
    /// ```
    pub entity: Entity,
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
    /// The radius of the body the light leaves.
    pub(crate) bulb: f32,
    /// The light and the entity's model are one thing.
    pub(crate) glow: bool,
}

impl LightLook3d {
    /// The intensity along the middle of the light, in candela.
    pub(crate) fn candela(&self) -> f32 {
        // The light a cone holds: whole to its inner angle, then falling as the square of the
        // cosine's share, whose integral over the rim is a third of the rim's solid angle.
        let solid = self.cone().map_or(2.0, |[inner, outer]| {
            let (inner, outer) = (inner.cos(), outer.cos());
            (1.0 - inner) + (inner - outer) / 3.0
        }) * std::f32::consts::TAU;
        self.lumens / solid
    }

    /// The angles from the middle of a cone to where its light starts to fall and where it ends.
    pub(crate) fn cone(&self) -> Option<[f32; 2]> {
        self.toward.map(|_| {
            let outer = (self.angle / 2.0).clamp(0.02, std::f32::consts::PI);
            [outer * WHOLE_CONE, outer]
        })
    }
}

/// The lamps of one screen: what frame functions dressed, and the picture's lights.
#[derive(Default)]
pub(crate) struct ScreenLights3d {
    dressing: HashMap<Entity, Dressing, BuildHasherDefault<IdentityHasher>>,
    /// The picture's lights, the most important first when there are more than it shows.
    pub(crate) lights: Vec<LightLook3d>,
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
    /// The pose this picture shows for an entity's transform, or `None` for a disabled entity.
    pub(crate) pose: &'a dyn Fn(Entity, Transform3d, Option<Transform3d>) -> Option<Pose3d>,
}

impl ScreenLights3d {
    pub(crate) fn begin(&mut self) {
        self.dressing.clear();
    }

    /// Gather this picture's lights. Returns the diagnostic to publish.
    pub(crate) fn gather(&mut self, scene: &LightScene3d<'_>) -> Option<String> {
        self.lights.clear();
        let page = scene.page;
        self.index.update(page);
        for &slot in self.index.slots() {
            let (Some(handle), Some(id)) = (page.handle(slot), page.stable_id(slot)) else {
                continue;
            };
            let entity = Entity(id.0);
            let (Some(light), Some(at)) = (
                page.component::<Stored<Light3d>>(handle),
                page.component::<Stored<Transform3d>>(handle),
            ) else {
                continue;
            };
            let previous = page
                .previous_component::<Stored<Transform3d>>(handle)
                .map(|at| at.0);
            let Some(pose) = (scene.pose)(entity, at.0, previous) else {
                continue;
            };
            let model = page.component::<Stored<Model>>(handle).map(|model| model.0);
            let dressing = self.dressing.get(&entity).copied();
            if let Some(look) = shown(entity, &light.0, pose, model, scene.models, dressing) {
                self.lights.push(look);
            }
        }
        self.dropped = self.lights.len().saturating_sub(scene.limit);
        if self.dropped == 0 {
            self.limit_reported = false;
            return None;
        }
        // Keep the lights that matter most where the picture is taken from.
        let matters = |light: &LightLook3d| {
            let away: f32 = (0..3).map(|i| (light.at[i] - scene.eye[i]).powi(2)).sum();
            light.lumens / (1.0 + away)
        };
        self.lights.sort_by(|a, b| {
            matters(b)
                .total_cmp(&matters(a))
                .then(a.entity.cmp(&b.entity))
        });
        self.lights.truncate(scene.limit);
        (!std::mem::replace(&mut self.limit_reported, true)).then(|| {
            format!(
                "Light3d: the scene {} holds {} more lights than the {} a picture shows, so the ones that matter least from the camera are out. Light fewer, or raise the count with Look::lamps(..).",
                scene.label, self.dropped, scene.limit
            )
        })
    }
}

fn shown(
    entity: Entity,
    light: &Light3d,
    pose: Pose3d,
    model: Option<Model>,
    models: &super::model::ModelDressings,
    dressing: Option<Dressing>,
) -> Option<LightLook3d> {
    let dressing = dressing.unwrap_or(Dressing {
        strength: 1.0,
        reach: None,
        hidden: false,
    });
    let own = models.get(entity).copied().unwrap_or_default();
    // A glowing model shines as bright as the light it gives, whichever of the two is coloured.
    let glow = light.color.is_none()
        || model.is_some_and(|model| own.material(model.material).glow > Num::ZERO);
    let lumens = light.lumens.float() * dressing.strength;
    let reach = dressing.reach.unwrap_or(light.reach.float());
    if reach <= 0.0 || !reach.is_finite() || !lumens.is_finite() {
        return None;
    }
    let (pose, scale) = own.place(pose);
    let (mut at, mut bulb) = (pose.position, BARE_BULB);
    if let Some(model) = model {
        let size = model.size.f32();
        let size: [f32; 3] = std::array::from_fn(|axis| size[axis] * scale[axis].abs());
        bulb = size.iter().map(|axis| axis * axis).sum::<f32>().sqrt() / 2.0;
        if model.standing {
            let up = pose.rotation.rotate(crate::vec3(0, 1, 0)).f32();
            at = std::array::from_fn(|axis| at[axis] + up[axis] * size[1] / 2.0);
        }
    }
    // A hidden or spent light stays in the list when its model is one with it, so that the
    // model goes dark too.
    let out = dressing.hidden || lumens <= 0.0;
    if out && !glow {
        return None;
    }
    let color = light
        .color
        .or_else(|| model.map(|model| own.material(model.material).color))
        .unwrap_or(Color::WHITE);
    Some(LightLook3d {
        entity,
        at,
        color,
        lumens: if out || own.hides() { 0.0 } else { lumens },
        reach,
        toward: light
            .cone
            .map(|_| pose.rotation.rotate(crate::vec3(0, 0, -1)).f32()),
        angle: light.cone.map_or(std::f32::consts::TAU, |angle| {
            angle.turns_f32().rem_euclid(1.0) * std::f32::consts::TAU
        }),
        bulb,
        glow,
    })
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
                .or_insert(Dressing {
                    strength: 1.0,
                    reach: None,
                    hidden: false,
                }),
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
