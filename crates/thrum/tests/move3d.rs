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

/// Who walks ahead, up whatever stands there.
#[derive(Component)]
struct Climber;

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn climb(who: Single<'_, (Entity, &mut Transform3d, &Collider3d, &Climber)>, space: Space3d<'_>) {
    let (me, at, shape, _) = who.into_inner();
    let step = vec3(0, -2, -4) / 60;
    let moved = space
        .move_shape(at.position, shape, step)
        .except(me)
        .on(GROUND);
    at.position = moved.position;
}

/// A storey is climbed on the collider of its stairs' own model, to the height that is drawn.
#[test]
fn stairs_that_are_an_entity_are_climbed_to_their_top() -> Result {
    let stairs = [
        (2.7, 4.0, 15),
        (2.7, 2.7, 15),
        (1.5, 3.0, 6),
        (2.4, 3.6, 12),
        (3.6, 6.0, 20),
        (2.8, 4.0, 10),
        (2.2, 1.8, 10),
    ];
    for (high, deep, steps) in stairs {
        let mut game = Game::new("Stairs")
            .component::<Climber>()
            .scene(|scene: &mut Scene| {
                scene.ground(Ground::flat().on(GROUND));
                scene.rules(climb);
            })
            .test()?;
        let model = Model::stairs(2, high, deep, steps).standing();
        let landing = Collider3d::cuboid(2, high, 12).standing().on(GROUND);
        let end = num(deep) / 2;
        game.spawn((Transform3d::ORIGIN, model, model.collider().on(GROUND)))?;
        game.spawn((Transform3d::at(0, 0, -end - 6), landing))?;
        let who = game.spawn((Transform3d::at(0, 0, end + 1), person(), Climber))?;
        let mut highest = num(0.0);
        let mut went = Vec::new();
        for _ in 0..150 {
            game.step()?;
            let at = game.get::<Transform3d>(who)?.position;
            // Its foot is never far from the steps that are drawn.
            let along = ((num(deep) / 2 - at.z) / deep * steps.cast_signed()).ceil();
            let drawn = (num(high) / steps.cast_signed() * along).clamp(0, high);
            assert!(
                (at.y - drawn).abs() < num(high) / steps.cast_signed() + 0.31,
                "{at:?}"
            );
            highest = highest.max(at.y);
            went.push(at);
        }
        let case = format!("{high} m in {steps} steps over {deep} m");
        assert!(
            (highest - high).abs() < 0.01,
            "{case}: {highest:?}, {went:?}"
        );
        assert!(went[149].z < -num(deep) / 2, "{case}: {:?}", went[149]);
    }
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

/// A deck and the way it moves each second.
#[derive(Component)]
struct Deck(Vec3);

#[derive(Component, Default)]
struct Rider {
    fall: Num,
    deck: Option<Entity>,
}

fn sail(mut decks: Query<'_, (&mut Transform3d, &Deck)>, tick: Tick) {
    for (at, deck) in &mut decks {
        at.position += deck.0 * tick.dt();
    }
}

/// The rule for riding in `docs/sdk/levels3d.md`, as it is written there.
fn ride(
    space: Space3d<'_>,
    mut riders: Query<'_, (Entity, &mut Transform3d, &mut Rider, &Collider3d)>,
    tick: Tick,
) {
    for (me, at, rider, shape) in &mut riders {
        rider.fall -= tick.dt() * 20;
        let carried = rider
            .deck
            .map_or(Vec3::ZERO, |deck| space.motion_of(deck).delta());
        let step = Vec3::UP * rider.fall * tick.dt() + carried;
        let moved = space
            .move_shape(at.position, shape, step)
            .except(me)
            .on(GROUND);
        rider.deck = moved.floor().and_then(|floor| floor.entity);
        rider.fall = moved.slide(Vec3::UP * rider.fall).y;
        at.follow(&moved);
    }
}

/// Ride decks 0.4 m thick for two seconds after a second of rest, one for each way and shape,
/// and return where each rider ends above the middle of its deck's top.
fn voyage(ways: &[Vec3], rider_first: bool) -> Result<Vec<Vec3>> {
    let mut game = Game::new("Decks")
        .scene(move |scene: &mut Scene| {
            if rider_first {
                scene.rules((ride, sail));
            } else {
                scene.rules((sail, ride));
            }
        })
        .test()?;
    let mut crews = Vec::new();
    for (berth, &way) in (0..).zip(ways) {
        let shapes = [person(), Collider3d::cuboid(0.6, 1.8, 0.6).standing()];
        for (side, shape) in (0..).zip(shapes) {
            let at = vec3(side * 100, -0.2, berth * 100);
            let deck = game.spawn((
                Transform3d::from(at),
                Collider3d::cuboid(4, 0.4, 4).on(GROUND),
                Deck(Vec3::ZERO),
            ))?;
            let foot = Transform3d::from(at + vec3(0, 0.2, 0));
            let rider = game.spawn((foot, shape.on(WALLS), Rider::default()))?;
            crews.push((deck, rider, way));
        }
    }
    game.step_ticks(60)?;
    for &(deck, _, way) in &crews {
        game.set(deck, Deck(way))?;
    }
    game.step_ticks(120)?;
    crews
        .into_iter()
        .map(|(deck, rider, _)| {
            let deck = game.get::<Transform3d>(deck)?.position;
            Ok(game.get::<Transform3d>(rider)?.position - deck - vec3(0, 0.2, 0))
        })
        .collect()
}

#[test]
fn a_moving_deck_carries_whoever_stands_on_it() -> Result {
    let ways = [
        vec3(0, 0.25, 0),
        vec3(0, 1, 0),
        vec3(0, 4, 0),
        vec3(0, 10, 0),
        vec3(0, -1, 0),
        vec3(5, 0, 0),
        vec3(3, 1, 2),
        vec3(3, -1, 2),
    ];
    for (rest, way) in voyage(&ways, false)?.chunks(2).zip(ways) {
        for at in rest {
            assert!(at.length() < 0.001, "{way:?}: {at:?}");
        }
    }
    // A rider that moves before its deck is a tick behind it, and is still lifted.
    for (rest, way) in voyage(&ways[..4], true)?.chunks(2).zip(ways) {
        for at in rest {
            let behind = *at + way / 60;
            assert!(behind.length() < 0.001, "{way:?}: {at:?}");
        }
    }
    Ok(())
}

/// Two riders in each other's way, side by side and one on the other's shoulders, rise with their
/// deck, and the level holds down what another rider does not.
#[test]
fn a_crowd_rises_with_its_deck() -> Result {
    let mut game = Game::new("Lift")
        .scene(|scene: &mut Scene| {
            scene.rules((sail, ride));
            scene.on_enter(|mut level: LevelMut3d<'_>| {
                level.add_box(vec3(100, 2.7, 0), vec3(4, 1, 4), GROUND);
            });
        })
        .test()?;
    let mut lifts = Vec::new();
    for (berth, shape) in [person(), Collider3d::cuboid(0.7, 1.8, 0.7).standing()]
        .into_iter()
        .enumerate()
    {
        let z = num(20.0) * i32::try_from(berth).unwrap();
        let deck = Collider3d::cuboid(4, 0.4, 4).on(GROUND);
        let deck = game.spawn((Transform3d::at(0, 0, z), deck, Deck(vec3(0, 2, 0))))?;
        for (x, y) in [(-0.7, 0.2), (0.0, 0.2), (0.7, 0.2), (0.0, 2.0), (0.0, 3.8)] {
            let at = Transform3d::at(x, y, z);
            let rider = game.spawn((at, shape.on(GROUND), Rider::default()))?;
            lifts.push((deck, rider, y));
        }
    }
    let deck = Collider3d::cuboid(4, 0.4, 4).on(GROUND);
    game.spawn((Transform3d::at(100, 0, 0), deck, Deck(vec3(0, 0.2, 0))))?;
    let at = Transform3d::at(100, 0.2, 0);
    let held = game.spawn((at, person().on(GROUND), Rider::default()))?;
    game.step_ticks(120)?;
    for (deck, rider, due) in lifts {
        let deck = game.get::<Transform3d>(deck)?.position;
        let height = game.get::<Transform3d>(rider)?.position.y - deck.y;
        // One on another's shoulders is a tick behind it.
        assert!((height - num(due)).abs() < 0.08, "{height:?} is not {due}");
    }
    let held = game.get::<Transform3d>(held)?.position.y;
    assert!(held < num(0.401), "{held:?} is in the ceiling");
    Ok(())
}

#[test]
fn a_barrier_above_the_step_stops_a_walk_at_any_heading() -> Result {
    for (height, climbs) in [(0.3, true), (0.35, false), (0.5, false)] {
        let game = yard(move |level| {
            let height = num(height);
            level.add_box(vec3(3, height / 2, 0), vec3(4, height, 60), GROUND);
        })?;
        for heading in [0, 30, 60] {
            for speed in [2, 8] {
                let way = Angle::degrees(heading).direction();
                let way = vec3(way.x, 0, way.y) * speed;
                let ends = walk(game.level3d(), vec3(0.3, 0, 0), way);
                let highest = ends.iter().fold(num(0.0), |most, end| most.max(end.0.y));
                let expected = if climbs { num(height) } else { num(0.0) };
                assert!(
                    (highest - expected).abs() < 0.01,
                    "{height} m at {heading} degrees and {speed} m/s: {highest:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_move_that_cannot_be_made_names_what_is_wrong() -> Result {
    type Ask = fn(thrum::Move3d<'_>) -> thrum::Move3d<'_>;
    let ball = Collider3d::sphere(0.5);
    let same: Ask = |ask| ask;
    let cases: [(&str, Vec3, Collider3d, Vec3, Ask); 14] = [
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
        ("up", Vec3::ZERO, ball, Vec3::ZERO, |ask| ask.up(Vec3::ZERO)),
        (
            "shape",
            Vec3::ZERO,
            Collider3d::sphere(40_000),
            Vec3::ZERO,
            same,
        ),
        (
            "shape",
            Vec3::ZERO,
            Collider3d::cuboid(1, -1, 1),
            Vec3::ZERO,
            same,
        ),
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
