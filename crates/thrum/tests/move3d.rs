//! A character that walks, climbs, falls, jumps and is stopped, on the public calls alone.

use thrum::{Surface, TestGame, prelude::*};

const GROUND: Layer = Layer::new("ground");
const WALLS: Layer = Layer::new("walls");

fn person() -> Collider3d {
    Collider3d::capsule(0.35, 1.8).standing()
}

/// A yard with flat ground at zero and whatever `build` adds.
fn yard(build: impl Fn(&mut LevelMut3d<'_>) + Copy + Send + Sync + 'static) -> Result<TestGame> {
    Game::new("Yard")
        .scene(move |scene: &mut Scene| {
            scene.ground(Ground::flat().on(GROUND));
            scene.on_enter(move |mut level: LevelMut3d<'_>| build(&mut level));
        })
        .test()
}

/// Walk for a second at 60 ticks, as a game's rule does, and return every place on the way.
fn walk(level: Level3d<'_>, from: Vec3, velocity: Vec3) -> Vec<(Vec3, bool)> {
    let (mut at, mut fall) = (from, num(0.0));
    (0..60)
        .map(|_| {
            fall -= num(20.0) / 60;
            let step = (velocity + Vec3::UP * fall) / 60;
            let moved = level.move_shape(at, &person(), step).on((GROUND, WALLS));
            if moved.on_floor() {
                fall = num(0.0);
            }
            at = moved.position;
            (at, moved.on_floor())
        })
        .collect()
}

#[test]
fn a_walk_rests_on_the_ground_climbs_a_stair_and_stays_down_on_it() -> Result {
    let game = yard(|level| {
        for tread in 0..4 {
            let height = num(0.3) * (tread + 1);
            let at = vec3(num(1.2) + num(0.4) * tread + 2, height / 2, 0);
            level.add_box(at, vec3(4, height, 4), GROUND);
        }
    })?;
    let up = walk(game.level3d(), Vec3::ZERO, vec3(4, 0, 0));
    assert!(up.iter().all(|&(_, floor)| floor), "{up:?}");
    // The foot rests at the height the ground was given, within the width of the contact.
    assert!(up[5].0.y.abs() < 0.001, "{:?}", up[5]);
    let top = up[59].0;
    assert!((top.y - 1.2).abs() < 0.01 && top.x > 3.8, "{top:?}");
    let down = walk(game.level3d(), top, vec3(-4, 0, 0));
    assert!(down.iter().all(|&(_, floor)| floor), "{down:?}");
    assert!(down[59].0.y.abs() < 0.001, "{:?}", down[59]);
    Ok(())
}

#[test]
fn a_gentle_slope_holds_and_a_steep_one_is_a_wall() -> Result {
    let game = yard(|level| {
        for (degrees, z) in [(30, 0), (60, 10)] {
            let slope = Angle::degrees(degrees);
            let along = vec3(slope.cos(), slope.sin(), 0);
            // Its upper face passes through x = 4 at the ground.
            let middle = vec3(4, 0, z) + along * 8 - vec3(-slope.sin(), slope.cos(), 0) / 2;
            let pose = Transform3d::from(middle).facing(along);
            level.add(Model::cuboid(4, 1, 20), pose, GROUND);
        }
    })?;
    let level = game.level3d();
    let climb = walk(level, vec3(2, 0, 0), vec3(4, 0, 0));
    assert!(climb.iter().all(|&(_, floor)| floor));
    let top = climb[59].0;
    assert!(top.y > 0.5, "{top:?}");
    // A second standing on 30 degrees moves nowhere.
    let still = walk(level, top, Vec3::ZERO);
    assert!(still[59].0.distance(top) < 0.01, "{top:?} {:?}", still[59]);
    // 60 degrees is a wall: its foot is as far as it goes.
    let steep = walk(level, vec3(2, 0, 10), vec3(4, 0, 0));
    assert!(steep[59].0.y < 0.05, "{:?}", steep[59]);
    let hit = level
        .move_shape(steep[59].0, &person(), vec3(0.5, 0, 0))
        .on(GROUND);
    assert_eq!(hit.wall().map(|wall| wall.surface), Some(Surface::Wall));
    Ok(())
}

#[test]
fn a_wall_stops_the_way_in_and_leaves_the_way_along() -> Result {
    let game = yard(|level| {
        // Blocks laid side by side, whose joins must not catch, and a corner at the end.
        for block in 0..6 {
            level.add_box(vec3(2, 1, block), vec3(1, 2, 1), WALLS);
        }
        level.add_box(vec3(0, 1, 6), vec3(6, 2, 1), WALLS);
    })?;
    let level = game.level3d();
    let path = walk(level, vec3(1, 0, 0), vec3(3, 0, 3));
    for (tick, &(at, _)) in path.iter().enumerate() {
        assert!(at.x < 1.151, "through the wall at {at:?}");
        // Along the wall it keeps the speed it has that way, and no join holds it back.
        let due = num(0.05) * (i32::try_from(tick).unwrap() + 1);
        assert!(
            at.z > due - num(0.001) && at.z < due + num(0.03),
            "tick {tick}: {at:?}"
        );
    }
    let corner = walk(level, vec3(1, 0, 4), vec3(6, 0, 6))[59].0;
    assert!(corner.distance(vec3(1.14, 0, 5.14)) < 0.02, "{corner:?}");

    let moved = level
        .move_shape(vec3(1, 0, 3), &person(), vec3(1, 0, 0))
        .on(WALLS);
    let wall = moved.wall().unwrap();
    assert!(moved.blocked() && !moved.on_floor() && !moved.on_ceiling());
    assert_eq!((wall.entity, wall.normal), (None, vec3(-1, 0, 0)));
    assert_eq!(moved.slide(vec3(5, 0, 2)), vec3(0, 0, 2));
    assert_eq!(moved.slide(vec3(-5, 0, 2)), vec3(-5, 0, 2));
    Ok(())
}

#[test]
fn a_jump_leaves_the_ground_and_a_ceiling_ends_it() -> Result {
    let game = yard(|level| {
        level.add_box(vec3(0, 3, 0), vec3(4, 1, 4), WALLS);
    })?;
    let level = game.level3d();
    let jump = |from: Vec3| {
        let step = vec3(0.05, 0.1, 0);
        level.move_shape(from, &person(), step).on((GROUND, WALLS))
    };
    let away = jump(vec3(8, 0, 0));
    assert!(!away.on_floor() && !away.blocked());
    assert!((away.position.y - 0.1).abs() < 0.001, "{:?}", away.position);
    let under = jump(vec3(0, 0.65, 0));
    assert!(
        under.on_ceiling() && under.position.y < 0.7,
        "{:?}",
        under.position
    );
    assert_eq!(under.slide(vec3(3, 6, 0)), vec3(3, 0, 0));
    Ok(())
}

#[derive(Component)]
struct Ferry;

#[derive(Component)]
struct Rider(Num);

fn sail(mut ferries: Query<'_, &mut Transform3d, With<Ferry>>, tick: Tick) {
    for at in &mut ferries {
        at.position += vec3(3, 1, 0) * tick.dt();
    }
}

fn ride(
    space: Space3d<'_>,
    mut riders: Query<'_, (Entity, &mut Transform3d, &mut Rider)>,
    tick: Tick,
) {
    for (entity, at, rider) in &mut riders {
        // The one obvious chain, with the ground's own motion added first.
        let ground = space
            .move_shape(at.position, &person(), vec3(0, -0.1, 0))
            .except(entity)
            .on((GROUND, WALLS));
        let carried = ground
            .floor()
            .and_then(|floor| floor.entity)
            .map_or(Vec3::ZERO, |ferry| space.motion_of(ferry).delta());
        at.position += carried;
        rider.0 -= tick.dt() * 20;
        let moved = space
            .move_shape(at.position, &person(), Vec3::UP * rider.0 * tick.dt())
            .except(entity)
            .on((GROUND, WALLS));
        if moved.on_floor() {
            rider.0 = Num::ZERO;
        }
        at.follow(&moved);
    }
}

#[test]
fn a_moving_deck_carries_whoever_stands_on_it() -> Result {
    let mut game = Game::new("Ferry")
        .scene(|scene: &mut Scene| scene.rules((sail, ride)))
        .test()?;
    let [ferry, rider] = game.run(|mut entities: Entities<'_>| {
        [
            entities.spawn((
                Transform3d::at(0, 1, 0),
                Collider3d::cuboid(4, 0.5, 4).on(GROUND),
                Ferry,
            )),
            entities.spawn((
                Transform3d::at(1, 1.25, 0),
                person().on(WALLS),
                Rider(Num::ZERO),
            )),
        ]
    })?;
    game.step_ticks(120)?;
    let deck = game.get::<Transform3d>(ferry)?.position;
    let stood = game.get::<Transform3d>(rider)?.position;
    assert!((deck.x - 6).abs() < 0.001, "{deck:?}");
    assert!(
        stood.distance(deck + vec3(1, 0.25, 0)) < 0.02,
        "{deck:?} {stood:?}"
    );
    Ok(())
}

#[test]
fn a_move_that_cannot_be_made_names_what_is_wrong() -> Result {
    type Ask = fn(thrum::Move3d<'_>) -> thrum::Move3d<'_>;
    let ball = Collider3d::sphere(0.5);
    let same: Ask = |ask| ask;
    let cases: [(&str, Vec3, Collider3d, Vec3, Ask); 11] = [
        ("from", vec3(40_000, 0, 0), ball, Vec3::ZERO, same),
        ("step", Vec3::ZERO, ball, vec3(5_000, 0, 0), same),
        ("step", Vec3::ZERO, ball, vec3(num(1.0) / 0, 0, 0), same),
        (
            "shape",
            Vec3::ZERO,
            Collider3d::sphere(-1),
            Vec3::ZERO,
            same,
        ),
        ("shape", Vec3::ZERO, ball.sensor(), Vec3::ZERO, same),
        (
            "shape",
            Vec3::ZERO,
            Collider3d::compound(&[ball, ball]),
            Vec3::ZERO,
            same,
        ),
        ("up", Vec3::ZERO, ball, Vec3::ZERO, |ask| {
            ask.up(vec3(0, num(1.0) / 0, 0))
        }),
        ("max_slope", Vec3::ZERO, ball, Vec3::ZERO, |ask| {
            ask.max_slope(Angle::degrees(120))
        }),
        ("step_up", Vec3::ZERO, ball, Vec3::ZERO, |ask| {
            ask.step_up(-1)
        }),
        ("snap_down", Vec3::ZERO, ball, Vec3::ZERO, |ask| {
            ask.snap_down(-1)
        }),
        ("step_up", Vec3::ZERO, ball, Vec3::ZERO, |ask| {
            ask.step_up(num(1.0) / 0)
        }),
    ];
    for (field, from, shape, step, change) in cases {
        let mut game = Game::new("Refusals")
            .scene(move |scene: &mut Scene| {
                scene.rules(move |level: Level3d<'_>| {
                    change(level.move_shape(from, &shape, step)).on(GROUND);
                });
            })
            .test()?;
        let error = game.step().expect_err(field);
        assert_eq!(error.code(), "T0310", "{field}: {error}");
        let text = error.to_string();
        assert!(
            text.contains(&format!("Level3d::move_shape, {field}")),
            "{field}: {text}"
        );
    }
    Ok(())
}
