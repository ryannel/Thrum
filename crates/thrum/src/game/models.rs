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
            played: self.played_pose(page.id().tick, dressings, entity, &model, alpha),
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
        let parent = state.tree.parent(entity);
        let handle = self.runtime.handle(entity.stable());
        let at = handle.and_then(|handle| page.component::<Stored<Transform3d>>(handle));
        // The last place of a thing just attached or let go is on another parent.
        let previous = handle
            .filter(|_| state.tree_before().parent(entity) == parent)
            .and_then(|handle| page.previous_component::<Stored<Transform3d>>(handle));
        let cut = state.cuts.contains(&entity);
        let at = at.map_or(Transform3d::ORIGIN, |at| at.0);
        let mut pose = Pose3d::sample(at, previous.map(|at| at.0), alpha, cut, false);
        #[cfg(feature = "multiplayer")]
        if let Some(predicted) = self.screen.prediction.pose3d(entity) {
            pose = predicted;
        }
        let mut hidden = false;
        if let Some(parent) = parent {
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
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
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

#[cfg(test)]
mod tests {
    use crate::{TestGame, prelude::*};

    #[derive(Component)]
    struct Hull;

    #[derive(Settings)]
    struct Dress {
        #[toggle(default = false)]
        hide: bool,
        #[slider(0.0..=9.0, default = 0.0)]
        lift: f32,
    }

    fn drive(mut hulls: Query<'_, &mut Transform3d, With<Hull>>) {
        for hull in &mut hulls {
            hull.position.x += num(1.0);
        }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the SDK lends frame parameters by value"
    )]
    fn dress(
        hulls: Query<'_, Entity, With<Hull>>,
        dress: Screen<'_, Dress>,
        mut shown: Shown<'_, Model>,
    ) {
        for hull in &hulls {
            let mut hull = shown.of(hull);
            hull.offset([0.0, dress.lift, 0.0]);
            if dress.hide {
                hull.hide();
            }
        }
    }

    /// A tank that goes one metre a tick, facing `-x` at twice its size, and a loose turret.
    fn yard() -> Result<(TestGame, Entity, Entity)> {
        let mut game = Game::new("Yard")
            .tick_rate(10)
            .component::<Hull>()
            .local_settings::<Dress>()
            .scene(|scene: &mut Scene| {
                scene.camera(Camera3d::default());
                scene.rules(drive);
                scene.each_frame(dress);
            })
            .test()?;
        let facing = Transform3d::at(10, 0, 0)
            .turned_y(Angle::degrees(90))
            .scaled(2);
        let hull = game.spawn((facing, Model::cuboid(2, 1, 4), Hull))?;
        let turret = game.spawn((Transform3d::at(1, 5, 0), Model::cuboid(1, 1, 1)))?;
        Ok((game, hull, turret))
    }

    /// Step one tick and draw a picture `alpha` of the way to it.
    fn picture(game: &mut TestGame, alpha: f64) -> Result {
        game.step()?;
        game.screen().advance(seconds(alpha / 10.0))
    }

    fn close(at: [f32; 3], wanted: [f32; 3]) -> bool {
        at.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.001)
    }

    #[test]
    fn a_part_is_drawn_on_its_parent() -> Result {
        let (mut game, hull, turret) = yard()?;
        game.run(move |mut entities: Entities<'_>| {
            let mount = Transform3d::at(0, 1, -1);
            entities.attach(turret).to(hull).keep_local(mount);
        })?;
        picture(&mut game, 1.0)?;
        let world = game.run(move |family: Family<'_>| family.world3d(turret))?;
        let shown = game.screen().model_pose(turret).expect("a turret");
        assert_eq!(world.position, vec3(9, 2, 0));
        assert!(close(shown.position, world.position.f32()), "{shown:?}");
        assert!((shown.scale - 2.0).abs() < 0.001, "{shown:?}");

        // Between two ticks, and as a frame function dresses the parent.
        picture(&mut game, 0.5)?;
        let at = |game: &mut TestGame| game.screen().model_pose(turret).map(|pose| pose.position);
        let shown = at(&mut game).expect("a turret");
        assert!(close(shown, [9.5, 2.0, 0.0]), "{shown:?}");
        game.screen().edit_setting("dress.lift", 3.0)?;
        picture(&mut game, 1.0)?;
        let shown = at(&mut game).expect("a turret");
        assert!(close(shown, [11.0, 5.0, 0.0]), "{shown:?}");
        game.screen().edit_setting("dress.hide", true)?;
        picture(&mut game, 1.0)?;
        assert_eq!(at(&mut game), None);
        Ok(())
    }

    #[test]
    fn a_part_taken_up_does_not_flash_elsewhere() -> Result {
        let (mut game, hull, turret) = yard()?;
        game.step()?;
        game.run(move |mut entities: Entities<'_>| {
            entities.attach(turret).to(hull).keep_world();
        })?;
        for alpha in [0.0, 0.5] {
            game.screen().advance(seconds(alpha / 10.0))?;
            let [x, y, z] = game.screen().model_pose(turret).expect("a turret").position;
            // It goes with the tank, which moves a metre in the tick.
            assert!((-0.001..=1.001).contains(&x), "{x} at {alpha}");
            assert!(close([1.0, y, z], [1.0, 5.0, 0.0]), "{y} {z} at {alpha}");
        }
        Ok(())
    }
}
