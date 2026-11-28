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
fn previous_edits_and_tick_start_are_visible_and_unchanged_layers_share_the_grid() -> Result {
    #[derive(Resource, Default)]
    struct Builds([u64; 3]);

    fn before(space: Space2d<'_>, mut builds: ResMut<'_, Builds>) {
        builds.0[0] = space.index_builds();
    }

    #[expect(clippy::needless_pass_by_value, reason = "rules receive Res by value")]
    fn after(space: Space2d<'_>, ids: Res<'_, Bodies>, mut builds: ResMut<'_, Builds>) {
        builds.0[1] = space.index_builds();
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
        builds.0[1] = space.index_builds();
    }

    fn after_again(space: Space2d<'_>, mut builds: ResMut<'_, Builds>) {
        builds.0[2] = space.index_builds();
    }

    let mut game = Game::new("snapshots")
        .resource(Bodies::default())
        .resource(Builds::default())
        .scene(|scene: &mut Scene| {
            scene.space2d(Space2d::cells(4));
            scene.rules((before, change_space, move_newborn, after, after_again));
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
    game.step()?;
    let builds = game.resource::<Builds>()?.0;
    assert_eq!(builds[1] - builds[0], 2);
    assert_eq!(builds[2], builds[1]);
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
    assert_eq!(game.resource::<Builds>()?.0, [builds[2]; 3]);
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
