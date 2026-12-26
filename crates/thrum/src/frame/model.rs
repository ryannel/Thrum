//! The 3D shapes entities show, what they are made of, and one screen's changes to them.
use std::{cell::RefCell, collections::HashMap, hash::BuildHasherDefault};

use crate::{
    Angle, Collider3d, Color, Component, Data, Entity, Num, Rot3, Seconds, Tick, Transform3d, Vec3,
    vec3,
};

use super::{
    EventCursor, FrameArgument, FrameContext,
    held::{Hand, Hold, Shrink},
    kick::{Kick, Kicks, Moved},
    look::{Flash, IdentityHasher, Looks, Shown},
};

mod asset;
mod shape;
mod surface;

pub(crate) use asset::Name;
pub use asset::{ModelAsset, ModelClip, Play};
pub(crate) use asset::{Played, PlayedPose, Playing};
#[cfg(all(
    feature = "play",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
pub(crate) use shape::Shape;
pub(crate) use shape::{Made, Stance};
pub(crate) use surface::Cover;
#[cfg(all(
    feature = "play",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
pub(crate) use surface::{Laid, Pattern};

#[derive(Data, Copy)]
pub(crate) enum Solid {
    Cuboid,
    Sphere,
    Capsule,
    Cylinder,
    Cone,
    Asset(ModelAsset),
    Made(Made),
}

/// A 3D shape, or a model from the game's `assets/` folder, that an entity shows at its
/// `Transform3d`, in metres.
///
/// The transform is at a shape's centre and at the origin of a model's own file, or at the middle
/// of either's foot with [`standing`](Self::standing). A shape with no size on one axis shows
/// nothing.
///
/// ```
/// use thrum::prelude::*;
/// fn stage(mut entities: Entities) {
///     entities.spawn((
///         Transform3d::at(0, 1, 0),
///         Model::cuboid(2, 1, 2).material(Material::metal(Color::GOLD)),
///     ));
/// }
/// ```
#[derive(Component)]
pub struct Model {
    pub(crate) solid: Solid,
    pub(crate) size: Vec3,
    pub(crate) stance: Stance,
    /// How far the shape is turned from its own ahead to its entity's.
    pub(crate) turn: Angle,
    /// What the shape is made of. A rule can change it at any tick.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn burn(model: &mut Model) { model.material = Material::glowing(Color::hex(0xff7a30)); }
    /// ```
    pub material: Material,
    /// What an asset's model plays.
    pub(crate) played: Option<Played>,
}

impl Model {
    fn solid(solid: Solid, size: Vec3) -> Self {
        Self {
            solid,
            size,
            stance: Stance::default(),
            turn: Angle::ZERO,
            material: Material::matte(Color::WHITE),
            played: None,
        }
    }

    /// A model from the game's `assets/` folder, in its own materials and at its own size. It
    /// stands still until [`play`](Self::play) or [`playing`](Self::playing) names a clip.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # mod art { pub mod props { pub const CRATE: thrum::ModelAsset =
    /// #     thrum::ModelAsset::new("props/crate", [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]); } }
    /// let _crate = (Transform3d::at(2, 0, -3), Model::new(art::props::CRATE));
    /// ```
    pub fn new(asset: ModelAsset) -> Self {
        Self {
            material: Material::own(Color::WHITE),
            ..Self::solid(Solid::Asset(asset), asset.size())
        }
    }

    fn round(solid: Solid, radius: Num, height: Num) -> Self {
        Self::solid(solid, vec3(radius * 2, height, radius * 2))
    }

    /// A box by its width, height and depth.
    ///
    /// ```
    /// let _crate = thrum::Model::cuboid(1, 1, 1);
    /// ```
    pub fn cuboid(width: impl Into<Num>, height: impl Into<Num>, depth: impl Into<Num>) -> Self {
        Self::solid(Solid::Cuboid, vec3(width, height, depth))
    }

    /// A ball by its radius.
    ///
    /// ```
    /// let _ball = thrum::Model::sphere(0.5);
    /// ```
    pub fn sphere(radius: impl Into<Num>) -> Self {
        let radius = radius.into();
        Self::round(Solid::Sphere, radius, radius * 2)
    }

    /// A ball drawn out to a width, height and depth, such as a head, a pebble or a flame.
    ///
    /// ```
    /// let _egg = thrum::Model::ellipsoid(0.05, 0.07, 0.05);
    /// ```
    pub fn ellipsoid(width: impl Into<Num>, height: impl Into<Num>, depth: impl Into<Num>) -> Self {
        Self::solid(Solid::Sphere, vec3(width, height, depth))
    }

    /// An upright capsule by its radius and full height, round caps included. A height under
    /// twice the radius shows a ball.
    ///
    /// ```
    /// let _person = thrum::Model::capsule(0.4, 1.8);
    /// ```
    pub fn capsule(radius: impl Into<Num>, height: impl Into<Num>) -> Self {
        let radius = radius.into();
        Self::round(Solid::Capsule, radius, height.into().max(radius * 2))
    }

    /// An upright cylinder by its radius and height.
    ///
    /// ```
    /// let _trunk = thrum::Model::cylinder(0.3, 2);
    /// ```
    pub fn cylinder(radius: impl Into<Num>, height: impl Into<Num>) -> Self {
        Self::round(Solid::Cylinder, radius.into(), height.into())
    }

    /// An upright cone by the radius of its foot and its height, with its point at the top.
    ///
    /// ```
    /// let _tent = thrum::Model::cone(1.5, 2);
    /// ```
    pub fn cone(radius: impl Into<Num>, height: impl Into<Num>) -> Self {
        Self::round(Solid::Cone, radius.into(), height.into())
    }

    /// Put the transform at the middle of the model's foot instead of at its centre or its
    /// file's origin, so a model at height zero stands on the ground and grows upward from it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _tree = (Transform3d::ORIGIN, Model::cone(1, 3).standing());
    /// ```
    #[must_use]
    pub const fn standing(mut self) -> Self {
        self.stance.standing = true;
        self
    }

    /// Make it only as solid as the box around it, where a level holds it and in its
    /// [`collider`](Self::collider). Without this a model from a file and a made shape are as solid as
    /// they look.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const SHELF: ModelAsset = ModelAsset::new("shelf", [-1.0, 0.0, -0.2], [1.0, 2.0, 0.2]);
    /// // Nothing is to fall between its boards.
    /// let shelf = Model::new(SHELF).as_box();
    /// assert_eq!(shelf.collider(), Collider3d::cuboid(2, 2, 0.4).standing());
    /// ```
    #[must_use]
    pub const fn as_box(mut self) -> Self {
        self.stance.boxed = true;
        self
    }

    /// Turn the model about its own upright axis on its entity, to the left for a positive angle.
    /// An entity's ahead is `-z`, and so is its model's: this turns a file made to face another
    /// way. A [`Figure`](crate::Figure) finds the front of its file by itself and leaves this out.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const DUCK: ModelAsset = ModelAsset::new("duck", [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]);
    /// // Its file faces +z, as many do.
    /// let _duck = Model::new(DUCK).turned_y(Angle::degrees(180));
    /// ```
    #[must_use]
    pub const fn turned_y(mut self, angle: Angle) -> Self {
        self.turn = angle;
        self
    }

    /// Stretch the model to a width, height and depth, on its own axes before any turn.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const PLANK: ModelAsset = ModelAsset::new("plank", [0.0; 3], [2.0, 0.1, 0.3]);
    /// let _shelf = Model::new(PLANK).size(3, 0.1, 0.3);
    /// ```
    #[must_use]
    pub fn size(
        mut self,
        width: impl Into<Num>,
        height: impl Into<Num>,
        depth: impl Into<Num>,
    ) -> Self {
        self.size = vec3(width, height, depth);
        self
    }

    /// Grow or shrink the whole model until it is this tall.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const OAK: ModelAsset = ModelAsset::new("oak", [-2.0, 0.0, -2.0], [2.0, 5.0, 2.0]);
    /// let _sapling = Model::new(OAK).height(1.5);
    /// ```
    #[must_use]
    pub fn height(mut self, height: impl Into<Num>) -> Self {
        if self.size.y > 0 {
            self.size = self.size * (height.into() / self.size.y);
        }
        self
    }

    /// Begin with a clip that has played since the game's clock started, as a flag's or a
    /// mill's does. For one that starts at some moment, use [`play`](Self::play).
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const MILL: ModelAsset = ModelAsset::new("mill", [-2.0, 0.0, -2.0], [2.0, 5.0, 2.0]);
    /// # const TURN: ModelClip = ModelClip::new("mill", "Turn", 4.0);
    /// let _mill = Model::new(MILL).playing(TURN.speed(0.5));
    /// ```
    #[must_use]
    pub fn playing(mut self, play: impl Into<Play>) -> Self {
        self.played = Some(Played::since_the_start(play.into()));
        self
    }

    /// Play a clip from this tick on, blending out of the clip before it. A clip that plays
    /// already goes on, at a new speed if that changed, so a rule can say in every tick what
    /// should play. One played [`once`](ModelClip::once) holds its end for the same reason: play it
    /// again with [`restart`](ModelClip::restart).
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const IDLE: ModelClip = ModelClip::new("fox", "Idle", 2.0);
    /// # const RUN: ModelClip = ModelClip::new("fox", "Run", 0.8);
    /// #[derive(Component)] struct Fox { speed: Num }
    /// fn gaits(mut foxes: Query<(&Fox, &mut Model)>, tick: Tick) {
    ///     for (fox, mut model) in &mut foxes {
    ///         if fox.speed > 0.1 {
    ///             model.play(RUN.speed(fox.speed / 4), tick);
    ///         } else {
    ///             model.play(IDLE, tick);
    ///         }
    ///     }
    /// }
    /// ```
    pub fn play(&mut self, play: impl Into<Play>, tick: Tick) {
        Played::play(&mut self.played, play.into(), tick);
    }

    /// Stop playing and stand as the model's file has it at rest.
    ///
    /// ```
    /// fn park(cart: &mut thrum::Model) { cart.rest(); }
    /// ```
    pub fn rest(&mut self) {
        self.played = None;
    }

    /// Whether a clip played [`once`](ModelClip::once) has come to its end.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const IDLE: ModelClip = ModelClip::new("fox", "Idle", 2.0);
    /// fn after_the_bite(fox: &mut Model, tick: Tick) {
    ///     if fox.finished(tick) { fox.play(IDLE, tick); }
    /// }
    /// ```
    pub fn finished(&self, tick: Tick) -> bool {
        self.played.is_some_and(|played| played.finished(tick))
    }

    /// A collider that fits the model where it is drawn, for a body that moves and for the rays,
    /// moves and queries that meet it. A ball, a capsule and a box have their own shape, and a made
    /// shape has up to eight solids that follow it. A model of a file has the hulls that the tool
    /// worked out from it, at most eight, so a barrel rolls and a chair stands on its legs.
    /// [`as_box`](Self::as_box) gives it the box around it, which is also what a cylinder, a cone and
    /// a model that has no hull take.
    ///
    /// What stands still belongs in the level, where a model is solid by its own surface.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const CRATE: ModelAsset = ModelAsset::new("crate", [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]);
    /// let model = Model::new(CRATE);
    /// assert_eq!(model.collider(), Collider3d::cuboid(1, 1, 1).standing());
    /// let _crate = (Transform3d::at(0, 0, 0), model, model.collider());
    /// ```
    pub fn collider(&self) -> Collider3d {
        let Vec3 { x, y, z } = self.size;
        if let Solid::Asset(asset) = self.solid
            && !self.stance.boxed
            && let Some(own) = crate::scenery::solid(asset)
            && !own.is_box(asset)
            && !own.hulls().is_empty()
        {
            let hulls = Collider3d::hulls(own.hulls(), self.stretch(asset)).turned(self.facing());
            // The middle of its box is where it is drawn, whether or not it is on its foot.
            let by = self.stretch(asset);
            let middle = asset.middle();
            let middle = vec3(middle.x * by.x, middle.y * by.y, middle.z * by.z);
            let shift = self.centre() - self.facing().rotate(middle);
            return hulls.offset(shift.x, shift.y, shift.z);
        }
        let shape = match self.solid {
            _ if self.stance.boxed => Collider3d::cuboid(x, y, z),
            Solid::Sphere => Collider3d::sphere(x / 2),
            Solid::Capsule => Collider3d::capsule(x / 2, y),
            Solid::Made(made) => self.made_collider(made),
            _ => Collider3d::cuboid(x, y, z),
        };
        let centre = self.centre();
        shape
            .turned(self.facing())
            .offset(centre.x, centre.y, centre.z)
    }

    /// The turn from the shape's own axes to its entity's.
    pub(crate) fn facing(&self) -> Rot3 {
        let turn = if self.turn == Angle::ZERO {
            Rot3::IDENTITY
        } else {
            Rot3::about_y(self.turn)
        };
        if self.stance.tip == Angle::ZERO {
            return turn;
        }
        turn * Rot3::about(-Vec3::X, self.stance.tip)
    }

    /// How far the size stretches an asset on each axis. An asset that is flat on an axis
    /// stays flat.
    pub(crate) fn stretch(&self, asset: ModelAsset) -> Vec3 {
        let by = |size: Num, own: Num| if own > 0 { size / own } else { Num::ONE };
        let own = asset.size();
        vec3(
            by(self.size.x, own.x),
            by(self.size.y, own.y),
            by(self.size.z, own.z),
        )
    }

    /// The middle of the model's box from its transform, on its entity's axes.
    pub(crate) fn centre(&self) -> Vec3 {
        match self.solid {
            _ if self.stance.standing => Vec3::UP * self.reaches_down(),
            Solid::Asset(asset) => {
                let (middle, by) = (asset.middle(), self.stretch(asset));
                self.facing()
                    .rotate(vec3(middle.x * by.x, middle.y * by.y, middle.z * by.z))
            }
            Solid::Made(_) => self.facing().rotate(self.off_centre()),
            _ => Vec3::ZERO,
        }
    }

    /// Make the shape of a material, or of a colour for a matte one. An asset takes it over
    /// the whole model, and keeps its relief.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _grass = Model::cuboid(4, 1, 4).material(Color::GREEN);
    /// let _coin = Model::cylinder(0.3, 0.05).material(Material::metal(Color::GOLD));
    /// ```
    #[must_use]
    pub fn material(mut self, material: impl Into<Material>) -> Self {
        self.material = material.into();
        self
    }
}

/// How a surface takes light: its colour, how rough it is, whether it is a metal and how much it
/// glows.
///
/// A colour on its own is a matte material wherever one is asked for.
///
/// ```
/// use thrum::prelude::*;
/// let _wet_stone = Material::matte(Color::hex(0x55585c)).roughness(0.3);
/// ```
#[derive(Data, Copy)]
pub struct Material {
    pub(crate) color: Color,
    pub(crate) roughness: Num,
    pub(crate) metal: bool,
    pub(crate) glow: Num,
    pub(crate) cover: Cover,
}

impl Material {
    /// A dull surface, such as cloth, soil or painted wood.
    ///
    /// ```
    /// let _clay = thrum::Material::matte(thrum::Color::hex(0xb5651d));
    /// ```
    pub fn matte(color: Color) -> Self {
        Self {
            color,
            roughness: Num::ratio(17, 20),
            metal: false,
            glow: Num::ZERO,
            cover: Cover::Plain,
        }
    }

    /// The materials in an asset's own file, their colours multiplied by this one. White leaves
    /// them as they are, which is how [`Model::new`] starts. Roughness and glow stay the file's.
    /// A built-in shape has no materials of its own, and is matte.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const FLAG: ModelAsset = ModelAsset::new("flag", [0.0; 3], [1.0, 2.0, 0.1]);
    /// let _blue_flag = Model::new(FLAG).material(Material::own(Color::BLUE));
    /// ```
    pub fn own(color: Color) -> Self {
        Self {
            cover: Cover::Own,
            ..Self::matte(color)
        }
    }

    /// A polished metal, which reflects the sky and the Sun in its own colour.
    ///
    /// ```
    /// let _coin = thrum::Material::metal(thrum::Color::GOLD);
    /// ```
    pub fn metal(color: Color) -> Self {
        Self {
            roughness: Num::ratio(1, 4),
            metal: true,
            ..Self::matte(color)
        }
    }

    /// A surface that shines with its own colour by day and by night. Give its entity a
    /// [`Light3d::glow`](crate::Light3d::glow) to light what is round it.
    ///
    /// ```
    /// let _lamp = thrum::Material::glowing(thrum::Color::hex(0xffd58a));
    /// ```
    pub fn glowing(color: Color) -> Self {
        Self::matte(color).glow(1)
    }

    /// Set how rough the surface is, from polished at 0 to chalk at 1.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _worn_steel = Material::metal(Color::GREY).roughness(0.6);
    /// ```
    #[must_use]
    pub fn roughness(mut self, roughness: impl Into<Num>) -> Self {
        self.roughness = roughness.into().max(Num::ZERO).min(Num::ONE);
        self
    }

    /// Set how strongly the surface shines with its own colour: 0 not at all, 1 as
    /// [`glowing`](Self::glowing) does, and more for a brighter one.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _embers = Material::matte(Color::hex(0x7a2410)).glow(0.3);
    /// ```
    #[must_use]
    pub fn glow(mut self, amount: impl Into<Num>) -> Self {
        self.glow = amount.into().max(Num::ZERO);
        self
    }

    fn tinted(mut self, tint: Color) -> Self {
        let change = |color: &mut Color| {
            for (channel, by) in color.0.iter_mut().zip(tint.0) {
                *channel *= by;
            }
        };
        change(&mut self.color);
        if let Cover::Laid(laid) = &mut self.cover {
            change(&mut laid.second);
        }
        self
    }
}

impl From<Color> for Material {
    fn from(color: Color) -> Self {
        Self::matte(color)
    }
}

/// What one screen changes about one entity's model.
#[derive(Clone, Copy)]
pub(crate) struct ModelDressing {
    turn: [f32; 3],
    offset: [f32; 3],
    scale: [f32; 3],
    tint: Option<Color>,
    material: Option<Material>,
    flash: Option<Flash>,
    hidden: bool,
    playing: Option<Screened>,
    /// Where the player holds it in this picture.
    pub(super) hold: Option<Hold>,
    /// How far its kicks have it in this picture, once they are settled.
    kicked: Option<Moved>,
}

/// A clip a frame function plays, on the screen's clock.
#[derive(Clone, Copy)]
struct Screened {
    playing: Playing,
    since: f32,
    /// Whether this picture's frame functions asked for it.
    asked: bool,
}

impl Default for ModelDressing {
    fn default() -> Self {
        Self {
            turn: [0.0; 3],
            offset: [0.0; 3],
            scale: [1.0; 3],
            tint: None,
            material: None,
            flash: None,
            hidden: false,
            playing: None,
            hold: None,
            kicked: None,
        }
    }
}

impl ModelDressing {
    /// Whether the picture shows the model somewhere other than where the world puts it.
    pub(crate) fn moves(&self) -> bool {
        self.turned()
            || self.hold.is_some()
            || self.kicked.is_some()
            || self.offset.iter().any(|axis| *axis != 0.0)
            || self.scale.iter().any(|axis| (axis - 1.0).abs() > 0.0)
    }

    fn turned(&self) -> bool {
        self.turn.iter().any(|angle| *angle != 0.0)
    }

    /// Where the picture has a model on what it is attached to: turned, and kicked about its own
    /// origin.
    pub(crate) fn posed(&self, own: crate::Pose3d) -> crate::Pose3d {
        let mut posed = own;
        if self.turned() {
            posed.rotation = own.rotation * Rot3::turned(self.turn);
        }
        if let Some(kicked) = self.kicked {
            let [x, y, z] = kicked.shift().to_array();
            let away = posed.rotation.rotate(vec3(x, y, z)).f32();
            posed.position = std::array::from_fn(|axis| own.position[axis] + away[axis]);
            let [x, y, z, w] = kicked.turn().to_array();
            let turn = Rot3::from_quaternion(vec3(x, y, z), crate::num(w));
            posed.rotation = posed.rotation * turn;
        }
        posed
    }

    /// Where the hand has the model, at its entity's scale, and the field of view it shows through.
    pub(crate) fn held(&self, hand: &Hand, scale: f32) -> Option<(crate::Pose3d, f32)> {
        let hold = self.hold?;
        let mut pose = hand.pose(&hold, self.kicked.unwrap_or_default(), scale);
        if self.turned() {
            pose.rotation = pose.rotation * Rot3::turned(self.turn);
        }
        Some((pose, hold.fov))
    }

    pub(crate) const fn hides(&self) -> bool {
        self.hidden
    }

    /// Whether a frame function plays a clip on it in this picture.
    pub(crate) fn plays(&self) -> bool {
        self.playing.is_some_and(|screened| screened.asked)
    }

    /// The pose of the clip this screen plays at `time` on its clock.
    pub(crate) fn pose(&self, time: f32) -> Option<PlayedPose> {
        self.playing
            .filter(|screened| screened.asked)
            .map(|screened| screened.playing.pose(f64::from(time - screened.since)))
    }

    /// The material this picture shows for a model made of `own`.
    pub(crate) fn material(&self, own: Material) -> Material {
        let shown = self.material.unwrap_or(own);
        let shown = self.tint.map_or(shown, |tint| shown.tinted(tint));
        match self.flash {
            Some(flash) if flash.strength >= 1.0 => Material::glowing(Color::WHITE),
            Some(flash) => {
                let by = crate::num(flash.strength);
                let mut lit = shown.glow(shown.glow.max(by));
                let whiten = |color: &mut Color| {
                    for channel in &mut color.0[..3] {
                        *channel += (Num::ONE - *channel) * by;
                    }
                };
                whiten(&mut lit.color);
                if let Cover::Laid(laid) = &mut lit.cover {
                    whiten(&mut laid.second);
                }
                lit
            }
            None => shown,
        }
    }

    /// Move a model that is already turned along the world's axes, and size it on its own.
    pub(crate) fn lay_on(&self, position: &mut [f32; 3], scale: &mut [f32; 3]) {
        for (axis, offset) in position.iter_mut().zip(self.offset) {
            *axis += offset;
        }
        for (axis, factor) in scale.iter_mut().zip(self.scale) {
            *axis *= factor;
        }
    }
}

/// A blow that a figure took on this screen.
#[derive(Clone, Copy)]
pub(crate) struct Blow {
    /// The way it pushed in the world, in metres a second.
    pub(crate) push: [f32; 3],
    /// How long before this picture it was, in seconds.
    pub(crate) since: f32,
    /// When the first picture showed it, on the screen's clock.
    start: Option<f64>,
}

/// A blow is forgotten after this many seconds, and a figure shows no more than the last few.
const BLOW_SECONDS: f32 = 1.5;
const MOST_BLOWS: usize = 4;

/// One picture's model dressings, a slot for each entity it names.
#[derive(Default)]
pub(crate) struct ModelDressings {
    index: HashMap<Entity, u32, BuildHasherDefault<IdentityHasher>>,
    slots: Vec<(Entity, ModelDressing)>,
    /// The kicks that are not over, which outlive their pictures.
    kicks: Vec<(Entity, Kicks)>,
    /// The blows that figures still show.
    blows: Vec<(Entity, Blow)>,
    /// The eye and hand of this picture, once its view is final.
    hand: Option<Hand>,
}

impl ModelDressings {
    /// Start a picture: everything but a flash that is still playing is as the world has it. A
    /// clip is kept for one more picture, for a frame function that asks for it again.
    pub(crate) fn begin(&mut self, time: f32) {
        self.hand = None;
        self.index.clear();
        self.slots.retain_mut(|(_, dressing)| {
            let flash = dressing.flash.filter(|flash| flash.plays(time));
            let playing = dressing.playing.filter(|screened| screened.asked);
            *dressing = ModelDressing {
                flash,
                playing: playing.map(|screened| Screened {
                    asked: false,
                    ..screened
                }),
                ..ModelDressing::default()
            };
            flash.is_some() || playing.is_some()
        });
        for (slot, (entity, _)) in (0..).zip(&self.slots) {
            self.index.insert(*entity, slot);
        }
    }

    /// The picture's view is final: put what is held in front of it and settle every kick.
    pub(crate) fn settle(&mut self, hand: Hand, clock: f64) {
        self.hand = Some(hand);
        let mut kicks = std::mem::take(&mut self.kicks);
        kicks.retain_mut(|(entity, kicks)| {
            let kicked = kicks.settle(clock);
            if kicked.is_some() {
                let slot = self.slot(*entity);
                self.slots[slot as usize].1.kicked = kicked;
            }
            kicked.is_some()
        });
        self.kicks = kicks;
        self.blows.retain_mut(|(_, blow)| {
            let start = *blow.start.get_or_insert(clock);
            #[expect(clippy::cast_possible_truncation, reason = "a blow is seconds old")]
            let since = (clock - start).max(0.0) as f32;
            blow.since = since;
            since < BLOW_SECONDS
        });
    }

    #[cfg(feature = "multiplayer")]
    pub(super) fn renumber(
        &mut self,
        renumbered: &crate::game::multiplayer::prediction::births::Renumbered,
    ) {
        renumbered.keys(&mut self.kicks);
        renumbered.keys(&mut self.blows);
        renumbered.keys(&mut self.slots);
        self.index.clear();
        for (slot, (entity, _)) in (0..).zip(&self.slots) {
            self.index.insert(*entity, slot);
        }
    }

    /// The blows that a figure still shows.
    pub(crate) fn blows(&self, entity: Entity) -> impl Iterator<Item = Blow> + '_ {
        let own = self.blows.iter().filter(move |(who, _)| *who == entity);
        own.map(|(_, blow)| *blow)
    }

    /// Forget every kick and blow: the world went back to before them.
    pub(crate) fn still(&mut self) {
        self.kicks.clear();
        self.blows.clear();
    }

    /// The near plane that still shows everything held from a view of this height, if anything is.
    pub(crate) fn near(&self, view: super::camera3d::View) -> Option<f32> {
        self.slots
            .iter()
            .filter(|(_, dressing)| !dressing.hidden)
            .filter_map(|(_, dressing)| Some(Shrink::new(view, dressing.hold?.fov).near()))
            .min_by(f32::total_cmp)
    }

    /// The entities the player holds in this picture.
    pub(crate) fn held(&self) -> impl Iterator<Item = Entity> + '_ {
        let held = self
            .slots
            .iter()
            .filter(|(_, dressing)| dressing.hold.is_some());
        held.map(|(entity, _)| *entity)
    }

    /// The eye and hand of this picture, once its view is final.
    pub(crate) const fn hand(&self) -> Option<&Hand> {
        self.hand.as_ref()
    }

    pub(crate) fn get(&self, entity: Entity) -> Option<&ModelDressing> {
        let slot = *self.index.get(&entity)?;
        Some(&self.slots[slot as usize].1)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (Entity, &ModelDressing)> + '_ {
        self.slots
            .iter()
            .map(|(entity, dressing)| (*entity, dressing))
    }

    fn slot(&mut self, entity: Entity) -> u32 {
        let slots = &mut self.slots;
        *self.index.entry(entity).or_insert_with(|| {
            slots.push((entity, ModelDressing::default()));
            u32::try_from(slots.len() - 1).expect("a screen dresses fewer than 2^32 models")
        })
    }
}

impl Shown<'_, Model> {
    /// Dress one entity's model on this screen.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Apple;
    /// fn bob(apples: Query<Entity, With<Apple>>, mut shown: Shown<Model>, frame: Frame) {
    ///     for apple in &apples {
    ///         shown.of(apple).turn_y(frame.seconds());
    ///     }
    /// }
    /// ```
    pub fn of(&mut self, entity: Entity) -> ShownModel<'_> {
        ShownModel {
            slot: self.looks.borrow_mut().models.slot(entity),
            looks: self.looks,
            time: self.time,
        }
    }
}

impl FrameArgument for Shown<'_, Model> {
    type Scratch = ();
    type Item<'a> = Shown<'a, Model>;

    fn needs(needs: &mut Vec<crate::frame::Need>) {
        needs.push(crate::frame::Need::of::<Shown<'static, Model>>(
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

/// A model dressed on the current screen for this picture. The world never sees it.
///
/// ```
/// use thrum::prelude::*;
/// fn dress(mut shown: Shown<Model>, entity: Entity) { let _model = shown.of(entity); }
/// ```
pub struct ShownModel<'a> {
    slot: u32,
    looks: &'a RefCell<Looks>,
    time: f32,
}

impl<'a> ShownModel<'a> {
    /// The same model once more.
    pub(super) fn again(&self) -> Self {
        let looks: &'a RefCell<Looks> = self.looks;
        ShownModel { looks, ..*self }
    }
}

impl ShownModel<'_> {
    pub(super) fn set(&mut self, change: impl FnOnce(&mut ModelDressing)) {
        change(&mut self.looks.borrow_mut().models.slots[self.slot as usize].1);
    }

    /// Kick this model alone, in its own axes or in the eye's while it is held. It settles by
    /// itself and adds up with the model's other kicks, of which the last 16 are kept.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn recoil(gun: &mut thrum::ShownModel) { gun.kick(Kick::back(0.05).up(4.0)); }
    /// ```
    pub fn kick(&mut self, kick: Kick) {
        let models = &mut self.looks.borrow_mut().models;
        let entity = models.slots[self.slot as usize].0;
        let known = models.kicks.iter().position(|(owner, _)| *owner == entity);
        let at = known.unwrap_or_else(|| {
            models.kicks.push((entity, Kicks::default()));
            models.kicks.len() - 1
        });
        models.kicks[at].1.kick(&kick);
    }

    /// Bend a [`Figure`](crate::Figure)'s back as a blow does, and let it swing upright again over
    /// what else it does. `push` is the way the blow went, in metres a second along the world's
    /// axes: 2 is a slap and 6 a club. It moves the picture alone. What a blow does to the figure's
    /// place, its walk or its health is a rule's.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Event)] struct Struck { who: Entity, push: Vec3 }
    /// fn hurt(blows: Events<Struck>, mut shown: Shown<Model>) {
    ///     for blow in blows.read() { shown.of(blow.who).flinch(blow.push); }
    /// }
    /// ```
    pub fn flinch(&mut self, push: impl Into<[f32; 3]>) {
        let push = push.into().map(|axis| finite(axis, 0.0));
        let models = &mut self.looks.borrow_mut().models;
        let entity = models.slots[self.slot as usize].0;
        let own = |(who, _): &(Entity, Blow)| *who == entity;
        let first = models.blows.iter().position(own);
        if models.blows.iter().filter(|blow| own(blow)).count() == MOST_BLOWS
            && let Some(first) = first
        {
            models.blows.remove(first);
        }
        let blow = Blow {
            push,
            since: 0.0,
            start: None,
        };
        models.blows.push((entity, blow));
    }

    /// Turn the model about its own upward axis by an angle in radians, anticlockwise seen from
    /// above, on top of the entity's own rotation. The entity still glides between ticks.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn spin(coin: &mut thrum::ShownModel, frame: Frame) { coin.turn_y(frame.seconds() * 3.0); }
    /// ```
    pub fn turn_y(&mut self, radians: f32) {
        self.set(|dressing| dressing.turn[1] = finite(radians, 0.0));
    }

    /// Tip the model about its own sideways axis by an angle in radians: its front lifts for a
    /// positive angle. It comes after `turn_y`.
    ///
    /// ```
    /// fn nod(head: &mut thrum::ShownModel) { head.turn_x(-0.2); }
    /// ```
    pub fn turn_x(&mut self, radians: f32) {
        self.set(|dressing| dressing.turn[0] = finite(radians, 0.0));
    }

    /// Lean the model about its own front-to-back axis by an angle in radians: it leans to its
    /// left for a positive angle. It comes after `turn_y` and `turn_x`.
    ///
    /// ```
    /// fn bank(ship: &mut thrum::ShownModel) { ship.turn_z(0.4); }
    /// ```
    pub fn turn_z(&mut self, radians: f32) {
        self.set(|dressing| dressing.turn[2] = finite(radians, 0.0));
    }

    /// Move the model along the world's axes, in metres.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn bob(apple: &mut thrum::ShownModel, frame: Frame) {
    ///     apple.offset([0.0, 0.1 * frame.seconds().sin(), 0.0]);
    /// }
    /// ```
    pub fn offset(&mut self, displacement: [f32; 3]) {
        self.set(|dressing| dressing.offset = displacement.map(|axis| finite(axis, 0.0)));
    }

    /// Multiply the model's size about its transform. What is attached to the entity grows with it.
    ///
    /// ```
    /// fn grow(apple: &mut thrum::ShownModel) { apple.scale(1.5); }
    /// ```
    pub fn scale(&mut self, multiplier: f32) {
        self.scale_xyz(multiplier, multiplier, multiplier);
    }

    /// Multiply the model's width, height and depth separately about its transform, to squash or
    /// stretch it. `scale(s)` is `scale_xyz(s, s, s)`. A part attached to the entity stretches the
    /// same way: one that stands at a slant gets longer or shorter along its own sides and is not
    /// skewed.
    ///
    /// ```
    /// fn land(hero: &mut thrum::ShownModel) { hero.scale_xyz(1.2, 0.7, 1.2); }
    /// ```
    pub fn scale_xyz(&mut self, x: f32, y: f32, z: f32) {
        self.set(|dressing| dressing.scale = [x, y, z].map(|axis| finite(axis, 1.0)));
    }

    /// Show the model in another material, or a matte colour.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn mark(goal: &mut thrum::ShownModel) { goal.material(Material::glowing(Color::GOLD)); }
    /// ```
    pub fn material(&mut self, material: impl Into<Material>) {
        let material = material.into();
        self.set(|dressing| dressing.material = Some(material));
    }

    /// Multiply the material's colour.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn chill(hero: &mut thrum::ShownModel) { hero.tint(Color::hex(0x9fc4ff)); }
    /// ```
    pub fn tint(&mut self, tint: Color) {
        self.set(|dressing| dressing.tint = Some(tint));
    }

    /// Light the model white for a duration on the screen's clock.
    ///
    /// ```
    /// fn hit(hero: &mut thrum::ShownModel) { hero.flash(thrum::seconds(0.1)); }
    /// ```
    pub fn flash(&mut self, duration: Seconds) {
        let flash = self.looks.borrow().flashes.begin(self.time, duration);
        self.set(|dressing| dressing.flash = flash);
    }

    /// Play a clip on this screen in place of the one the world plays, blending out of the clip
    /// the last picture's frame function asked for. Ask in every picture: a clip that plays
    /// already goes on, and one no longer asked for gives way to the world's.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const WAVE: ModelClip = ModelClip::new("clerk", "Wave", 1.2);
    /// #[derive(Component)] struct Clerk;
    /// fn greet(clerks: Query<Entity, With<Clerk>>, mut shown: Shown<Model>) {
    ///     for clerk in &clerks {
    ///         shown.of(clerk).play(WAVE);
    ///     }
    /// }
    /// ```
    pub fn play(&mut self, play: impl Into<Play>) {
        let time = self.time;
        self.set(|dressing| {
            let old = dressing
                .playing
                .map(|old| (old.playing, f64::from((time - old.since).max(0.0))));
            dressing.playing = match Playing::next(old, play.into()) {
                Some(playing) => Some(Screened {
                    playing,
                    since: time,
                    asked: true,
                }),
                None => dressing.playing.map(|old| Screened { asked: true, ..old }),
            };
        });
    }

    /// Leave the model out of this picture, with its shadow.
    ///
    /// ```
    /// fn first_person(me: &mut thrum::ShownModel) { me.hide(); }
    /// ```
    pub fn hide(&mut self) {
        self.set(|dressing| dressing.hidden = true);
    }
}

fn finite(value: f32, otherwise: f32) -> f32 {
    if value.is_finite() { value } else { otherwise }
}

/// How an entity's model looked in one picture, as `TestScreen::model_look` reads it.
///
/// ```
/// use thrum::prelude::*;
/// let mut game = Game::new("Orchard")
///     .scene(|scene: &mut Scene| scene.camera(Camera3d::default()))
///     .test()
///     .unwrap();
/// let apple = game
///     .spawn((Transform3d::ORIGIN, Model::sphere(0.1).material(Color::RED)))
///     .unwrap();
/// game.screen().picture(true).unwrap();
/// let look = game.screen().model_look(apple).unwrap();
/// assert_eq!(look.material, Material::matte(Color::RED));
/// assert!(!look.hidden);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct ModelLook {
    /// The material the picture shows.
    ///
    /// ```
    /// fn material(look: thrum::ModelLook) -> thrum::Material { look.material }
    /// ```
    pub material: Material,
    /// The scale on the model's own axes, the entity's own scale and its parents' included.
    ///
    /// ```
    /// fn squashed(look: thrum::ModelLook) -> bool { look.scale[1] < 1.0 }
    /// ```
    pub scale: [f32; 3],
    /// Whether a frame function hid the model, or something it is attached to.
    ///
    /// ```
    /// fn hidden(look: thrum::ModelLook) -> bool { look.hidden }
    /// ```
    pub hidden: bool,
    /// The clip an asset's model plays and the seconds into it, or `None` at rest.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # const RUN: ModelClip = ModelClip::new("fox", "Run", 0.8);
    /// fn runs(look: thrum::ModelLook) -> bool { look.clip.is_some_and(|(clip, _)| clip == RUN) }
    /// ```
    pub clip: Option<(ModelClip, f32)>,
}

impl ModelDressings {
    pub(crate) fn look(
        &self,
        entity: Entity,
        material: Material,
        at: Transform3d,
        pose: Option<PlayedPose>,
    ) -> ModelLook {
        let dressing = self.get(entity).copied().unwrap_or_default();
        ModelLook {
            material: dressing.material(material),
            scale: dressing.scale.map(|axis| axis * at.scale.float()),
            hidden: dressing.hidden,
            clip: pose.map(|pose| (pose.to.0, pose.to.1)),
        }
    }
}
