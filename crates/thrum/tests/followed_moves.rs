use thrum::{Hit, prelude::*};

pub(super) const WALL: Layer = Layer::new("wall");
pub(super) const WATCH: Layer = Layer::new("watch");
const MOVER: Layer = Layer::new("mover");

#[derive(Data, Copy)]
pub(super) enum Mode {
    Follow,
    Written,
    Overwritten,
    CarryThenFollow,
    WrittenCarryThenFollow,
    FollowFromElsewhere,
}

#[derive(Resource)]
struct Paths {
    mover: Option<Entity>,
    other: Option<Entity>,
    step: Vec2,
    other_end: Vec2,
    mode: Mode,
}

#[derive(Resource, Default)]
struct ResultAt {
    hit: Option<Hit>,
    endpoint: Vec2,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn carry(
    paths: Res<'_, Paths>,
    level: Level2d<'_>,
    mut poses: Query<'_, (&mut Transform2d, &Collider2d)>,
) {
    let (at, body) = poses.get_mut(paths.mover).expect("mover pose");
    match paths.mode {
        Mode::CarryThenFollow | Mode::FollowFromElsewhere => {
            let moved = level.move_shape(at.position, body, vec2(2, 0)).on(WALL);
            at.follow(&moved);
        }
        Mode::WrittenCarryThenFollow => at.position += vec2(2, 0),
        _ => {}
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn advance(
    paths: Res<'_, Paths>,
    level: Level2d<'_>,
    mut poses: Query<'_, (&mut Transform2d, &Collider2d)>,
) {
    let (at, body) = poses.get_mut(paths.mover).expect("mover pose");
    let from = if matches!(paths.mode, Mode::FollowFromElsewhere) {
        vec2(6, 0)
    } else {
        at.position
    };
    let moved = level.move_shape(from, body, paths.step).on(WALL);
    match paths.mode {
        Mode::Written => at.position = moved.position,
        Mode::Overwritten => {
            at.follow(&moved);
            at.position = moved.position + vec2(0, 0.125);
        }
        _ => at.follow(&moved),
    }
    poses.get_mut(paths.other).expect("target pose").0.position = paths.other_end;
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn record(
    paths: Res<'_, Paths>,
    space: Space2d<'_>,
    poses: Query<'_, &Transform2d>,
    mut result: ResMut<'_, ResultAt>,
) {
    result.hit = space
        .motion_of(paths.mover.expect("mover"))
        .sweep()
        .on(WATCH)
        .first_hit();
    result.endpoint = poses.get(paths.mover).expect("mover pose").position;
}

pub(super) fn run(
    wall: bool,
    mode: Mode,
    step: Vec2,
    other: [Vec2; 2],
) -> Result<(Option<Hit>, Vec2)> {
    let mut game = Game::new("Timed paths")
        .tick_rate(1)
        .resource(ResultAt::default())
        .scene(move |scene: &mut Scene| {
            if wall {
                scene.on_enter(|mut level: LevelMut2d<'_>| {
                    level.add_rect(Rect::new(vec2(1.1, -4), vec2(2, 6)), WALL);
                });
            }
            scene.on_enter(|mut entities: Entities<'_>| {
                entities.spawn((Transform2d::ORIGIN, Collider2d::circle(0.1).on(MOVER)));
            });
            scene.rules((carry, advance, record));
        })
        .resource(Paths {
            mover: None,
            other: None,
            step,
            other_end: other[1],
            mode,
        })
        .test()?;
    let mover = game.single::<With<Collider2d>>()?;
    let other_entity = game.spawn((
        Transform2d::at(other[0].x, other[0].y),
        Collider2d::circle(0.1).on(WATCH),
    ))?;
    game.set_resource(Paths {
        mover: Some(mover),
        other: Some(other_entity),
        step,
        other_end: other[1],
        mode,
    })?;
    game.step()?;
    let before = game.digest();
    let result = game.resource::<ResultAt>()?;
    if let Some(hit) = result.hit {
        near_vec(hit.mover_position + hit.remaining_motion, result.endpoint);
        assert_eq!(hit.entity, Some(other_entity));
    }
    game.rewind(1)?;
    assert!(game.replay_next()?);
    assert_eq!(game.digest(), before);
    assert_eq!(game.resource::<ResultAt>()?, result);
    Ok((result.hit, result.endpoint))
}

pub(super) fn near(found: Num, expected: impl Into<Num>) {
    let expected = expected.into();
    assert!(
        (found - expected).abs() <= 0.000_01,
        "found {found:?}, expected {expected:?}"
    );
}
fn near_vec(found: Vec2, expected: Vec2) {
    near(found.x, expected.x);
    near(found.y, expected.y);
}

#[test]
fn the_slide_hits_only_the_watch_on_its_timed_wall_leg() -> Result {
    let step = vec2(3, 3);
    let watch = [vec2(1, 2); 2];
    let (hit, end) = run(true, Mode::Follow, step, watch)?;
    let hit = hit.unwrap();
    near_vec(end, vec2(1, 3));
    assert!(hit.fraction > Num::ONE / 3 && hit.fraction < 1);
    near(hit.mover_position.x, 1);
    near(hit.approach_speed, 3);
    assert!(run(true, Mode::Written, step, watch)?.0.is_none());
    assert!(run(true, Mode::Overwritten, step, watch)?.0.is_none());

    let early = [vec2(-1, 2), vec2(9, 2)];
    let on_time = [vec2(-1, 2), vec2(2, 2)];
    assert!(run(true, Mode::Follow, step, early)?.0.is_none());
    assert!(run(true, Mode::Follow, step, on_time)?.0.is_some());

    let diagonal = [vec2(2, 2); 2];
    let followed = run(false, Mode::Follow, step, diagonal)?;
    assert!(followed.0.is_some());
    assert_eq!(followed, run(false, Mode::Written, step, diagonal)?);
    Ok(())
}

#[test]
fn an_early_stop_keeps_its_rest_for_the_remainder_of_the_tick() -> Result {
    let step = vec2(4, 0);
    let stationary = [vec2(0.7, 0); 2];
    let (hit, end) = run(true, Mode::Follow, step, stationary)?;
    near_vec(end, vec2(1, 0));
    near(hit.unwrap().fraction, 0.125);
    near(
        run(true, Mode::Written, step, stationary)?
            .0
            .unwrap()
            .fraction,
        0.5,
    );

    let late = [vec2(0.75, -3), vec2(0.75, 1)];
    assert!(run(true, Mode::Follow, step, late)?.0.is_none());
    assert!(run(true, Mode::Written, step, late)?.0.is_some());

    let approach = [vec2(1, -4), vec2(1, 1)];
    let hit = run(true, Mode::Follow, step, approach)?.0.unwrap();
    assert!(hit.fraction > 0.75);
    near_vec(hit.mover_position, vec2(1, 0));
    assert_eq!(hit.remaining_motion, Vec2::ZERO);
    near(hit.approach_speed, 5);
    Ok(())
}
