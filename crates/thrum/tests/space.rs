use thrum::prelude::*;

const HEROES: Layer = Layer::new("heroes");
const ENEMIES: Layer = Layer::new("enemies");

#[derive(Resource, Default)]
struct Bodies {
    changed: bool,
    moved: Option<Entity>,
    removed: Option<Entity>,
    born: Option<Entity>,
}

fn change_space(
    mut ids: ResMut<'_, Bodies>,
    mut bodies: Query<'_, &mut Transform2d>,
    mut entities: Entities<'_>,
) {
    ids.changed = ids.born.is_none();
    if ids.changed {
        let moved = ids.moved.expect("fixture mover");
        bodies.get_mut(moved).expect("mover pose").position = vec2(8, 0);
        entities.despawn(ids.removed.expect("fixture retirement"));
        ids.born = Some(entities.spawn((Transform2d::at(-5, 0), Collider2d::circle(1).on(HEROES))));
    }
}

#[expect(clippy::needless_pass_by_value, reason = "rules receive Res by value")]
fn move_newborn(ids: Res<'_, Bodies>, mut bodies: Query<'_, &mut Transform2d>) {
    if ids.changed {
        bodies
            .get_mut(ids.born.expect("fixture newborn"))
            .expect("newborn pose")
            .position = vec2(8, 0);
    }
}

#[test]
fn spatial_results_use_layers_shapes_and_spawn_order() -> Result {
    let mut game = Game::new("shapes")
        .scene(|scene: &mut Scene| {
            scene.space2d(Space2d::cells(4));
        })
        .test()?;
    let first = game.spawn((Transform2d::at(-3, 0), Collider2d::circle(1).on(HEROES)))?;
    let second = game.spawn((Transform2d::at(3, 0), Collider2d::rect(2, 2).on(HEROES)))?;
    let close = game.spawn((
        Transform2d::at(0, 5),
        Collider2d::capsule(1, 4).offset(0, -4).on(ENEMIES),
    ))?;
    game.run(move |space: Space2d<'_>| {
        assert_eq!(
            space
                .nearest(Vec2::ZERO)
                .into_iter()
                .map(|near| near.entity)
                .collect::<Vec<_>>(),
            [close, first, second]
        );
        assert_eq!(
            space
                .nearest(Vec2::ZERO)
                .on(HEROES)
                .first()
                .map(|near| near.entity),
            Some(first)
        );
        assert_eq!(space.nearest(Vec2::ZERO).on(HEROES).within(3).count(), 2);
        assert_eq!(space.nearest(Vec2::ZERO).on(HEROES).within(2).count(), 0);
        assert_eq!(
            space
                .nearest(Vec2::ZERO)
                .on(HEROES)
                .except(first)
                .first()
                .map(|near| near.entity),
            Some(second)
        );
        assert_eq!(space.within(Vec2::ZERO, 2).count(), 3);
        assert_eq!(
            space
                .in_rect(Rect::centered(vec2(2.0, 0), 0.5, 0.5))
                .first()
                .map(|near| near.entity),
            Some(second)
        );
        assert!(!space.touching(first).any());
        let hits = space
            .sweep_circle(vec2(-8, 0), vec2(8, 0), 0.25)
            .hits()
            .map(|hit| hit.entity)
            .collect::<Vec<_>>();
        assert_eq!(hits, [Some(first), Some(close), Some(second)]);
    })?;
    Ok(())
}

#[test]
fn current_and_tick_start_find_exact_rectangle_vertices() -> Result {
    fn place(mut entities: Entities<'_>) {
        entities.spawn((Transform2d::ORIGIN, Collider2d::rect(2, 2).on(HEROES)));
        entities.spawn((Transform2d::ORIGIN, Collider2d::circle(1).on(HEROES)));
        entities.spawn((Transform2d::ORIGIN, Collider2d::rect(2, 2).on(ENEMIES)));
    }

    fn check(space: Space2d<'_>) {
        for view in [&space, &space.at_tick_start()] {
            assert_eq!(
                view.in_rect(Rect::new(vec2(1, 1), vec2(2, 2)))
                    .on(HEROES)
                    .count(),
                1
            );
            for point in [vec2(1, 1), vec2(-1, 1), vec2(1, -1), vec2(-1, -1)] {
                assert_eq!(view.within(point, 0).on(HEROES).count(), 1);
            }
            assert!(!view.within(vec2(1.01, 1), 0).on(HEROES).any());
        }
    }

    let mut game = Game::new("closed rectangle corners")
        .scene(|scene: &mut Scene| {
            scene.space2d(Space2d::cells(0.25));
            scene.on_enter(place);
            scene.rules(check);
        })
        .test()?;
    game.step()
}

#[test]
fn previous_edits_and_tick_start_are_visible_and_unchanged_layers_share_the_grid() -> Result {
    fn before(space: Space2d<'_>) {
        assert!(space.nearest(Vec2::ZERO).any());
    }

    #[expect(clippy::needless_pass_by_value, reason = "rules receive Res by value")]
    fn after(space: Space2d<'_>, ids: Res<'_, Bodies>) {
        if !ids.changed {
            return;
        }
        let moved = ids.moved.expect("fixture mover");
        let born = ids.born.expect("fixture newborn");
        assert_eq!(
            space
                .nearest(vec2(8, 0))
                .on(HEROES)
                .first()
                .map(|near| near.entity),
            Some(moved)
        );
        assert_eq!(
            space
                .nearest(vec2(8, 0))
                .on(HEROES)
                .except(moved)
                .first()
                .map(|near| near.entity),
            Some(born)
        );
        assert_eq!(
            space
                .at_tick_start()
                .nearest(vec2(-8, 0))
                .on(HEROES)
                .first()
                .map(|near| near.entity),
            Some(moved)
        );
        assert_eq!(
            space
                .at_tick_start()
                .nearest(vec2(10, 0))
                .on(ENEMIES)
                .first()
                .map(|near| near.entity),
            ids.removed
        );
        assert!(!space.nearest(vec2(10, 0)).on(ENEMIES).within(1).any());
        assert_eq!(
            space.at_tick_start().nearest(vec2(8, 0)).on(HEROES).count(),
            1
        );
        assert_eq!(
            space
                .motion_of(moved)
                .sweep()
                .on(ENEMIES)
                .first_hit()
                .and_then(|hit| hit.entity),
            space
                .motion_of(born)
                .sweep()
                .on(ENEMIES)
                .first_hit()
                .and_then(|hit| hit.entity)
        );
        assert!(space.motion_of(born).delta().x > 0);
    }

    let mut game = Game::new("snapshots")
        .resource(Bodies::default())
        .scene(|scene: &mut Scene| {
            scene.space2d(Space2d::cells(4));
            scene.rules((before, change_space, move_newborn, after, before));
        })
        .test()?;
    let moved = game.spawn((Transform2d::at(-8, 0), Collider2d::circle(1).on(HEROES)))?;
    let removed = game.spawn((Transform2d::at(10, 0), Collider2d::circle(1).on(ENEMIES)))?;
    let blocker = game.spawn((Transform2d::at(0, 0), Collider2d::circle(1).on(ENEMIES)))?;
    let _later = game.spawn((Transform2d::at(0, 0), Collider2d::circle(1).on(ENEMIES)))?;
    game.set_resource(Bodies {
        moved: Some(moved),
        removed: Some(removed),
        ..Bodies::default()
    })?;
    game.run(before)?;
    let before_edits = game.space_index_builds();
    game.step()?;
    let builds = game.space_index_builds();
    assert_eq!(builds - before_edits, 2);
    game.run(move |space: Space2d<'_>| {
        assert_eq!(
            space
                .motion_of(moved)
                .sweep()
                .on(ENEMIES)
                .first_hit()
                .and_then(|hit| hit.entity),
            Some(blocker)
        );
    })?;
    game.step()?;
    assert_eq!(game.space_index_builds(), builds);
    Ok(())
}

#[test]
fn cell_size_changes_world_identity() -> Result {
    let with = |size| {
        Game::new("grid")
            .scene(move |scene: &mut Scene| scene.space2d(Space2d::cells(size)))
            .test()
    };
    assert_ne!(with(2)?.digest(), with(4)?.digest());
    Ok(())
}

#[test]
fn circle_queries_match_the_sim2d_owner() -> Result {
    use thrum_core::profile::{Number, Vector};
    use thrum_sim2d::{Circle, CircleIndex, Shape};

    let number = Number::from_i32;
    let vector = move |x, y| Vector {
        x: number(x),
        y: number(y),
    };
    let authored = [(-3, 0, 1), (0, 0, 1), (3, 0, 2), (0, 6, 1)];
    let mut game = Game::new("circle oracle")
        .scene(|scene: &mut Scene| scene.space2d(Space2d::cells(4)))
        .test()?;
    let mut circles = Vec::new();
    let mut entities = Vec::new();
    for (slot, (x, y, radius)) in (0..).zip(authored) {
        circles.push(Circle {
            slot,
            centre: vector(x, y),
            radius: number(radius),
        });
        entities.push(game.spawn((Transform2d::at(x, y), Collider2d::circle(radius)))?);
    }
    let mut index = CircleIndex::new(number(4)).expect("valid grid");
    index.build(&circles).expect("valid circles");
    game.run(move |space: Space2d<'_>| {
        let ordered = |result: thrum::Found<'_>| {
            result
                .into_iter()
                .map(|near| near.entity)
                .collect::<Vec<_>>()
        };
        for (shape, result, except) in [
            (
                Shape::Circle {
                    centre: vector(0, 0),
                    radius: number(2),
                },
                space.within(Vec2::ZERO, 2),
                None,
            ),
            (
                Shape::Circle {
                    centre: vector(0, 0),
                    radius: number(1),
                },
                space.touching(entities[1]),
                Some(entities[1]),
            ),
            (
                Shape::Box {
                    minimum: vector(-2, -1),
                    maximum: vector(2, 1),
                },
                space.in_rect(Rect::new(vec2(-2, -1), vec2(2, 1))),
                None,
            ),
        ] {
            let mut expected = Vec::new();
            index
                .query(shape, |body| expected.push(entities[body.slot as usize]))
                .expect("valid query");
            let mut actual = ordered(result);
            expected.retain(|&entity| Some(entity) != except);
            actual.sort_unstable();
            expected.sort_unstable();
            assert_eq!(actual, expected);
        }
        let mut nearest = Vec::new();
        index
            .nearest(vector(0, 0), number(3), 3, &mut nearest)
            .expect("valid query");
        assert_eq!(
            ordered(space.nearest(Vec2::ZERO).within(3)),
            nearest
                .into_iter()
                .map(|(_, slot)| entities[slot as usize])
                .collect::<Vec<_>>(),
        );
    })?;
    Ok(())
}

#[test]
fn failed_layer_rebuild_does_not_leak_positions_into_a_retry() -> Result {
    const LAYER_FIRST: Layer = ENEMIES;
    const LAYER_SECOND: Layer = HEROES;

    #[derive(Resource, Default)]
    struct Move(Option<(Entity, Entity)>);

    #[expect(
        clippy::needless_pass_by_value,
        reason = "rule parameters are lent by value"
    )]
    fn edit(mut edits: Entities<'_>, request: Res<'_, Move>) {
        if let Some((actor, prop)) = request.0 {
            edits.insert(actor, Transform2d::at(6, 0));
            edits.insert(prop, Collider2d::circle(-1).on(LAYER_SECOND));
        }
    }

    fn read(space: Space2d<'_>) {
        let _ = space.nearest(Vec2::ZERO).on(LAYER_FIRST).first();
    }

    // The valid layer must be visited before the invalid layer.
    assert!(LAYER_FIRST < LAYER_SECOND);
    let mut game = Game::new("layer rollback")
        .resource(Move::default())
        .scene(|scene: &mut Scene| {
            scene.rules((edit, read));
        })
        .test()?;
    let actor = game.spawn((Transform2d::ORIGIN, Collider2d::circle(1).on(LAYER_FIRST)))?;
    let prop = game.spawn((
        Transform2d::at(1, 0),
        Collider2d::circle(1).on(LAYER_SECOND),
    ))?;
    game.step()?;
    game.set_resource(Move(Some((actor, prop))))?;
    let before = game.digest();
    let refused = game.step().unwrap_err();
    assert_eq!(refused.code(), "T0310");
    assert!(
        refused
            .to_string()
            .contains(&format!("Collider2d of entity {prop}")),
        "{refused}"
    );
    assert_eq!(game.digest(), before);
    assert_eq!(game.get::<Transform2d>(actor)?.position, Vec2::ZERO);

    game.set_resource(Move(None))?;
    game.step()?;
    game.run(move |space: Space2d<'_>| {
        let near = space.nearest(Vec2::ZERO).on(LAYER_FIRST).first().unwrap();
        assert_eq!((near.entity, near.position), (actor, Vec2::ZERO));
        assert_eq!(space.touching(actor).first().unwrap().entity, prop);
        assert!(!space.touching(actor).except(prop).any());
    })?;
    Ok(())
}

/// What a rule asks a `Space2d` about the part of a car that drives into a wall.
#[derive(Resource, Default)]
struct Part2d {
    here: bool,
    at_local: bool,
    delta: Num,
    wall: Option<Entity>,
    reached: Option<Entity>,
}

const PARTS: Layer = Layer::new("parts");

#[derive(Component)]
struct Car;
#[derive(Component)]
struct Bumper;

fn drive_car(mut cars: Query<'_, &mut Transform2d, With<Car>>) {
    for at in &mut cars {
        at.position.x += num(4.0);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn ask(space: Space2d<'_>, bumpers: Query<'_, Entity, With<Bumper>>, mut seen: ResMut<'_, Part2d>) {
    let bumper = bumpers.iter().next().expect("a bumper");
    let count = |at: Vec2| space.within(at, 0.1).on(PARTS).any();
    seen.here = count(vec2(14, 2));
    seen.at_local = count(vec2(1, 0));
    seen.delta = space.motion_of(bumper).delta().x;
    seen.wall = space
        .motion_of(bumper)
        .sweep()
        .on(Layer::new("walls"))
        .first_hit()
        .and_then(|hit| hit.entity);
    seen.reached = space
        .ray(vec2(14, 10), vec2(14, 0))
        .on(PARTS)
        .first_hit()
        .and_then(|hit| hit.entity);
}

// A collider on a child is where the child stands, also in the tick its parent moves it: found
// there, swept from where its parent had it, and met there by what crosses its way.
#[test]
fn a_part_s_collider_goes_where_its_parents_take_it() {
    let mut game = Game::new("parts")
        .resource(Part2d::default())
        .scene(|scene: &mut Scene| scene.rules((drive_car, ask)))
        .test()
        .expect("the game starts");
    let car = game
        .spawn((
            Transform2d::at(10, 0).turned(Angle::degrees(90)).scaled(2),
            Car,
        ))
        .expect("a car");
    let bumper = game
        .spawn((
            Transform2d::ORIGIN,
            Collider2d::circle(0.25).on(PARTS),
            Bumper,
        ))
        .expect("a bumper");
    let wall = game
        .spawn((
            Transform2d::at(12, 2),
            Collider2d::rect(0.2, 2).on(Layer::new("walls")),
        ))
        .expect("a wall");
    game.run(move |mut entities: Entities<'_>| {
        entities
            .attach(bumper)
            .to(car)
            .keep_local(Transform2d::at(1, 0));
    })
    .expect("attached");
    game.step().expect("a tick");
    let seen = game.resource::<Part2d>().expect("what was seen");
    assert_eq!((seen.here, seen.at_local), (true, false));
    assert!(
        (seen.delta - num(4.0)).abs() < num(0.001),
        "{:?}",
        seen.delta
    );
    assert_eq!(seen.wall, Some(wall));
    assert_eq!(seen.reached, Some(bumper));
}
