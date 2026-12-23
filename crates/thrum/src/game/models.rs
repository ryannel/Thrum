//! What one picture shows of each entity's model, for the host's rows and for a test's readings.
use crate::{
    Entity, Model, Pose3d, TestGame, Transform3d,
    data::Stored,
    frame::model::{ModelDressings, PlayedPose},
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
    /// The clips an asset's model shows, or `None` at rest.
    pub(super) played: Option<PlayedPose>,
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
        let state = &self.authority.state;
        if state.tree.is_disabled(entity) {
            return None;
        }
        let handle = self.runtime.handle(entity.stable())?;
        let model = page.component::<Stored<Model>>(handle)?.0;
        let at = page.component::<Stored<Transform3d>>(handle)?.0;
        let previous = page
            .previous_component::<Stored<Transform3d>>(handle)
            .map(|at| at.0);
        let cut = state.cuts.contains(&entity);
        let pose = || Pose3d::sample(at, previous, alpha, cut, false);
        #[cfg(feature = "multiplayer")]
        let pose = self.screen.prediction.pose3d(entity).unwrap_or_else(pose);
        #[cfg(not(feature = "multiplayer"))]
        let pose = pose();
        let dressing = dressings.get(entity).copied().unwrap_or_default();
        let (pose, scale) = dressing.place(pose);
        Some(ShownAs {
            handle,
            model,
            pose,
            scale,
            hidden: dressing.hides(),
            played: self.played_pose(page.id().tick, dressings, entity, &model, alpha),
        })
    }

    /// What an entity's model plays in a picture of `tick`: the screen's clip, or the world's.
    fn played_pose(
        &self,
        tick: u64,
        dressings: &ModelDressings,
        entity: Entity,
        model: &Model,
        alpha: f32,
    ) -> Option<PlayedPose> {
        let screened = dressings
            .get(entity)
            .and_then(|dressing| dressing.pose(self.screen.seconds));
        screened.or_else(|| {
            let tick = self.authority.state.tick_number(tick);
            let rate = self.authority.program.rate();
            model.played.map(|played| played.pose(tick, alpha, rate))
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
        let tick = self.0.runtime.latest()?.id().tick;
        let alpha = self.0.screen.drawn_alpha.unwrap_or(1.0);
        let played = self
            .0
            .played_pose(tick, &looks.models, entity, &model, alpha);
        Some(looks.models.look(entity, model, at, played))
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
