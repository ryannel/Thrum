//! What frame functions draw in a 3D picture that is no entity: particles, drawn lights, streaks,
//! ribbons and decals.
//!
//! It is screen state kept in [`Looks`], and the world never sees it. A frame function only asks:
//! a [`Spot3d`] has no place until the picture's view and poses are final, so [`Drawings::settle`]
//! finds the places after every frame function has run. The test screen reads the settled lists,
//! and the play host draws them.
use std::{
    cell::{Cell, RefCell, RefMut},
    collections::BTreeMap,
    panic::Location,
    sync::Arc,
};

use glam::{Quat, Vec3 as Point};

use crate::{Color, EffectAsset, Entity, Light3d, Seconds, Spot3d, frame::EventCursor};

use super::{
    EventRing, FrameArgument, FrameContext, MakeValue, Need, NeedKind,
    camera3d::View,
    light3d::LightLook3d,
    look::Looks,
    particle::{
        EffectSpec, PendingEmit, ScreenParticles,
        deep::{Aim, Burst3d, Scene},
    },
    sight::{Shapes, Sight},
    spot::{Spot, Spotted},
    standing::Showing,
};

mod decal;
mod line;
pub(crate) mod roof;
mod trail;

#[cfg(feature = "play")]
pub(crate) use decal::MOST as MOST_DECALS;
pub(crate) use decal::Shown as ShownDecal;
pub use decal::{DecalDraw, DrawnDecal};
pub use line::{DrawnLine3d, DrawnLineKind3d, LineDraw3d, TracerDraw};
pub(crate) use line::{Joint, Ribbon};
pub use trail::TrailDraw;

/// Draws effects, lights, lines and marks that are no entity on this 3D screen: smoke, a muzzle
/// flash, a tracer, a skid mark, a bullet hole.
///
/// All of it is for show, on this screen alone. What everyone must see, or what must push
/// something, is an entity. A place is a [`Vec3`](crate::Vec3), a `[f32; 3]` or a [`Spot3d`].
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Event)] struct Shot { gun: Entity }
/// const SMOKE: EffectAsset = EffectAsset::new("effects/smoke");
/// fn flash(shots: Events<Shot>, mut draw: Draw3d) {
///     for shot in shots.read() { draw.burst(SMOKE, Spot3d::on(shot.gun, [0.0, 0.02, -0.32])); }
/// }
/// ```
pub struct Draw3d<'a> {
    looks: &'a RefCell<Looks>,
}

/// The line of a frame function that asked for something.
type Caller = &'static Location<'static>;

fn drawings(looks: &RefCell<Looks>) -> RefMut<'_, Drawings> {
    RefMut::map(looks.borrow_mut(), |looks| {
        looks.drawn3d.get_or_insert_with(Box::default).as_mut()
    })
}

impl Draw3d<'_> {
    /// Throw the particles of an effect once. They go ahead from a spot on an entity and up from a
    /// plain place, unless [`BurstDraw3d::toward`] says another way.
    ///
    /// An effect with no file under `assets/effects/` shows one soft dot for a moment.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const DUST: EffectAsset = EffectAsset::new("effects/dust");
    /// fn land(mut draw: Draw3d) { draw.burst(DUST, vec3(0, 0, -4)).scale(1.5); }
    /// ```
    #[track_caller]
    pub fn burst(&mut self, effect: EffectAsset, at: impl Into<Spot3d>) -> BurstDraw3d<'_> {
        let mut all = drawings(self.looks);
        all.bursts.push((
            Burst3d {
                effect,
                spot: at.into(),
                toward: None,
                drift: [0.0; 3],
                color: Color::WHITE,
                scale: 1.0,
                rate: 1.0,
                lasting: 0.25,
            },
            Location::caller(),
        ));
        BurstDraw3d {
            index: all.bursts.len() - 1,
            looks: self.looks,
        }
    }

    /// Keep a stream of an effect's particles going for as long as this is asked in each picture.
    /// Those alive live out their lives when it is no longer asked.
    ///
    /// Each entity's spot has a stream of its own. Plain places asked from one line of code need a
    /// [`EmitDraw3d::key`] each.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Chimney;
    /// const SMOKE: EffectAsset = EffectAsset::new("effects/smoke");
    /// fn smoke(chimneys: Query<Entity, With<Chimney>>, mut draw: Draw3d) {
    ///     for chimney in &chimneys {
    ///         draw.emit(SMOKE, Spot3d::on(chimney, [0.0, 2.0, 0.0])).toward(Vec3::UP);
    ///     }
    /// }
    /// ```
    #[track_caller]
    pub fn emit(&mut self, effect: EffectAsset, at: impl Into<Spot3d>) -> EmitDraw3d<'_> {
        let mut all = drawings(self.looks);
        all.emits.push(Emit3d {
            effect,
            spot: at.into(),
            toward: None,
            drift: [0.0; 3],
            color: Color::WHITE,
            scale: 1.0,
            rate: 1.0,
            key: 0,
            caller: Location::caller(),
        });
        EmitDraw3d {
            index: all.emits.len() - 1,
            looks: self.looks,
        }
    }

    /// Draw a light that is no entity, for this picture: a muzzle flash, a spark. It stays on its
    /// spot as that moves. A picture shows eight of them on top of the scene's own lamps, the
    /// strongest first.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn blast(mut draw: Draw3d, at: Vec3) {
    ///     let flash = Light3d::point(Color::rgb(1.0, 0.7, 0.4), 12).lumens(40_000);
    ///     draw.light(flash, at).lasting(seconds(0.05));
    /// }
    /// ```
    #[track_caller]
    pub fn light(&mut self, light: Light3d, at: impl Into<Spot3d>) -> LightDraw3d<'_> {
        let mut all = drawings(self.looks);
        all.lights.push(DrawnLight3d {
            light,
            spot: at.into(),
            place: None,
            toward: None,
            lasting: Lasting::default(),
            caller: Location::caller(),
        });
        LightDraw3d {
            index: all.lights.len() - 1,
            looks: self.looks,
        }
    }
}

/// How long a drawn thing shows, on the screen's clock. One with no time shows in one picture.
#[derive(Clone, Copy, Debug, Default)]
struct Lasting {
    time: Option<f64>,
    since: Option<f64>,
}

fn length(time: Seconds) -> f64 {
    f64::from(time.num().float().max(0.0))
}

impl Lasting {
    /// Whether it still shows. It does in the first picture, however short it lasts.
    fn shows(&mut self, now: f64) -> bool {
        let Some(since) = self.since else {
            self.since = Some(now);
            return true;
        };
        self.time.is_some_and(|time| now < since + time)
    }

    fn age(&self, now: f64) -> f64 {
        self.since.map_or(0.0, |since| now - since)
    }
}

/// A burst just thrown in a 3D scene.
///
/// ```
/// use thrum::prelude::*;
/// fn hit(mut draw: Draw3d, at: Vec3, wall: Vec3) {
///     draw.burst(EffectAsset::new("effects/dust"), at).toward(wall).scale(0.5);
/// }
/// ```
pub struct BurstDraw3d<'a> {
    looks: &'a RefCell<Looks>,
    index: usize,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "the burst is thrown already, and each call only refines it"
)]
impl BurstDraw3d<'_> {
    fn edit(self, change: impl FnOnce(&mut Burst3d)) -> Self {
        change(&mut drawings(self.looks).bursts[self.index].0);
        self
    }

    /// Throw them this way: a wall's normal, for the dust of a hit.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn sparks(burst: thrum::BurstDraw3d, wall: Vec3) { burst.toward(wall); }
    /// ```
    pub fn toward(self, direction: impl Into<[f32; 3]>) -> Self {
        self.edit(|burst| burst.toward = Some(direction.into()))
    }

    /// Let air that moves so many metres a second carry them, as far as the effect's `drag` holds
    /// them to it.
    ///
    /// ```
    /// fn windy(burst: thrum::BurstDraw3d) { burst.drift([1.0, 0.0, 0.2]); }
    /// ```
    pub fn drift(self, wind: impl Into<[f32; 3]>) -> Self {
        self.edit(|burst| burst.drift = finite(wind.into()))
    }

    /// Multiply the effect's colours.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn red_dust(burst: thrum::BurstDraw3d) { burst.color(Color::rgb(0.8, 0.4, 0.3)); }
    /// ```
    pub fn color(self, color: Color) -> Self {
        self.edit(|burst| burst.color = color)
    }

    /// Multiply the size of its particles.
    ///
    /// ```
    /// fn big(burst: thrum::BurstDraw3d) { burst.scale(2.0); }
    /// ```
    pub fn scale(self, scale: f32) -> Self {
        self.edit(|burst| burst.scale = scale)
    }

    /// Multiply the effect's `count`.
    ///
    /// ```
    /// fn heavy(burst: thrum::BurstDraw3d) { burst.rate(3.0); }
    /// ```
    pub fn rate(self, scale: f32) -> Self {
        self.edit(|burst| burst.rate = scale)
    }

    /// How long the soft dot of an effect with no file shows, a quarter of a second unless set. The
    /// `life` of an effect with a file says it for its particles.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn mark(burst: thrum::BurstDraw3d) { burst.lasting(seconds(0.5)); }
    /// ```
    pub fn lasting(self, time: Seconds) -> Self {
        self.edit(|burst| burst.lasting = time.num().float())
    }
}

/// A stream asked for in this picture of a 3D scene.
struct Emit3d {
    effect: EffectAsset,
    spot: Spot3d,
    toward: Option<[f32; 3]>,
    drift: [f32; 3],
    color: Color,
    scale: f32,
    rate: f32,
    key: u64,
    caller: Caller,
}

/// A stream of particles asked for in this picture of a 3D scene.
///
/// ```
/// use thrum::prelude::*;
/// fn steam(mut draw: Draw3d, throttle: Res<Throttle>) {
///     draw.emit(EffectAsset::new("effects/steam"), [0.0, 1.0, 0.0]).rate(throttle.0.f32());
/// }
/// #[derive(Resource, Default)] struct Throttle(Num);
/// ```
pub struct EmitDraw3d<'a> {
    looks: &'a RefCell<Looks>,
    index: usize,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "the stream is asked for already, and each call only refines it"
)]
impl EmitDraw3d<'_> {
    fn edit(self, change: impl FnOnce(&mut Emit3d)) -> Self {
        change(&mut drawings(self.looks).emits[self.index]);
        self
    }

    /// Send them this way.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn up(stream: thrum::EmitDraw3d) { stream.toward(Vec3::UP); }
    /// ```
    pub fn toward(self, direction: impl Into<[f32; 3]>) -> Self {
        self.edit(|emit| emit.toward = Some(direction.into()))
    }

    /// Let air that moves so many metres a second carry them, as far as the effect's `drag` holds
    /// them to it.
    ///
    /// ```
    /// fn windy(stream: thrum::EmitDraw3d) { stream.drift([1.0, 0.0, 0.2]); }
    /// ```
    pub fn drift(self, wind: impl Into<[f32; 3]>) -> Self {
        self.edit(|emit| emit.drift = finite(wind.into()))
    }

    /// Multiply the effect's colours.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn soot(stream: thrum::EmitDraw3d) { stream.color(Color::rgb(0.1, 0.1, 0.1)); }
    /// ```
    pub fn color(self, color: Color) -> Self {
        self.edit(|emit| emit.color = color)
    }

    /// Multiply the size of its particles.
    ///
    /// ```
    /// fn thin(stream: thrum::EmitDraw3d) { stream.scale(0.4); }
    /// ```
    pub fn scale(self, scale: f32) -> Self {
        self.edit(|emit| emit.scale = scale)
    }

    /// Multiply the effect's `rate` in this picture.
    ///
    /// ```
    /// fn idling(stream: thrum::EmitDraw3d) { stream.rate(0.2); }
    /// ```
    pub fn rate(self, scale: f32) -> Self {
        self.edit(|emit| emit.rate = scale)
    }

    /// Tell apart streams asked from one line of code. One on an entity's spot needs none.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn vents(mut draw: Draw3d) {
    ///     for (key, x) in [(0, -2.0), (1, 2.0)] {
    ///         draw.emit(EffectAsset::new("effects/steam"), [x, 0.0, 0.0]).key(key);
    ///     }
    /// }
    /// ```
    pub fn key(self, key: u64) -> Self {
        self.edit(|emit| emit.key = key)
    }
}

/// A light that a frame function drew.
struct DrawnLight3d {
    light: Light3d,
    spot: Spot3d,
    /// Where the last picture had its spot.
    place: Option<Spotted>,
    toward: Option<[f32; 3]>,
    lasting: Lasting,
    caller: Caller,
}

/// A light just drawn in a 3D scene.
///
/// ```
/// use thrum::prelude::*;
/// fn torch(mut draw: Draw3d, hand: Entity) {
///     draw.light(Light3d::cone(Color::WHITE, 20, Angle::degrees(35)), Spot3d::on(hand, [0.0; 3]));
/// }
/// ```
pub struct LightDraw3d<'a> {
    looks: &'a RefCell<Looks>,
    index: usize,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "the light is drawn already, and each call only refines it"
)]
impl LightDraw3d<'_> {
    fn edit(self, change: impl FnOnce(&mut DrawnLight3d)) -> Self {
        change(&mut drawings(self.looks).lights[self.index]);
        self
    }

    /// The way a [`Light3d::cone`] shines: ahead of an entity and up from a plain place unless set.
    ///
    /// ```
    /// fn down(light: thrum::LightDraw3d) { light.toward([0.0, -1.0, 0.0]); }
    /// ```
    pub fn toward(self, direction: impl Into<[f32; 3]>) -> Self {
        self.edit(|light| light.toward = Some(direction.into()))
    }

    /// Keep it for this long on the screen's clock. It shows in at least one picture.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn flash(light: thrum::LightDraw3d) { light.lasting(seconds(0.05)); }
    /// ```
    pub fn lasting(self, time: Seconds) -> Self {
        self.edit(|light| light.lasting.time = Some(length(time)))
    }
}

/// A 3D burst of the last picture, returned by [`crate::TestScreen::bursts3d`].
///
/// ```
/// fn place(burst: &thrum::DrawnBurst3d) -> [f32; 3] { burst.at }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct DrawnBurst3d {
    /// The effect it threw.
    ///
    /// ```
    /// fn effect(burst: &thrum::DrawnBurst3d) -> thrum::EffectAsset { burst.effect }
    /// ```
    pub effect: EffectAsset,
    /// The place it was thrown from. That of an effect that `follows` is where its spot is now.
    ///
    /// ```
    /// fn low(burst: &thrum::DrawnBurst3d) -> bool { burst.at[1] < 0.1 }
    /// ```
    pub at: [f32; 3],
}

/// All that this screen's frame functions drew in 3D.
#[derive(Default)]
pub(crate) struct Drawings {
    bursts: Vec<(Burst3d, Caller)>,
    emits: Vec<Emit3d>,
    lights: Vec<DrawnLight3d>,
    lines: line::Lines,
    trails: trail::Trails,
    decals: decal::Decals,
    /// The picture's lines, tracers and trails: their joints in one row, and which are whose.
    pub(crate) joints: Vec<Joint>,
    pub(crate) ribbons: Vec<Ribbon>,
    /// The picture's decals, the oldest first.
    pub(crate) shown_decals: Vec<ShownDecal>,
    /// The picture's drawn lights, the strongest first.
    pub(crate) shown_lights: Vec<LightLook3d>,
    lost: Vec<Caller>,
    notices: Vec<String>,
}

/// The most lights of [`Draw3d::light`] that one picture shows.
pub(crate) const MOST_LIGHTS: usize = 8;

/// What a picture settles its drawings with, once its view and poses are final.
pub(crate) struct Settling<'a> {
    pub(crate) now: f64,
    pub(crate) dt: f32,
    pub(crate) eye: [f32; 3],
    pub(crate) showing: Showing<'a>,
    pub(crate) events: Option<&'a EventRing>,
    pub(crate) most_particles: usize,
    pub(crate) amount: f32,
    pub(crate) effects: &'a BTreeMap<u128, EffectSpec>,
    /// What the picture shows, for a host that draws no more than that.
    pub(crate) sight: Option<Sight>,
    /// How tall the sprites are, for a host that has read their sheets.
    pub(crate) shapes: &'a Shapes,
    pub(crate) level: crate::Level3d<'a>,
    /// What hides the sky, for a host that lights what it draws.
    pub(crate) roofs: Option<roof::Roofs<'a>>,
}

impl Settling<'_> {
    fn place(&self, spot: Spot3d) -> Option<Spotted> {
        let place = self.showing.spot(spot, self.events)?;
        place
            .at
            .iter()
            .all(|part| part.is_finite())
            .then_some(place)
    }

    pub(crate) fn sight(view: View, extent: [f32; 2]) -> Sight {
        Sight::new(view, extent)
    }
}

impl Drawings {
    /// Start a picture: what was asked for the last one alone is forgotten.
    pub(crate) fn begin(&mut self) {
        self.bursts.clear();
        self.emits.clear();
    }

    /// Going back in time leaves no mark of what has not happened yet.
    pub(crate) fn rewind(&mut self) {
        self.lines = line::Lines::default();
        self.trails = trail::Trails::default();
        self.decals = decal::Decals::default();
        self.lights.clear();
    }

    #[cfg(feature = "multiplayer")]
    pub(super) fn renumber(
        &mut self,
        renumbered: &crate::game::multiplayer::prediction::births::Renumbered,
    ) {
        self.lines.renumber(renumbered);
        self.decals.renumber(renumbered);
        self.lights
            .retain_mut(|light| light.spot.renumber(renumbered));
    }

    /// The lines for the maker of the game, each once.
    pub(crate) fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }

    /// A spot that this picture has no place for draws nothing.
    fn lost(&mut self, what: &str, spot: Spot3d, caller: Caller) {
        if self.lost.contains(&caller) {
            return;
        }
        self.lost.push(caller);
        let why = match spot.0 {
            Spot::At(_) => "whose place is no number",
            Spot::On(..) => {
                "on an entity that never had a Transform3d, or that went more than a second ago"
            }
        };
        self.notices.push(format!(
            "Draw3d::{what} at {}:{}: the spot is one {why}, so nothing is drawn. Take it from an entity of this picture or from an event that was just sent.",
            caller.file(),
            caller.line()
        ));
    }

    fn settle(&mut self, particles: &mut ScreenParticles, picture: &Settling<'_>) {
        self.settle_particles(particles, picture);
        self.settle_lights(picture);
        self.joints.clear();
        self.ribbons.clear();
        self.settle_lines(picture);
        self.settle_trails(picture);
        self.settle_decals(picture);
        if let Some(sight) = picture.sight {
            let joints = &self.joints;
            self.ribbons.retain(|ribbon| ribbon.shows(joints, &sight));
            self.shown_decals.retain(|ShownDecal { drawn, .. }| {
                let across = drawn.size * picture.shapes.across(drawn.sprite.id);
                sight.sees(drawn.at, across * 0.5)
            });
        }
    }

    fn settle_particles(&mut self, particles: &mut ScreenParticles, picture: &Settling<'_>) {
        let place = |spot| picture.place(spot);
        let scene = Scene {
            now: picture.now,
            dt: picture.dt,
            most: picture.most_particles,
            amount: picture.amount,
            effects: picture.effects,
            place: &place,
            sight: picture.sight,
            shapes: picture.shapes,
            roofs: picture.roofs.as_ref(),
        };
        for (burst, caller) in std::mem::take(&mut self.bursts) {
            match picture.place(burst.spot) {
                Some(place) => particles.burst3d(&burst, place, caller.into(), &scene),
                None => self.lost("burst", burst.spot, caller),
            }
        }
        for emit in std::mem::take(&mut self.emits) {
            let Some(place) = picture.place(emit.spot) else {
                self.lost("emit", emit.spot, emit.caller);
                continue;
            };
            particles.pending_emits.push(PendingEmit {
                effect: emit.effect,
                at: place.at,
                caller: emit.caller,
                key: emit.key,
                color: emit.color,
                scale: emit.scale,
                direction: None,
                rate: emit.rate,
                deep: Some(Aim {
                    of: emit.spot.of(picture.showing),
                    spot: emit.spot,
                    place,
                    toward: emit.toward,
                    drift: emit.drift,
                    made: emit.caller.into(),
                }),
            });
        }
        particles.settle3d(&scene);
    }

    fn settle_lights(&mut self, picture: &Settling<'_>) {
        self.shown_lights.clear();
        let mut lights = std::mem::take(&mut self.lights);
        lights.retain_mut(|light| {
            if !light.lasting.shows(picture.now) {
                return false;
            }
            light.place = picture.place(light.spot).or(light.place);
            let Some(place) = light.place else {
                self.lost("light", light.spot, light.caller);
                return false;
            };
            let toward = Aim {
                of: None,
                spot: light.spot,
                place,
                toward: light.toward,
                drift: [0.0; 3],
                made: light.caller.into(),
            }
            .axis();
            let at = place
                .held
                .map_or(place.at, |held| held.shrink.lamp(held.at));
            let shown = LightLook3d::drawn(&light.light, at, toward).map(|look| LightLook3d {
                made: light.caller.into(),
                ..look
            });
            self.shown_lights.extend(shown);
            true
        });
        self.lights = lights;
        // Keep the lights that matter most where the picture is taken from.
        let matters = |light: &LightLook3d| light.matters(picture.eye);
        self.shown_lights
            .sort_by(|a, b| matters(b).total_cmp(&matters(a)));
        self.shown_lights.truncate(MOST_LIGHTS);
    }
}

/// How a picture settles what `Draw3d` drew.
type Settle = fn(&mut Drawings, &mut ScreenParticles, &Settling<'_>);

/// A screen value whose presence says that a frame function takes `Draw3d`, with the code that only
/// such a game needs. No other mention of it is made, so that a game without one is built without.
pub(crate) struct UsesDraw3d {
    pub(crate) settle: Settle,
    /// The part of the asked particles that the device has room for, from its host.
    pub(crate) thrown: Cell<f32>,
    /// How tall the sprites are, from its host once that has read their sheets.
    pub(crate) shapes: RefCell<Arc<Shapes>>,
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) host: crate::game::HostDrawn3d,
}

fn uses_draw3d() -> MakeValue {
    fn make() -> RefCell<Box<dyn std::any::Any + Send>> {
        RefCell::new(Box::new(UsesDraw3d {
            settle: Drawings::settle,
            thrown: Cell::new(1.0),
            shapes: RefCell::default(),
            #[cfg(all(
                feature = "play",
                any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
            ))]
            host: crate::game::HOST_DRAWN3D,
        }))
    }
    (std::any::TypeId::of::<UsesDraw3d>(), make)
}

impl FrameArgument for Draw3d<'_> {
    type Scratch = ();
    type Item<'a> = Draw3d<'a>;

    fn screen() -> Option<MakeValue> {
        Some(uses_draw3d())
    }

    fn needs(needs: &mut Vec<Need>) {
        needs.push(Need::of::<Draw3d<'static>>(NeedKind::Deep));
    }

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> crate::Result<Self::Item<'a>> {
        Ok(Draw3d {
            looks: context.looks,
        })
    }
}

fn finite(place: [f32; 3]) -> [f32; 3] {
    place.map(|part| if part.is_finite() { part } else { 0.0 })
}

/// The way of length one, or up for what has none.
fn unit(way: [f32; 3]) -> Point {
    Point::from_array(way).try_normalize().unwrap_or(Point::Y)
}

/// Where an entity's own frame has a point and a way of the world.
#[derive(Clone, Copy)]
struct Frame3d {
    at: Point,
    turn: Quat,
    scale: Point,
}

impl Frame3d {
    fn of(showing: Showing<'_>, entity: Entity, shown: bool) -> Option<Self> {
        let standing = showing.standing;
        let handle = standing.handle(entity)?;
        if shown {
            let stood = showing.shown::<crate::Transform3d>(handle, entity)?;
            if stood.hidden || stood.held.is_some() {
                return None;
            }
            return Some(Self::new(
                stood.pose.position,
                stood.pose.rotation,
                stood.scale,
            ));
        }
        let now = standing.stands::<crate::Transform3d>(entity)?;
        Some(Self::new(
            now.position.f32(),
            now.rotation,
            [now.scale.float(); 3],
        ))
    }

    fn new(at: [f32; 3], turn: crate::Rot3, scale: [f32; 3]) -> Self {
        let (vector, real) = turn.to_quaternion();
        let [x, y, z] = vector.f32();
        Self {
            at: Point::from_array(at),
            turn: Quat::from_xyzw(x, y, z, real.float()),
            scale: Point::from_array(scale),
        }
    }

    fn point_in(self, at: [f32; 3]) -> Point {
        let safe = self
            .scale
            .map(|part| if part.abs() < 1e-6 { 1.0 } else { part });
        self.turn.conjugate() * (Point::from_array(at) - self.at) / safe
    }

    fn point_out(self, at: Point) -> Point {
        self.at + self.turn * (at * self.scale)
    }
}
