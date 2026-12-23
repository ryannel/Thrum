//! What one picture shows of each entity's model, for the host's rows and for a test's readings.
use crate::{
    Entity, Model, Pose3d, Rot3, TestGame, Transform3d, data::Stored, frame::model::ModelDressings,
    vec3,
};
use thrum_core::{Handle, sim::PublicationPage};

/// One entity's model in one picture, prediction and this screen's dressing included.
pub(super) struct ShownAs {
    pub(super) handle: Handle,
    pub(super) model: Model,
    pub(super) pose: Pose3d,
    /// The scale on each of the model's own axes, the entity's own scale included.
    pub(super) scale: [f32; 3],
    pub(super) hidden: bool,
}

/// Where one entity stands in one picture, its parents' places and dressings included.
struct Stood {
    pose: Pose3d,
    scale: [f32; 3],
    hidden: bool,
}

impl Stood {
    /// How much larger a part that is turned so within this entity is, on each of its own axes. A
    /// part under an uneven scale stretches as far as its parent does that way, and is never skewed.
    fn stretch(&self, turn: Rot3) -> [f32; 3] {
        let [x, y, z] = self.scale;
        if (x, x) == (y, z) {
            return self.scale;
        }
        [vec3(1, 0, 0), vec3(0, 1, 0), vec3(0, 0, 1)].map(|axis| {
            let along = turn.rotate(axis).f32();
            let scaled = std::array::from_fn(|axis| along[axis] * self.scale[axis]);
            glam::Vec3::from_array(scaled).length()
        })
    }
}

impl TestGame {
    /// The model an entity shows in a picture of `page`, or `None` when it shows none.
    pub(super) fn shown_model(
        &self,
        page: &PublicationPage,
        dressings: &ModelDressings,
        entity: Entity,
        alpha: f32,
    ) -> Option<ShownAs> {
        if self.authority.state.tree.is_disabled(entity) {
            return None;
        }
        let handle = self.runtime.handle(entity.stable())?;
        let model = page.component::<Stored<Model>>(handle)?.0;
        page.component::<Stored<Transform3d>>(handle)?;
        let stood = self.stood(page, dressings, entity, alpha);
        Some(ShownAs {
            handle,
            model,
            pose: stood.pose,
            scale: stood.scale,
            hidden: stood.hidden,
        })
    }

    /// An entity with a parent goes where its parent is shown, and is hidden with it.
    fn stood(
        &self,
        page: &PublicationPage,
        dressings: &ModelDressings,
        entity: Entity,
        alpha: f32,
    ) -> Stood {
        let state = &self.authority.state;
        let handle = self.runtime.handle(entity.stable());
        let at = handle.and_then(|handle| page.component::<Stored<Transform3d>>(handle));
        let previous =
            handle.and_then(|handle| page.previous_component::<Stored<Transform3d>>(handle));
        let cut = state.cuts.contains(&entity);
        let at = at.map_or(Transform3d::ORIGIN, |at| at.0);
        let mut pose = Pose3d::sample(at, previous.map(|at| at.0), alpha, cut, false);
        #[cfg(feature = "multiplayer")]
        if let Some(predicted) = self.screen.prediction.pose3d(entity) {
            pose = predicted;
        }
        let dressing = dressings.get(entity).copied().unwrap_or_default();
        let (mut hidden, mut within, mut stretch) = (false, 1.0, [1.0; 3]);
        if let Some(parent) = state.tree.parent(entity) {
            let parent = self.stood(page, dressings, parent, alpha);
            let [x, y, z] = std::array::from_fn(|axis| pose.position[axis] * parent.scale[axis]);
            let away = parent.pose.rotation.rotate(vec3(x, y, z)).f32();
            pose.position = std::array::from_fn(|axis| parent.pose.position[axis] + away[axis]);
            stretch = parent.stretch(dressing.rotated(pose.rotation));
            pose.rotation = parent.pose.rotation * pose.rotation;
            within = parent.pose.scale;
            hidden = parent.hidden;
        }
        let (mut pose, own) = dressing.place(pose);
        pose.scale *= within;
        let scale = std::array::from_fn(|axis| own[axis] * stretch[axis]);
        Stood {
            pose,
            scale,
            hidden: hidden || dressing.hides(),
        }
    }

    /// Where the world has an entity, its parents' places included.
    #[cfg(feature = "play")]
    pub(super) fn world_place(
        &self,
        page: &PublicationPage,
        entity: Entity,
        own: Transform3d,
    ) -> Transform3d {
        let tree = &self.authority.state.tree;
        if tree.parent(entity).is_none() {
            return own;
        }
        tree.world(entity, |entity| {
            let handle = self.runtime.handle(entity.stable())?;
            Some(page.component::<Stored<Transform3d>>(handle)?.0)
        })
    }
}

impl super::TestScreen<'_> {
    /// Read how an entity's model looks in the last picture: what the frame functions dressed it
    /// with, over the entity's own material and scale. `None` when it shows no model.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn hot(all: Query<Entity, With<Model>>, mut shown: Shown<Model>) {
    ///     for entity in &all { shown.of(entity).material(Color::RED); }
    /// }
    /// let mut game = Game::new("Forge")
    ///     .scene(|scene: &mut Scene| {
    ///         scene.camera(Camera3d::default());
    ///         scene.each_frame(hot);
    ///     })
    ///     .test()
    ///     .unwrap();
    /// let anvil = game.spawn((Transform3d::ORIGIN, Model::cuboid(1, 1, 1))).unwrap();
    /// game.step().unwrap();
    /// game.screen().picture(true).unwrap();
    /// let look = game.screen().model_look(anvil).unwrap();
    /// assert_eq!(look.material, Material::matte(Color::RED));
    /// ```
    pub fn model_look(&self, entity: Entity) -> Option<crate::ModelLook> {
        let model = self.0.get::<Model>(entity).ok()?;
        let at = self.0.get::<Transform3d>(entity).ok()?;
        let looks = self.0.screen.looks.borrow();
        let mut look = looks.models.look(entity, model, at);
        if let (Some(page), Some(alpha)) = (self.0.runtime.latest(), self.0.screen.drawn_alpha)
            && let Some(shown) = self.0.shown_model(&page, &looks.models, entity, alpha)
        {
            look.scale = shown.scale;
        }
        Some(look)
    }

    /// Read where an entity's model was drawn in the last picture, after prediction and anything
    /// a frame function added. `None` before a picture is drawn, or when the model is hidden.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Orchard")
    ///     .scene(|scene: &mut Scene| scene.camera(Camera3d::default()))
    ///     .test()
    ///     .unwrap();
    /// let apple = game.spawn((Transform3d::at(2, 3, 0), Model::sphere(0.1))).unwrap();
    /// game.step().unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().model_pose(apple).unwrap().position, [2.0, 3.0, 0.0]);
    /// ```
    pub fn model_pose(&self, entity: Entity) -> Option<Pose3d> {
        let page = self.0.runtime.latest()?;
        let looks = self.0.screen.looks.borrow();
        let alpha = self.0.screen.drawn_alpha?;
        let shown = self.0.shown_model(&page, &looks.models, entity, alpha)?;
        (!shown.hidden).then_some(shown.pose)
    }

    /// Read the running 3D camera as the last picture left it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Orchard")
    ///     .scene(|scene: &mut Scene| {
    ///         scene.camera(Camera3d::looking_at([0.0, 2.0, 6.0], [0.0, 0.0, 0.0]));
    ///     })
    ///     .test()
    ///     .unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().camera3d().eye(), [0.0, 2.0, 6.0]);
    /// ```
    pub fn camera3d(&self) -> crate::Camera3d {
        self.0.screen.value().unwrap_or_default()
    }
}
