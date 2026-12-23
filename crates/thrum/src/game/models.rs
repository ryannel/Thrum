//! What one picture shows of each entity's model, for the host's rows and for a test's readings.
use crate::{
    Entity, Model, Pose3d, TestGame, Transform3d, data::Stored, frame::model::ModelDressings,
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
        let mut hidden = false;
        if let Some(parent) = state.tree.parent(entity) {
            let parent = self.stood(page, dressings, parent, alpha);
            let [x, y, z] = std::array::from_fn(|axis| pose.position[axis] * parent.scale[axis]);
            let away = parent.pose.rotation.rotate(crate::vec3(x, y, z)).f32();
            pose.position = std::array::from_fn(|axis| parent.pose.position[axis] + away[axis]);
            pose.rotation = parent.pose.rotation * pose.rotation;
            pose.scale *= parent.pose.scale;
            hidden = parent.hidden;
        }
        let dressing = dressings.get(entity).copied().unwrap_or_default();
        let (pose, scale) = dressing.place(pose);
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
        Some(self.0.screen.looks.borrow().models.look(entity, model, at))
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
