//! Light and darkness in a 2D scene. Each kind of light state keeps one owner:
//!
//! - [`Light2d`] is world state: a component a rule lights, moves and puts out, saved and in
//!   the digest.
//! - A scene's [`Lighting2d`] declares it lit. `Screen<Lighting2d>` is this screen's ambient
//!   colour, which lasts until a frame function sets it again or the scene is entered again.
//! - A dressing (`Shown<Light2d>`) and a light drawn with no entity (`Draw2d::light`) are this
//!   screen's, for one picture or the lasting time the draw names.
//!
//! After the frame functions run, the SDK gathers the picture's lights at the poses the
//! picture shows (`ScreenLights::gather`). The test screen reads them, and the play host hands
//! them to the renderer through the picture callback as that picture's ambient colour and
//! lights. Nothing here writes a component, a resource or the tick page.

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    hash::BuildHasherDefault,
};

use thrum_core::{
    Handle,
    sim::{PublicationPage, SnapshotId},
};

use super::{
    EventCursor, FrameArgument, FrameContext,
    look::{Color, IdentityHasher, Looks, Shown},
};
use crate::{Angle, Entity, Num, Seconds, Vec2, data::Stored, made::Made};

/// The most lights one picture may hold unless the scene's [`Lighting2d::lights`] says otherwise.
const DEFAULT_LIGHTS: u32 = 256;

/// A light on an entity, at its transform: a look, like [`Sprite`](crate::Sprite). It lights
/// a lit scene round its entity, its brightness falling smoothly from its full colour inside
/// its inner radius to nothing at its radius. A cone points along its entity's turn.
///
/// It is world state: a rule lights it, moves it and puts it out, the same on every machine,
/// in saves and in the digest. A frame function dresses it for one picture through
/// `Shown<Light2d>`, for a flicker. In a scene that is not lit it draws nothing.
///
/// ```
/// use thrum::prelude::*;
/// let lamp = Light2d::point(Color::rgb(1.0, 0.8, 0.5), 4).inner(1).strength(1.5);
/// let beam = Light2d::cone(Color::WHITE, 12, Angle::degrees(30));
/// # let _ = (lamp, beam);
/// ```
#[derive(crate::Component)]
pub struct Light2d {
    pub(crate) color: Color,
    pub(crate) radius: Num,
    pub(crate) inner: Num,
    pub(crate) strength: Num,
    pub(crate) cone: Option<Angle>,
}

impl Light2d {
    /// A round light of a colour, reaching `radius` world units. A colour's channels may be
    /// above one for a light brighter than white.
    ///
    /// ```
    /// let _lamp = thrum::Light2d::point(thrum::Color::rgb(1.0, 0.8, 0.5), 4);
    /// ```
    pub fn point(color: Color, radius: impl Into<Num>) -> Self {
        Self {
            color,
            radius: radius.into(),
            inner: Num::ZERO,
            strength: Num::ONE,
            cone: None,
        }
    }

    /// A cone of light reaching `radius` world units, `angle` wide between its sides. It points
    /// along its entity's turn, or along a drawn light's [`LightDraw::turn`]. Its sides are as
    /// soft as its end.
    ///
    /// ```
    /// use thrum::{Angle, Color, Light2d};
    /// let _beam = Light2d::cone(Color::WHITE, 12, Angle::degrees(30));
    /// ```
    pub fn cone(color: Color, radius: impl Into<Num>, angle: Angle) -> Self {
        Self {
            cone: Some(angle),
            ..Self::point(color, radius)
        }
    }

    /// Multiply the light's colour by a strength. One is the colour as given.
    ///
    /// ```
    /// let _bright = thrum::Light2d::point(thrum::Color::WHITE, 4).strength(2);
    /// ```
    #[must_use]
    pub fn strength(mut self, strength: impl Into<Num>) -> Self {
        self.strength = strength.into();
        self
    }

    /// Give the light its full colour out to this many world units, falling to nothing at its
    /// radius beyond.
    ///
    /// ```
    /// let _pool = thrum::Light2d::point(thrum::Color::WHITE, 4).inner(1.5);
    /// ```
    #[must_use]
    pub fn inner(mut self, radius: impl Into<Num>) -> Self {
        self.inner = radius.into();
        self
    }
}

/// That a 2D scene is lit, with the ambient colour it starts with: the light that falls
/// everywhere, so the whole picture, the background included, is darkened to it, and each
/// [`Light2d`] adds to it. White leaves every colour as authored.
///
/// A scene declares it with one line, `scene.lighting(Lighting2d::ambient(Color::NIGHT))`.
/// Through `Screen<Lighting2d>` a frame function sets this screen's `ambient` colour, for a
/// flash of lightning or a dawn. It lasts until set again, and is the scene's own when the
/// scene is entered again.
///
/// ```
/// use thrum::prelude::*;
/// fn night(scene: &mut Scene) {
///     scene.lighting(Lighting2d::ambient(Color::NIGHT));
/// }
/// fn lightning(mut lighting: Screen<Lighting2d>) {
///     lighting.ambient = Color::WHITE;
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lighting2d {
    /// The colour of the light that falls everywhere, scene-linear. Black is no light at all.
    ///
    /// ```
    /// let mut lighting = thrum::Lighting2d::ambient(thrum::Color::NIGHT);
    /// lighting.ambient = thrum::Color::GREY;
    /// ```
    pub ambient: Color,
    pub(crate) sharp: bool,
    pub(crate) lights: u32,
}

impl Default for Lighting2d {
    fn default() -> Self {
        Self::ambient(Color::WHITE)
    }
}

impl Lighting2d {
    /// A lit scene with this ambient colour.
    ///
    /// ```
    /// let _night = thrum::Lighting2d::ambient(thrum::Color::NIGHT);
    /// ```
    pub const fn ambient(color: Color) -> Self {
        Self {
            ambient: color,
            sharp: false,
            lights: DEFAULT_LIGHTS,
        }
    }

    /// Keep the scene's light at the picture's own resolution rather than half of it on each
    /// axis, for a cone whose edge must be as sharp as the pixels. It costs four times the
    /// light's pixels.
    ///
    /// ```
    /// let _sharp = thrum::Lighting2d::ambient(thrum::Color::NIGHT).sharp();
    /// ```
    #[must_use]
    pub const fn sharp(mut self) -> Self {
        self.sharp = true;
        self
    }

    /// How many lights one picture may hold, 256 unless set. A light past it is not drawn and
    /// is named in the screen's diagnostics.
    ///
    /// ```
    /// let _few = thrum::Lighting2d::ambient(thrum::Color::NIGHT).lights(16);
    /// ```
    #[must_use]
    pub const fn lights(mut self, count: u32) -> Self {
        self.lights = count;
        self
    }
}

/// A frame function's dressing of one entity's light, for one picture.
#[derive(Clone, Copy, Default)]
pub(crate) struct LightDressing {
    strength: Option<f32>,
    radius: Option<f32>,
    hidden: bool,
}

/// A light a frame function drew with no entity.
#[derive(Clone)]
pub(crate) struct DrawnLight {
    light: Light2d,
    at: Vec2,
    turn: f32,
    /// `None` lasts the picture it was drawn for.
    duration: Option<f32>,
    visible_since: Option<f32>,
    made: Made,
}

/// One light of a picture, as the test screen reports it and as the renderer draws it.
///
/// ```
/// fn bright(light: &thrum::LightLook) -> bool { light.strength > 1.0 }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightLook {
    /// The entity whose [`Light2d`] this is, or `None` for a light drawn with no entity.
    ///
    /// ```
    /// fn drawn(light: &thrum::LightLook) -> bool { light.entity.is_none() }
    /// ```
    pub entity: Option<Entity>,
    /// The world place of its centre, at the pose this picture shows.
    ///
    /// ```
    /// fn place(light: &thrum::LightLook) -> [f32; 2] { light.at }
    /// ```
    pub at: [f32; 2],
    /// Its colour as given, before its strength.
    ///
    /// ```
    /// fn white(light: &thrum::LightLook) -> bool { light.color == thrum::Color::WHITE }
    /// ```
    pub color: Color,
    /// What its colour is multiplied by: the light's own strength, or this picture's.
    ///
    /// ```
    /// fn dimmed(light: &thrum::LightLook) -> bool { light.strength < 1.0 }
    /// ```
    pub strength: f32,
    /// The world distance at which it reaches nothing.
    ///
    /// ```
    /// fn reach(light: &thrum::LightLook) -> f32 { light.radius }
    /// ```
    pub radius: f32,
    /// The world distance within which it has its full colour, never more than its radius.
    ///
    /// ```
    /// fn pool(light: &thrum::LightLook) -> f32 { light.inner }
    /// ```
    pub inner: f32,
    /// A cone's direction and angle, or `None` for a round light.
    ///
    /// ```
    /// fn beam(light: &thrum::LightLook) -> bool { light.cone.is_some() }
    /// ```
    pub cone: Option<LightCone>,
}

/// The spread of a cone light in a picture.
///
/// ```
/// fn wide(cone: thrum::LightCone) -> bool { cone.angle > 1.0 }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightCone {
    /// Counterclockwise angle of its axis from the world's X axis, in radians.
    ///
    /// ```
    /// fn bearing(cone: thrum::LightCone) -> f32 { cone.direction }
    /// ```
    pub direction: f32,
    /// The whole angle between its sides, in radians.
    ///
    /// ```
    /// fn spread(cone: thrum::LightCone) -> f32 { cone.angle }
    /// ```
    pub angle: f32,
}

impl LightLook {
    fn of(light: &Light2d, entity: Option<Entity>, at: [f32; 2], turn: f32) -> Self {
        let radius = light.radius.float();
        Self {
            entity,
            at,
            color: light.color,
            strength: light.strength.float(),
            radius,
            inner: light.inner.float().min(radius),
            cone: light.cone.map(|angle| LightCone {
                direction: turn,
                angle: angle.turns_f32().rem_euclid(1.0) * std::f32::consts::TAU,
            }),
        }
    }

    /// The renderer's scene-linear colour: the colour times the strength.
    #[cfg_attr(
        not(all(
            feature = "play",
            any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
        )),
        expect(dead_code, reason = "only the play host draws lights")
    )]
    pub(crate) fn linear(&self) -> [f32; 3] {
        let [r, g, b, _] = self.color.0.map(Num::float);
        [r, g, b].map(|channel| channel * self.strength)
    }
}

/// The lights of one screen: what frame functions dressed and drew, and the picture's lights
/// gathered from them and the world.
#[derive(Default)]
pub(crate) struct ScreenLights {
    dressing: HashMap<Entity, LightDressing, BuildHasherDefault<IdentityHasher>>,
    drawn: Vec<DrawnLight>,
    /// The picture's ambient colour, or `None` when the scene is not lit.
    pub(crate) ambient: Option<Color>,
    /// The picture's lights, in their drawing order: entities' lights, then drawn ones.
    pub(crate) lights: Vec<LightLook>,
    /// Which line of the game drew each of those that no entity has: the last of them.
    pub(crate) made: Vec<Made>,
    limit: usize,
    dropped: u32,
    limit_reported: bool,
    index: LightIndex<Light2d>,
    /// The scenes already named as holding a light they do not draw.
    unlit_reported: BTreeSet<usize>,
}

impl ScreenLights {
    /// The entities whose light a frame function dressed in this picture.
    pub(crate) fn dressed(&self) -> impl Iterator<Item = Entity> + '_ {
        self.dressing.keys().copied()
    }

    pub(crate) fn submitted(&mut self, now: f32) {
        for light in &mut self.drawn {
            light.visible_since.get_or_insert(now);
        }
    }

    pub(crate) fn begin(&mut self, time: f32) {
        self.dressing.clear();
        self.drawn.retain(|light| {
            light.duration.is_some_and(|duration| {
                light
                    .visible_since
                    .is_none_or(|since| since + duration > time)
            })
        });
    }
}

/// Which slots of the published world hold a kind of light, kept from the publications'
/// differences so a picture visits its lights and not the whole world.
pub(super) struct LightIndex<T> {
    endpoint: Option<(SnapshotId, u64)>,
    slots: BTreeSet<u32>,
    kind: std::marker::PhantomData<fn() -> T>,
}

impl<T> Default for LightIndex<T> {
    fn default() -> Self {
        Self {
            endpoint: None,
            slots: BTreeSet::new(),
            kind: std::marker::PhantomData,
        }
    }
}

impl<T: crate::Component> LightIndex<T> {
    pub(super) fn slots(&self) -> &BTreeSet<u32> {
        &self.slots
    }

    pub(super) fn update(&mut self, page: &PublicationPage) {
        let endpoint = (page.id(), page.timeline());
        if self.endpoint == Some(endpoint) {
            return;
        }
        let lit = |slot: u32| {
            page.handle(slot)
                .is_some_and(|handle| page.component::<Stored<T>>(handle).is_some())
        };
        if self.endpoint.is_some() && page.source_endpoint() == self.endpoint {
            let dirt = page.dirty();
            for &slot in dirt
                .component::<Stored<T>>()
                .iter()
                .chain(dirt.structural())
            {
                if lit(slot) {
                    self.slots.insert(slot);
                } else {
                    self.slots.remove(&slot);
                }
            }
        } else {
            self.slots.clear();
            page.visit(|handle, _| {
                if page.component::<Stored<T>>(handle).is_some() {
                    self.slots.insert(handle.slot);
                }
            });
        }
        self.endpoint = Some(endpoint);
    }
}

/// What gathering a picture's lights needs from the screen and the world.
pub(crate) struct LightScene<'a> {
    /// The scene's index, for its one diagnostic when it is not lit.
    pub(crate) scene: usize,
    pub(crate) label: &'a str,
    /// The scene's declaration, `None` when it is not lit.
    pub(crate) declared: Option<Lighting2d>,
    /// This screen's ambient colour.
    pub(crate) ambient: Color,
    pub(crate) page: &'a PublicationPage,
    /// Where this picture shows an entity, or `None` when it has no place or is hidden with what
    /// it is attached to.
    pub(crate) pose: &'a dyn Fn(Handle, Entity) -> Option<crate::Pose2d>,
}

impl ScreenLights {
    /// Gather this picture's ambient colour and lights. Returns the diagnostics to publish.
    pub(crate) fn gather(&mut self, scene: &LightScene<'_>, diagnostics: &mut Vec<String>) {
        self.lights.clear();
        self.made.clear();
        self.index.update(scene.page);
        let Some(declared) = scene.declared else {
            self.ambient = None;
            self.dropped = 0;
            if !self.index.slots.is_empty() && self.unlit_reported.insert(scene.scene) {
                diagnostics.push(format!(
                    "Light2d: the scene {} is not lit, so its lights draw nothing. Declare it lit with scene.lighting(Lighting2d::ambient(..)).",
                    scene.label
                ));
            }
            return;
        };
        self.ambient = Some(scene.ambient);
        self.limit = declared.lights as usize;
        let mut dropped = 0_u32;
        let page = scene.page;
        for &slot in &self.index.slots {
            let Some(handle) = page.handle(slot) else {
                continue;
            };
            let Some(entity) = page.stable_id(slot).map(|id| Entity(id.0)) else {
                continue;
            };
            let Some(light) = page.component::<Stored<Light2d>>(handle) else {
                continue;
            };
            let dressing = self.dressing.get(&entity).copied().unwrap_or_default();
            if dressing.hidden {
                continue;
            }
            let Some(pose) = (scene.pose)(handle, entity) else {
                continue;
            };
            if self.lights.len() >= self.limit {
                dropped = dropped.saturating_add(1);
                continue;
            }
            let mut look = LightLook::of(&light.0, Some(entity), pose.position, pose.turn);
            if let Some(strength) = dressing.strength {
                look.strength = strength;
            }
            if let Some(radius) = dressing.radius {
                look.radius = radius;
                look.inner = look.inner.min(radius);
            }
            self.lights.push(look);
        }
        for drawn in &self.drawn {
            if self.lights.len() >= self.limit {
                dropped = dropped.saturating_add(1);
                continue;
            }
            let at = [drawn.at.x.float(), drawn.at.y.float()];
            let look = LightLook::of(&drawn.light, None, at, drawn.turn);
            self.lights.push(look);
            self.made.push(drawn.made);
        }
        self.dropped = dropped;
        if dropped == 0 {
            self.limit_reported = false;
        } else if !std::mem::replace(&mut self.limit_reported, true) {
            diagnostics.push(format!(
                "Light2d: {dropped} lights past the scene {}'s count of {} were not drawn in this picture. Show fewer lights, or raise the count with Lighting2d::lights(..).",
                scene.label, self.limit
            ));
        }
    }
}

impl Shown<'_, Light2d> {
    /// Dress one entity's light on this screen, for this picture.
    ///
    /// ```
    /// fn flicker(mut shown: thrum::Shown<thrum::Light2d>, ember: thrum::Entity) {
    ///     shown.of(ember).strength(0.8);
    /// }
    /// ```
    pub fn of(&mut self, entity: Entity) -> ShownLight<'_> {
        ShownLight {
            looks: self.looks,
            entity,
        }
    }
}

impl FrameArgument for Shown<'_, Light2d> {
    type Scratch = ();
    type Item<'a> = Shown<'a, Light2d>;

    fn needs(needs: &mut Vec<crate::frame::Need>) {
        needs.push(crate::frame::Need::of::<Shown<'static, Light2d>>(
            crate::frame::NeedKind::Flat,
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

/// A light dressed on the current screen, for this picture. The next picture shows the light's
/// own values again unless a frame function dresses it again.
///
/// ```
/// fn flicker(mut shown: thrum::Shown<thrum::Light2d>, ember: thrum::Entity, frame: thrum::Frame) {
///     let wobble = 0.85 + 0.15 * (frame.seconds() * 23.0).sin();
///     shown.of(ember).strength(wobble).radius(3.0 * wobble);
/// }
/// ```
pub struct ShownLight<'a> {
    looks: &'a RefCell<Looks>,
    entity: Entity,
}

impl ShownLight<'_> {
    fn set(self, change: impl FnOnce(&mut LightDressing)) -> Self {
        change(
            self.looks
                .borrow_mut()
                .lights
                .dressing
                .entry(self.entity)
                .or_default(),
        );
        self
    }

    /// Multiply the light's colour by this strength in this picture, in place of its own.
    ///
    /// ```
    /// fn dim(light: thrum::ShownLight<'_>) { let _ = light.strength(0.5); }
    /// ```
    #[must_use = "the light is dressed either way; chain the next setting or end the statement"]
    pub fn strength(self, strength: f32) -> Self {
        self.set(|dressing| dressing.strength = Some(strength.max(0.0)))
    }

    /// Reach this many world units in this picture, in place of the light's own radius.
    ///
    /// ```
    /// fn shrink(light: thrum::ShownLight<'_>) { let _ = light.radius(2.0); }
    /// ```
    #[must_use = "the light is dressed either way; chain the next setting or end the statement"]
    pub fn radius(self, radius: f32) -> Self {
        self.set(|dressing| dressing.radius = Some(radius.max(0.0)))
    }

    /// Leave the light out of this picture.
    ///
    /// ```
    /// fn out(light: thrum::ShownLight<'_>) { light.hide(); }
    /// ```
    pub fn hide(self) {
        let _ = self.set(|dressing| dressing.hidden = true);
    }
}

impl super::look::Draw2d<'_> {
    /// Draw a light that is no entity at a world place, for this picture: a muzzle flash, a
    /// strike of lightning. It lights only a lit scene, and counts toward the scene's
    /// [`Lighting2d::lights`].
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn flash(mut draw: Draw2d) {
    ///     draw.light(Light2d::point(Color::rgb(1.0, 0.9, 0.6), 3), vec2(2, 1))
    ///         .lasting(seconds(0.1));
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn light(&mut self, light: Light2d, at: Vec2) -> LightDraw<'_> {
        let looks = self.looks;
        let index = looks.borrow().lights.drawn.len();
        looks.borrow_mut().lights.drawn.push(DrawnLight {
            light,
            at,
            turn: 0.0,
            duration: None,
            visible_since: None,
            made: Made::here(),
        });
        LightDraw { looks, index }
    }
}

/// Settings for a light drawn in the current picture.
///
/// ```
/// use thrum::prelude::*;
/// fn strike(mut draw: Draw2d) {
///     draw.light(Light2d::point(Color::WHITE, 30).strength(2), vec2(0, 10))
///         .lasting(seconds(0.4));
/// }
/// ```
pub struct LightDraw<'a> {
    looks: &'a RefCell<Looks>,
    index: usize,
}

impl LightDraw<'_> {
    /// Point a cone light along this counterclockwise angle from the world's X axis, in radians.
    ///
    /// ```
    /// fn down(draw: thrum::LightDraw<'_>) { let _ = draw.turn(-std::f32::consts::FRAC_PI_2); }
    /// ```
    #[must_use = "the light is drawn either way; chain the next setting or end the statement"]
    pub fn turn(self, radians: f32) -> Self {
        self.looks.borrow_mut().lights.drawn[self.index].turn = radians;
        self
    }

    /// Keep the light, as drawn, for a duration on the screen's clock from the first picture
    /// that shows it. It runs through a pause.
    ///
    /// ```
    /// fn linger(draw: thrum::LightDraw<'_>) { draw.lasting(thrum::seconds(0.4)); }
    /// ```
    pub fn lasting(self, duration: Seconds) {
        self.looks.borrow_mut().lights.drawn[self.index].duration =
            Some(duration.num().float().max(0.0));
    }
}
