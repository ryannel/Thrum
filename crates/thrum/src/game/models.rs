//! What one picture shows of each entity's model, for the host's rows and for a test's readings.
use crate::{
    Entity, Model, Pose3d, Spot3d, TestGame, Transform3d,
    frame::{held::Shrink, model::PlayedPose, standing::Showing},
};
use thrum_core::Handle;

/// One entity's model in one picture, prediction and this screen's dressing included.
pub(super) struct ShownAs {
    pub(super) handle: Handle,
    pub(super) model: Model,
    pub(super) pose: Pose3d,
    /// The scale on each of the model's own axes, the entity's own scale included.
    pub(super) scale: [f32; 3],
    pub(super) hidden: bool,
    /// How a model in the player's hand is drawn from that pose.
    pub(super) held: Option<Shrink>,
    /// The clips an asset's model shows, or `None` at rest.
    pub(super) played: Option<PlayedPose>,
}

impl TestGame {
    /// The model an entity shows in a picture, or `None` when it shows none.
    pub(super) fn shown_model(&self, showing: Showing<'_>, entity: Entity) -> Option<ShownAs> {
        if self.authority.state.tree.is_disabled(entity) {
            return None;
        }
        let handle = self.runtime.handle(entity.stable())?;
        let model = showing.standing.read::<Model>(handle)?;
        let stood = showing.shown::<Transform3d>(handle, entity)?;
        Some(ShownAs {
            handle,
            played: self.played_pose(showing, entity, &model),
            model,
            pose: stood.pose,
            scale: stood.scale,
            hidden: stood.hidden,
            held: showing.shrink(stood.held),
        })
    }

    /// What an entity's model plays in a picture: the screen's clip, or the world's.
    fn played_pose(
        &self,
        showing: Showing<'_>,
        entity: Entity,
        model: &Model,
    ) -> Option<PlayedPose> {
        let screened = showing
            .looks
            .and_then(|looks| looks.models.get(entity)?.pose(self.screen.seconds));
        screened.or_else(|| {
            let tick = self.authority.state.tick_number(showing.standing.tick());
            let rate = self.authority.program.rate();
            let played = model.played?;
            Some(played.pose(tick, showing.alpha, rate))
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
        let page = self.0.runtime.latest()?;
        let alpha = self.0.screen.drawn_alpha.unwrap_or(1.0);
        let showing = self.0.standing(&page).showing(alpha, Some(&looks));
        let played = self.0.played_pose(showing, entity, &model);
        let mut look = looks.models.look(entity, model.material, at, played);
        if let Some(shown) = self.0.shown_model(showing, entity) {
            look.scale = shown.scale;
            look.hidden = shown.hidden;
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
        let showing = self.0.standing(&page).showing(alpha, Some(&looks));
        let shown = self.0.shown_model(showing, entity)?;
        (!shown.hidden).then_some(shown.pose)
    }

    /// Read where the last picture had a spot, or `None` for one on an entity that never stood in
    /// 3D or is long gone.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Range")
    ///     .scene(|scene: &mut Scene| scene.camera(Camera3d::default()))
    ///     .test()
    ///     .unwrap();
    /// let gun = game.spawn((Transform3d::at(2, 1, 0), Model::cuboid(0.1, 0.1, 0.6))).unwrap();
    /// game.step().unwrap();
    /// game.screen().picture(true).unwrap();
    /// let muzzle = Spot3d::on(gun, [0.0, 0.0, -0.5]);
    /// assert_eq!(game.screen().spot(muzzle), Some([2.0, 1.0, -0.5]));
    /// ```
    pub fn spot(&self, spot: impl Into<Spot3d>) -> Option<[f32; 3]> {
        let page = self.0.runtime.latest()?;
        let looks = self.0.screen.looks.borrow();
        let alpha = self.0.screen.drawn_alpha?;
        let showing = self.0.standing(&page).showing(alpha, Some(&looks));
        let spotted = showing.spot(spot.into(), self.0.frames_events.as_ref())?;
        Some(spotted.at)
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

    /// Read the lens the last picture was seen through, with the flashes in it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Alley")
    ///     .scene(|scene: &mut Scene| {
    ///         scene.camera(Camera3d::looking_at([0.0, 2.0, 6.0], [0.0, 0.0, 0.0]));
    ///         scene.lens(Lens::clean().exposure(1.0));
    ///         scene.each_frame(|mut lens: Screen<Lens>| lens.flash(2.0, seconds(0.0)));
    ///     })
    ///     .test()
    ///     .unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().lens().stops(), 3.0);
    /// ```
    pub fn lens(&self) -> crate::Lens {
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

    #[derive(Resource, Default)]
    struct Doomed(Option<Entity>);

    fn burst(mut doomed: ResMut<'_, Doomed>, mut entities: Entities<'_>) {
        if let Some(entity) = doomed.0.take() {
            entities.despawn(entity);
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
                scene.resource(Doomed::default());
                scene.rules((drive, burst));
                scene.each_frame(dress);
                scene.each_frame(|_: Events<'_, CharacterSpawned>| ());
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

    #[test]
    fn a_spot_is_a_point_of_the_model_as_it_is_shown_and_stays_where_a_gone_one_stood() -> Result {
        let (mut game, hull, turret) = yard()?;
        game.run(move |mut entities: Entities<'_>| {
            let mount = Transform3d::at(0, 1, -1);
            entities.attach(turret).to(hull).keep_local(mount);
        })?;
        game.screen().edit_setting("dress.lift", 3.0)?;
        picture(&mut game, 1.0)?;
        let at =
            |game: &mut TestGame, entity| game.screen().spot(Spot3d::on(entity, [0.5, 0.0, -1.0]));
        // The tank faces -x at twice its size, so its own right is -z.
        let spot = at(&mut game, hull).expect("a hull");
        assert!(close(spot, [9.0, 3.0, -1.0]), "{spot:?}");
        game.set_resource(Doomed(Some(hull)))?;
        // The drive rule moves it first, and nothing dresses what is gone.
        picture(&mut game, 1.0)?;
        let gone = at(&mut game, hull).expect("where it stood");
        assert!(close(gone, [10.0, 0.0, -1.0]), "{gone:?}");
        let part = at(&mut game, turret).expect("where its part stood");
        assert!(close(part, [8.0, 2.0, -1.0]), "{part:?}");
        game.step_for(seconds(1.1))?;
        assert_eq!(at(&mut game, hull), None, "no event can name it now");
        Ok(())
    }
}
