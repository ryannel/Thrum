//! A small level for `thrum playtest --explore`, whose settings each plant one fault in it.

extern crate thrum_engine as thrum;

use thrum::{Playtest, prelude::*};

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
mod rules {
    use std::sync::atomic::{AtomicU32, Ordering};

    use thrum::prelude::*;

    #[derive(Actions)]
    pub(super) struct Legs {
        #[bind(Keys::WASD)]
        pub(super) walk: Stick,
        #[bind(Key::Space)]
        pub(super) jump: Button,
        /// Back to the start, which is no way out of anywhere.
        #[bind(Key::R)]
        pub(super) again: Button,
    }

    /// The cellar as it should be, and what may be wrong with it.
    #[expect(
        clippy::struct_excessive_bools,
        reason = "each toggle plants one fault"
    )]
    #[derive(Settings)]
    pub(super) struct Cellar {
        /// A piece of the floor is missing.
        #[toggle]
        pub(super) hole: bool,
        /// The ledge with the lamp is one step higher than anybody jumps.
        #[toggle]
        pub(super) high: bool,
        /// The pantry's door shuts behind whoever goes in.
        #[toggle]
        pub(super) lock: bool,
        /// A rule panics once in three thousand ticks.
        #[toggle]
        pub(super) slip: bool,
        /// A rule never comes to an end in the pantry.
        #[toggle]
        pub(super) hang: bool,
        /// A rule ends the program in the pantry.
        #[toggle]
        pub(super) crash: bool,
        /// A rule keeps count outside the world.
        #[toggle]
        pub(super) leak: bool,
        /// A rule throws the cook out of the pantry and out of the world.
        #[toggle]
        pub(super) fling: bool,
        /// The screen looks up a word it does not have once the lamp is found.
        #[toggle]
        pub(super) crack: bool,
        /// The screen never finishes a picture once the lamp is found.
        #[toggle]
        pub(super) stall: bool,
        /// The cellar cannot be built in one world of three.
        #[toggle]
        pub(super) brittle: bool,
        /// Three columns were added to the left of the cellar, and one to the right.
        #[toggle]
        pub(super) wide: bool,
    }

    #[derive(Component, Default)]
    pub(super) struct Cook {
        fall: Num,
        stands: bool,
    }

    #[derive(Component)]
    pub(super) struct Lamp;

    /// How far the cook is.
    #[derive(Resource, Default)]
    pub(super) struct Supper {
        pub(super) lamps: u32,
        shut: bool,
    }

    #[derive(Phase, Default)]
    pub(super) enum Evening {
        #[default]
        Hungry,
        Fed,
    }

    const STONE: Layer = Layer::new("stone");

    /// The attic over it, in space.
    #[derive(Scene, Default)]
    pub(super) struct Attic;

    pub(super) fn attic(scene: &mut Scene<Attic>) {
        scene.resource(Supper::default());
        scene.on_enter(raise);
        scene.players().spawn(climber).control(climb);
        scene.rules(find);
    }

    fn climber() -> impl Spawn {
        let body = Collider3d::capsule(0.3, 1.6).standing();
        (Cook::default(), Transform3d::at(0, 0, 4), body)
    }

    fn raise(cellar: Res<'_, Cellar>, mut level: LevelMut3d<'_>, mut entities: Entities<'_>) {
        let mut block = |size: [f32; 3], at: [f32; 3]| {
            let [width, height, depth] = size.map(num);
            let block = Model::cuboid(width, height, depth).standing();
            let [x, y, z] = at.map(num);
            level.add(block, vec3(x, y, z), STONE);
        };
        // The boards, with walls all round, of which one may be missing.
        block([12.0, 1.0, 12.0], [0.0, -1.0, 0.0]);
        for (at, across) in [([0.0, 0.0, -6.0], 12.0), ([0.0, 0.0, 6.0], 12.0)] {
            block([across, 6.0, 0.4], at);
        }
        block([0.4, 6.0, 12.0], [-6.0, 0.0, 0.0]);
        if !cellar.hole {
            block([0.4, 6.0, 12.0], [6.0, 0.0, 0.0]);
        }
        // A trunk to hop on, and from there to the shelf.
        block([1.6, 1.0, 1.6], [2.0, 0.0, 0.0]);
        let shelf = if cellar.high { 3.4 } else { 2.0 };
        block([3.0, shelf, 2.0], [2.0, 0.0, -3.0]);
        entities.spawn((Transform3d::at(2, num(shelf) + num(0.8), -3), Lamp));
    }

    fn climb(
        cook: &mut Cook,
        at: &mut Transform3d,
        body: &Collider3d,
        legs: &Legs,
        level: Level3d<'_>,
        tick: Tick,
    ) {
        cook.fall -= Num::from(25) * tick.dt();
        if legs.jump.pressed && cook.stands {
            cook.fall = num(8.5);
        }
        let step = vec3(legs.walk.x * 5, cook.fall, -legs.walk.y * 5) * tick.dt();
        let moved = level.move_shape(at.position, body, step).on(STONE);
        at.follow(&moved);
        cook.stands = moved.on_floor();
        cook.fall = moved.slide(vec3(0, cook.fall, 0)).y;
    }

    fn find(
        cooks: Query<'_, &Transform3d, With<Cook>>,
        lamps: Query<'_, (Entity, &Transform3d), With<Lamp>>,
        mut entities: Entities<'_>,
        mut supper: ResMut<'_, Supper>,
    ) {
        for (lamp, at) in &lamps {
            let near = cooks
                .iter()
                .any(|cook| cook.position.distance(at.position) < 1);
            if near && entities.despawn(lamp) {
                supper.lamps += 1;
            }
        }
    }

    /// The porch before both, where nobody walks and the screen has the only thing to do.
    #[derive(Scene, Default)]
    pub(super) struct Porch;

    #[derive(Command)]
    pub(super) struct Ring;

    pub(super) fn porch(scene: &mut Scene<Porch>) {
        scene.resource(Supper::default());
        scene.rules(answer);
        scene.each_frame(super::doorbell);
    }

    fn answer(mut rings: Commands<'_, Ring>, mut supper: ResMut<'_, Supper>) {
        for _ring in rings.read() {
            supper.lamps += 1;
        }
    }

    pub(super) fn cellar(scene: &mut Scene) {
        scene.resource(Supper::default());
        scene.phases(Evening::Hungry);
        scene.phase(Evening::Fed);
        scene.on_enter(build);
        scene.players().spawn(cook).control(walk);
        scene.rules((light, shut, slip, stray, eat));
        scene.each_frame(super::sign);
    }

    fn cook() -> impl Spawn {
        (
            Cook::default(),
            Transform2d::at(6, 1.5),
            Collider2d::rect(0.8, 0.9),
        )
    }

    fn build(
        cellar: Res<'_, Cellar>,
        mut level: LevelMut2d<'_>,
        mut entities: Entities<'_>,
        mut random: Random,
    ) {
        assert!(!(cellar.brittle && random.chance(num(0.33))), "no cellar");
        let mut block = |left: f32, low: f32, right: f32, high: f32| {
            let [left, low, right, high] = [left, low, right, high].map(num);
            level.add_rect(Rect::new(vec2(left, low), vec2(right, high)), STONE);
        };
        // The floor from the pantry on the left to the table on the right, and both walls.
        if cellar.hole {
            block(-1.0, 0.0, 13.0, 1.0);
            block(15.0, 0.0, 25.0, 1.0);
        } else {
            block(-1.0, 0.0, 25.0, 1.0);
        }
        if cellar.wide {
            block(-4.0, 0.0, -1.0, 9.0);
            block(25.0, 0.0, 26.0, 9.0);
        }
        block(-1.0, 1.0, 0.0, 9.0);
        block(24.0, 1.0, 25.0, 9.0);
        // The pantry, whose door is under its wall.
        block(0.0, 2.6, 4.0, 3.6);
        block(3.0, 3.6, 4.0, 9.0);
        // Up to the lamp: a jump is a little over two high.
        let top = if cellar.high { 4.0 } else { 3.0 };
        block(17.0, top - 0.5, 20.0, top);
        entities.spawn((Transform2d::at(18.5, num(top) + num(0.5)), Lamp));
    }

    fn walk(
        cook: &mut Cook,
        at: &mut Transform2d,
        body: &Collider2d,
        legs: &Legs,
        level: Level2d<'_>,
        tick: Tick,
    ) {
        if legs.again.pressed {
            at.teleport(vec2(6, num(1.5)));
        }
        cook.fall -= Num::from(30) * tick.dt();
        if legs.jump.pressed && cook.stands {
            cook.fall = num(11.5);
        }
        let step = vec2(legs.walk.x * 7, cook.fall) * tick.dt();
        let moved = level.move_shape(at.position, body, step).on(STONE);
        at.follow(&moved);
        cook.stands = moved.on_floor();
        cook.fall = moved.slide(vec2(0, cook.fall)).y;
    }

    fn light(
        cooks: Query<'_, &Transform2d, With<Cook>>,
        lamps: Query<'_, (Entity, &Transform2d), With<Lamp>>,
        mut entities: Entities<'_>,
        mut supper: ResMut<'_, Supper>,
    ) {
        for (lamp, at) in &lamps {
            let near = cooks
                .iter()
                .any(|cook| cook.position.distance(at.position) < 1);
            if near && entities.despawn(lamp) {
                supper.lamps += 1;
            }
        }
    }

    fn shut(
        cellar: Res<'_, Cellar>,
        cooks: Query<'_, &Transform2d, With<Cook>>,
        mut level: LevelMut2d<'_>,
        mut supper: ResMut<'_, Supper>,
        mut random: Random,
    ) {
        let inside = cooks.iter().any(|cook| cook.position.x < 2);
        if inside && cellar.lock && !supper.shut {
            supper.shut = true;
            level.add_rect(Rect::new(vec2(3, 1), vec2(num(3.5), num(2.6))), STONE);
        }
        #[expect(
            clippy::infinite_loop,
            reason = "a rule that hangs is what a search must get past"
        )]
        if inside && cellar.hang && random.chance(num(0.004)) {
            loop {
                std::hint::spin_loop();
            }
        }
        if inside && cellar.crash {
            std::process::abort();
        }
    }

    fn stray(cellar: Res<'_, Cellar>, mut cooks: Query<'_, (&mut Cook, &mut Transform2d)>) {
        static TICKS: AtomicU32 = AtomicU32::new(0);
        for (cook, at) in &mut cooks {
            if cellar.leak && TICKS.fetch_add(1, Ordering::Relaxed).is_multiple_of(97) {
                cook.fall += 1;
            }
            if cellar.fling && at.position.x < 2 {
                at.teleport(vec2(3_000_000, 0));
            }
        }
    }

    fn slip(cellar: Res<'_, Cellar>, mut random: Random) {
        assert!(
            !(cellar.slip && random.chance(num(0.0003))),
            "slipped on a pea"
        );
    }

    fn eat(
        cooks: Query<'_, &Transform2d, With<Cook>>,
        supper: Res<'_, Supper>,
        mut phase: PhaseMut<'_, Evening>,
    ) {
        if supper.lamps > 0 && cooks.iter().any(|cook| cook.position.x > 23) {
            phase.go_to(Evening::Fed);
        }
    }
}

/// A frame function, because what a screen shows is no rule.
fn doorbell(mut ui: Ui<'_>, mut outbox: Outbox<'_>) {
    ui.right(|ui| {
        if ui.button("Ring").clicked() {
            let _delivery = outbox.send(rules::Ring);
        }
    });
}

/// What the cook has found, as the screen tells it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are passed by value"
)]
fn sign(cellar: Res<'_, rules::Cellar>, supper: Res<'_, rules::Supper>, mut ui: Ui<'_>) {
    let lamps = usize::try_from(supper.lamps).unwrap_or(usize::MAX);
    #[expect(
        clippy::infinite_loop,
        reason = "a screen that hangs is what a search must get past"
    )]
    if cellar.stall && lamps > 0 {
        loop {
            std::hint::spin_loop();
        }
    }
    let words = ["Dark"];
    let word = if cellar.crack { words[lamps] } else { "" };
    ui.right(|ui| ui.text(word));
}

/// Where a search of the porch starts, and what is an end there.
fn porch(test: &mut Playtest) {
    test.scene(rules::Porch);
    test.goal("somebody came", |game| {
        Ok(game.resource::<rules::Supper>()?.lamps > 0)
    });
}

/// Where a search of the attic starts, and what is an end there.
fn attic(test: &mut Playtest) {
    test.scene(rules::Attic);
    test.goal("found the lamp", |game| {
        Ok(game.resource::<rules::Supper>()?.lamps > 0)
    });
}

fn game() -> Game {
    Game::new("Cellar")
        // The macro reads a game's own source folder, which this file is not in.
        .add(thrum::RulesModule::declared(
            module_path!(),
            "crate::rules",
            Some("cellar"),
            None,
            (None, None, "it", None),
        ))
        .settings::<rules::Cellar>()
        .scene(rules::cellar)
        .scene(rules::attic)
        .playtest(attic)
        .scene(rules::porch)
        .playtest(porch)
}

fn main() -> std::process::ExitCode {
    game().__playtest_worker(game)
}
