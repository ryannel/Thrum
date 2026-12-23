//! What rules can ask of the colliders in a 3D scene.

use thrum::{TestGame, prelude::*};

const PROPS: Layer = Layer::new("props");
const DOORS: Layer = Layer::new("doors");
const SHOTS: Layer = Layer::new("shots");

fn game(rules: impl FnOnce(&mut Scene) + Send + 'static) -> Result<TestGame> {
    Game::new("Space")
        .tick_rate(10)
        .scene(|scene: &mut Scene| {
            // What a scene's rules name decides what it keeps.
            scene.rules(|_: Space3d<'_>| {});
            rules(scene);
        })
        .test()
}

fn names(found: impl IntoIterator<Item = thrum::Near3d>, all: &[Entity]) -> Vec<usize> {
    found
        .into_iter()
        .map(|near| {
            all.iter()
                .position(|&entity| entity == near.entity)
                .expect("a body of the scene")
        })
        .collect()
}

/// A ball, a turned box, a table of two boxes, a sensor and a far ball, in spawn order.
fn furnish(game: &mut TestGame) -> Result<Vec<Entity>> {
    game.run(|mut entities: Entities<'_>| {
        let table = Collider3d::compound(&[
            Collider3d::cuboid(4, 0.2, 1).offset(0, 1, 0),
            Collider3d::cuboid(0.4, 0.9, 0.4).standing(),
        ]);
        let eighth = Rot3::about_y(Angle::degrees(45));
        [
            (Transform3d::at(0, 1, 0), Collider3d::sphere(0.5).on(PROPS)),
            (
                Transform3d::at(4, 1, 0),
                Collider3d::cuboid(2, 1, 2).turned(eighth).on(PROPS),
            ),
            (Transform3d::at(0, 0, 6).scaled(2), table.on(PROPS)),
            (
                Transform3d::at(-4, 0, 0),
                Collider3d::cuboid(2, 2, 2).standing().on(DOORS).sensor(),
            ),
            (Transform3d::at(0, 1, 40), Collider3d::sphere(1).on(PROPS)),
        ]
        .map(|body| entities.spawn(body))
        .to_vec()
    })
}

#[test]
fn overlaps_use_real_shapes_layers_and_spawn_order() -> Result {
    let mut game = game(|_: &mut Scene| {})?;
    let all = furnish(&mut game)?;
    game.run(move |space: Space3d<'_>| {
        // The box's corner is at x = 4 - 1.414, where an unturned box would end at x = 3.
        assert_eq!(names(space.within(vec3(2, 1, 0), 0.6), &all), [1]);
        assert_eq!(names(space.within(vec3(2, 1, 0), 0.5), &all), [0; 0]);
        // A compound is one answer, however many of its parts are met.
        assert_eq!(names(space.within(vec3(0, 1.8, 6), 1), &all), [2]);
        assert_eq!(names(space.within(vec3(3.5, 2, 6), 0.1), &all), [2]);
        assert_eq!(names(space.within(vec3(3.5, 1, 6), 0.1), &all), [0; 0]);
        // Queries find a sensor, on its own layer.
        assert_eq!(names(space.within(vec3(-4, 1.9, 0), 0.1), &all), [3]);
        assert!(!space.within(vec3(-4, 1.9, 0), 0.1).on(PROPS).any());

        let near = space.nearest(Vec3::ZERO).on(PROPS);
        assert_eq!(names(near, &all), [0, 1, 2, 4]);
        let first = space.nearest(vec3(0, 1, 5)).except(all[2]).first().unwrap();
        assert_eq!((first.entity, first.distance), (all[0], num(5.0)));
        assert_eq!(space.nearest(vec3(0, 1, 0)).on(PROPS).within(4).count(), 2);
        assert_eq!(space.nearest(vec3(0, 1, 0)).within(3.9).count(), 1);
    })
}

#[derive(Component)]
struct Shot(Vec3);

fn fly(mut shots: Query<'_, (&mut Transform3d, &Shot)>, tick: Tick) {
    for (at, shot) in &mut shots {
        at.position += shot.0 * tick.dt();
    }
}

#[derive(Resource, Default)]
struct Seen(List<Hit3d, 8>);

#[expect(clippy::needless_pass_by_value, reason = "rules take Res by value")]
fn strike(space: Space3d<'_>, shots: Query<'_, Entity, With<Shot>>, mut seen: ResMut<'_, Seen>) {
    for shot in &shots {
        let motion = space.motion_of(shot);
        for hit in motion.sweep().hits() {
            seen.0.push(hit);
        }
        assert_eq!(space.at_tick_start().motion_of(shot).delta(), Vec3::ZERO);
    }
}

#[test]
fn a_shot_meets_what_crosses_its_path_when_it_crosses() -> Result {
    let mut game = game(|scene: &mut Scene| {
        scene.resource(Seen::default());
        scene.ground(Ground::flat().on(PROPS));
        scene.rules((fly, strike));
    })?;
    let shots = game.run(|mut entities: Entities<'_>| {
        // Two balls that cross at right angles half-way through the tick, high over the ground,
        // and one that comes down onto it.
        [
            (vec3(-10, 5, 0), vec3(200, 0, 0)),
            (vec3(0, 5, -10), vec3(0, 0, 200)),
            (vec3(50, 3, 0), vec3(0, -50, 0)),
        ]
        .map(|(from, velocity)| {
            let ball = Collider3d::sphere(0.5).on(SHOTS);
            entities.spawn((Transform3d::from(from), ball, Shot(velocity)))
        })
    })?;
    game.step()?;
    let seen = game.resource::<Seen>()?.0;
    assert_eq!(seen.len(), 3, "{seen:?}");
    let [first, second, ground] = [0, 1, 2].map(|index| seen[index]);
    assert_eq!(
        (first.entity, second.entity),
        (Some(shots[1]), Some(shots[0]))
    );
    // They touch 1 m apart, 0.707 m each short of the crossing, and close at 283 m/s.
    assert!((first.fraction - 0.4646).abs() < 0.001, "{first:?}");
    assert!((first.approach_speed - 282.8).abs() < 1, "{first:?}");
    assert!((first.mover_position + first.remaining_motion).distance(vec3(10, 5, 0)) < 0.001);
    assert_eq!(
        (ground.entity, ground.surface),
        (None, thrum::Surface::Floor)
    );
    assert!(
        (ground.fraction - 0.5).abs() < 0.004 && ground.point.y.abs() < 0.001,
        "{ground:?}"
    );
    Ok(())
}

#[test]
fn rays_and_swept_balls_meet_the_level_then_the_nearest_collider() -> Result {
    let mut game = game(|scene: &mut Scene| {
        scene.on_enter(|mut level: LevelMut3d<'_>| {
            level.add_box(vec3(10, 1, 0), vec3(1, 2, 8), DOORS);
        });
    })?;
    let all = furnish(&mut game)?;
    game.step()?;
    game.run(move |space: Space3d<'_>, level: Level3d<'_>| {
        let (from, to) = (vec3(-10, 1, 0), vec3(15, 1, 0));
        let hits: Vec<_> = space.ray(from, to).hits().collect();
        let struck: Vec<_> = hits.iter().map(|hit| hit.entity).collect();
        assert_eq!(struck, [Some(all[3]), Some(all[0]), Some(all[1]), None]);
        assert_eq!(hits[1].point, vec3(-0.5, 1, 0));
        assert_eq!(hits[1].normal, vec3(-1, 0, 0));
        let on = |layer| space.ray(from, to).on(layer).except(all[0]).first_hit();
        assert_eq!(on(PROPS).unwrap().entity, Some(all[1]));
        assert_eq!(on(DOORS).unwrap().entity, Some(all[3]));
        assert_eq!(on(SHOTS), None);

        let ball = space
            .sweep_sphere(from, to, 0.25)
            .on(PROPS)
            .first_hit()
            .unwrap();
        assert!((ball.mover_position.x + 0.75).abs() < 0.02, "{ball:?}");
        let wall = level.sweep_sphere(from, to, 0.25).first_hit().unwrap();
        assert!((wall.mover_position.x - 9.25).abs() < 0.02, "{wall:?}");
        assert_eq!(level.ray(from, to).first_hit().unwrap().point.x, num(9.5));
        assert_eq!(level.ray(from, to).on(PROPS).first_hit(), None);

        // Where things were as the tick began has no index, and the same answers.
        let before = space.at_tick_start();
        assert_eq!(before.ray(from, to).hits().collect::<Vec<_>>(), hits);
        let past = before.sweep_sphere(from, to, 0.25).on(PROPS);
        assert_eq!(past.first_hit(), Some(ball));
    })
}

#[derive(Resource)]
struct Arm(Option<[Entity; 2]>);

#[expect(clippy::needless_pass_by_value, reason = "rules take Res by value")]
fn swing(arm: Res<'_, Arm>, mut places: Query<'_, &mut Transform3d>) {
    if let Some(at) = places.get_mut(arm.0.expect("an arm")[0]) {
        at.turn_y(Angle::degrees(90));
    }
}

#[derive(Resource, Default)]
struct Hand(Vec3, Vec3, bool);

#[expect(clippy::needless_pass_by_value, reason = "rules take Res by value")]
fn reach(arm: Res<'_, Arm>, space: Space3d<'_>, mut hand: ResMut<'_, Hand>) {
    let [_, child] = arm.0.expect("an arm");
    let found = space.nearest(Vec3::ZERO);
    hand.0 = found.first().expect("the hand").position;
    let past = space.at_tick_start().nearest(Vec3::ZERO);
    hand.1 = past.first().expect("the hand").position;
    hand.2 = space.touching(child).any();
}

#[test]
fn a_child_is_found_where_its_parent_carries_it_and_unchanged_layers_keep_their_index() -> Result {
    let mut game = game(|scene: &mut Scene| {
        scene.resource(Arm(None));
        scene.resource(Hand::default());
        scene.rules((swing, reach));
    })?;
    let pair = game.run(|mut entities: Entities<'_>| {
        let body = entities.spawn((Transform3d::at(0, 1, 0).scaled(2),));
        let hand = entities.spawn((
            Transform3d::at(0, 0, -1),
            Collider3d::sphere(0.25).offset(0, 0, -0.5).on(PROPS),
        ));
        entities
            .attach(hand)
            .to(body)
            .keep_local(Transform3d::at(0, 0, -1));
        entities.spawn((Transform3d::at(9, 0, 0), Collider3d::sphere(1).on(DOORS)));
        [body, hand]
    })?;
    game.set_resource(Arm(Some(pair)))?;
    game.step()?;
    let Hand(now, before, touching) = game.resource::<Hand>()?;
    assert!(before.distance(vec3(0, 1, -3)) < 0.001, "{before:?}");
    assert!(now.distance(vec3(-3, 1, 0)) < 0.001, "{now:?}");
    assert!(!touching);
    game.step()?;
    game.step()?;
    assert_eq!(game.space_layer_builds(DOORS), 1);
    assert!(game.space_layer_builds(PROPS) >= 3);
    Ok(())
}

#[test]
fn a_collider_no_query_can_use_refuses_the_tick_by_name() -> Result {
    let part = Collider3d::sphere(1);
    for (collider, reason) in [
        (Collider3d::compound(&[part; 9]), "9 parts where 8 fit"),
        (Collider3d::compound(&[]), "no parts"),
        (Collider3d::sphere(-1), "negative"),
        (Collider3d::cuboid(1, -1, 1), "side of a cuboid is negative"),
        (Collider3d::sphere(1).offset(40_000, 0, 0), "outside"),
    ] {
        let mut game = game(|scene: &mut Scene| {
            scene.rules(|space: Space3d<'_>| assert!(space.nearest(Vec3::ZERO).any()));
        })?;
        game.run(move |mut entities: Entities<'_>| {
            entities.spawn((Transform3d::ORIGIN, collider));
        })?;
        let before = game.digest();
        let error = game.step().unwrap_err();
        assert_eq!(error.code(), "T0310");
        let text = error.to_string();
        assert!(
            text.contains("Collider3d of") && text.contains(reason),
            "{text}"
        );
        assert_eq!(game.digest(), before);
    }
    Ok(())
}

#[test]
fn a_question_that_makes_no_sense_names_its_argument() -> Result {
    type Ask = fn(Space3d<'_>) -> bool;
    let cases: [(&str, Ask); 7] = [
        ("within, point", |space| {
            space.within(vec3(num(0.0) / 0, 0, 0), 1).any()
        }),
        ("within, point", |space| {
            space.within(vec3(0, 40_000, 0), 1).any()
        }),
        ("within, radius", |space| {
            space.within(Vec3::ZERO, num(0.0) / 0).any()
        }),
        ("within, radius", |space| {
            space.within(Vec3::ZERO, 40_000).any()
        }),
        ("within, radius", |space| space.within(Vec3::ZERO, -1).any()),
        ("nearest, point", |space| {
            space.nearest(vec3(0, num(1.0) / 0, 0)).any()
        }),
        ("nearest, within", |space| {
            space.nearest(Vec3::ZERO).within(num(0.0) / 0).any()
        }),
    ];
    for (argument, ask) in cases {
        let mut game = game(move |scene: &mut Scene| {
            scene.rules(move |space: Space3d<'_>| assert!(!ask(space)));
        })?;
        let error = game.step().expect_err(argument);
        assert_eq!(error.code(), "T0310", "{argument}: {error}");
        let text = error.to_string();
        assert!(text.contains(&format!("Space3d::{argument}")), "{text}");
    }
    Ok(())
}
