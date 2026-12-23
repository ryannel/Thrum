//! The 3D shapes entities show, what they are made of, and one screen's changes to them.
use std::{cell::RefCell, collections::HashMap, hash::BuildHasherDefault};

use crate::{Color, Component, Data, Entity, Num, Pose3d, Seconds, Transform3d, Vec3, vec3};

use super::{
    EventCursor, FrameArgument, FrameContext,
    look::{IdentityHasher, Looks, Shown},
};

#[derive(Data, Copy)]
pub(crate) enum Solid {
    Cuboid,
    Sphere,
    Capsule,
    Cylinder,
    Cone,
}

/// A 3D shape an entity shows at its `Transform3d`, in metres.
///
/// The transform is at the shape's centre, or at the middle of its foot with
/// [`standing`](Self::standing). A shape with no size on one axis shows nothing.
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
    pub(crate) standing: bool,
    /// What the shape is made of. A rule can change it at any tick.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn burn(model: &mut Model) { model.material = Material::glowing(Color::hex(0xff7a30)); }
    /// ```
    pub material: Material,
}

impl Model {
    fn solid(solid: Solid, size: Vec3) -> Self {
        Self {
            solid,
            size,
            standing: false,
            material: Material::matte(Color::WHITE),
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

    /// Put the transform at the middle of the shape's foot instead of at its centre, so a shape
    /// at height zero stands on the ground and grows upward from it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _tree = (Transform3d::ORIGIN, Model::cone(1, 3).standing());
    /// ```
    #[must_use]
    pub const fn standing(mut self) -> Self {
        self.standing = true;
        self
    }

    /// Make the shape of a material, or of a colour for a matte one.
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

    /// A surface that shines with its own colour by day and by night. It lights nothing else.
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
        for (channel, by) in self.color.0.iter_mut().zip(tint.0) {
            *channel = *channel * by;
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
    flash_until: Option<f32>,
    hidden: bool,
}

impl Default for ModelDressing {
    fn default() -> Self {
        Self {
            turn: [0.0; 3],
            offset: [0.0; 3],
            scale: [1.0; 3],
            tint: None,
            material: None,
            flash_until: None,
            hidden: false,
        }
    }
}

impl ModelDressing {
    /// Whether the picture shows the model somewhere other than where the world puts it.
    pub(crate) fn moves(&self) -> bool {
        self.turned()
            || self.offset.iter().any(|axis| *axis != 0.0)
            || self.scale.iter().any(|axis| (axis - 1.0).abs() > 0.0)
    }

    fn turned(&self) -> bool {
        self.turn.iter().any(|angle| *angle != 0.0)
    }

    /// How the picture turns a model whose entity is turned so.
    pub(crate) fn rotated(&self, own: crate::Rot3) -> crate::Rot3 {
        if self.turned() {
            own * crate::Rot3::turned(self.turn)
        } else {
            own
        }
    }

    pub(crate) const fn hides(&self) -> bool {
        self.hidden
    }

    /// The material this picture shows for a model made of `own`.
    pub(crate) fn material(&self, own: Material) -> Material {
        if self.flash_until.is_some() {
            return Material::glowing(Color::WHITE);
        }
        let shown = self.material.unwrap_or(own);
        self.tint.map_or(shown, |tint| shown.tinted(tint))
    }

    /// Where the picture shows a model whose entity is at `pose`, and its scale on each axis.
    pub(crate) fn place(&self, mut pose: Pose3d) -> (Pose3d, [f32; 3]) {
        for (axis, offset) in pose.position.iter_mut().zip(self.offset) {
            *axis += offset;
        }
        pose.rotation = self.rotated(pose.rotation);
        (pose, self.scale.map(|axis| axis * pose.scale))
    }
}

/// One picture's model dressings, a slot for each entity it names.
#[derive(Default)]
pub(crate) struct ModelDressings {
    index: HashMap<Entity, u32, BuildHasherDefault<IdentityHasher>>,
    slots: Vec<(Entity, ModelDressing)>,
}

impl ModelDressings {
    /// Start a picture: everything but a flash that is still playing is as the world has it.
    pub(crate) fn begin(&mut self, time: f32) {
        self.index.clear();
        self.slots.retain_mut(|(_, dressing)| {
            let flash_until = dressing.flash_until.filter(|until| *until > time);
            *dressing = ModelDressing {
                flash_until,
                ..ModelDressing::default()
            };
            flash_until.is_some()
        });
        for (slot, (entity, _)) in (0..).zip(&self.slots) {
            self.index.insert(*entity, slot);
        }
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

impl ShownModel<'_> {
    fn set(&mut self, change: impl FnOnce(&mut ModelDressing)) {
        change(&mut self.looks.borrow_mut().models.slots[self.slot as usize].1);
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
        let until = self.time + duration.num().float().max(0.0);
        self.set(|dressing| dressing.flash_until = Some(until));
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
    /// Whether a frame function hid the model.
    ///
    /// ```
    /// fn hidden(look: thrum::ModelLook) -> bool { look.hidden }
    /// ```
    pub hidden: bool,
}

impl ModelDressings {
    pub(crate) fn look(&self, entity: Entity, model: Model, at: Transform3d) -> ModelLook {
        let dressing = self.get(entity).copied().unwrap_or_default();
        ModelLook {
            material: dressing.material(model.material),
            scale: dressing.scale.map(|axis| axis * at.scale.float()),
            hidden: dressing.hidden,
        }
    }
}
