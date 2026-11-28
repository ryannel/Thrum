use thrum::prelude::*;

#[derive(Resource, Default)]
struct Paths {
    mover: Option<Entity>,
    struck: Option<Entity>,
    mover_to: Vec2,
    struck_to: Vec2,
}

#[derive(Resource, Default)]
struct Contact(Option<Hit>);

#[expect(clippy::needless_pass_by_value, reason = "rules receive Res by value")]
fn move_circles(paths: Res<'_, Paths>, mut poses: Query<'_, &mut Transform2d>) {
    for (entity, end) in [
        (paths.mover, paths.mover_to),
        (paths.struck, paths.struck_to),
    ] {
        poses
            .get_mut(entity.expect("fixture entity"))
            .expect("fixture pose")
            .position = end;
    }
}

#[expect(clippy::needless_pass_by_value, reason = "rules receive Res by value")]
fn record(paths: Res<'_, Paths>, space: Space2d<'_>, mut hit: ResMut<'_, Contact>) {
    hit.0 = space
        .motion_of(paths.mover.expect("fixture mover"))
        .sweep()
        .first_hit();
}

fn sweep(mover: [Vec2; 2], struck: [Vec2; 2]) -> Result<Hit> {
    let mut game = Game::new("straight legs")
        .resource(Paths::default())
        .resource(Contact::default())
        .scene(|scene: &mut Scene| {
            scene.space2d(Space2d::cells(4));
            scene.rules((move_circles, record));
        })
        .test()?;
    let [from, to] = mover;
    let player = game.spawn((Transform2d::at(from.x, from.y), Collider2d::circle(1)))?;
    let [start, end] = struck;
    let other = game.spawn((Transform2d::at(start.x, start.y), Collider2d::circle(1)))?;
    game.set_resource(Paths {
        mover: Some(player),
        struck: Some(other),
        mover_to: to,
        struck_to: end,
    })?;
    game.step()?;
    let hit = game.resource::<Contact>()?.0.expect("contact");
    let digest = game.digest();
    game.rewind(1)?;
    game.step()?;
    assert_eq!(game.digest(), digest);
    assert_eq!(game.resource::<Contact>()?.0, Some(hit));
    Ok(hit)
}

const TOLERANCE: Num = num(1.0 / 1_048_576.0);

#[test]
fn contacts_follow_both_paths_and_report_closing_speed() -> Result {
    let mover = [vec2(-4, 0), vec2(4, 0)];
    for struck in [[Vec2::ZERO; 2], [vec2(1, 0), vec2(-1, 0)]] {
        let hit = sweep(mover, struck)?;
        assert!(hit.fraction > 0 && hit.fraction < 1);
        assert_eq!(hit.mover_position, mover[0].lerp(mover[1], hit.fraction));
        let struck_at_hit = struck[0].lerp(struck[1], hit.fraction);
        assert!((hit.mover_position.distance(struck_at_hit) - 2).abs() <= TOLERANCE);
        assert_eq!(hit.mover_position + hit.remaining_motion, mover[1]);
        assert_eq!(hit.depth, 0);
        assert!(hit.approach_speed > 0);
    }

    let up = [vec2(0, 2), vec2(0, 3)];
    let going_up_twice = sweep(up, [Vec2::ZERO, vec2(0, 2)])?;
    let still = sweep(up, [Vec2::ZERO; 2])?;
    let going_up_together = sweep(up, [Vec2::ZERO, vec2(0, 1)])?;
    assert!(going_up_twice.approach_speed > 0);
    assert!((still.approach_speed + 60).abs() <= 0.06);
    assert_eq!(going_up_together.approach_speed, 0);
    for hit in [going_up_twice, still, going_up_together] {
        assert!(hit.remaining_motion.dot(hit.normal) > 0);
    }
    Ok(())
}

#[test]
fn starting_contact_and_penetration_hold_towards_or_away() -> Result {
    for from in [vec2(2, 0), vec2(1, 0), vec2(1, 1)] {
        let a = sweep([from, Vec2::ZERO], [Vec2::ZERO; 2])?;
        let b = sweep([from, from * 2], [Vec2::ZERO; 2])?;
        assert_eq!(a.fraction, 0);
        assert_eq!(b.fraction, 0);
        assert_eq!(a.mover_position, from);
        assert_eq!(a.mover_position, b.mover_position);
        assert_eq!(a.normal, b.normal);
        assert_eq!(a.depth, b.depth);
        assert_eq!(a.remaining_motion, -from);
        assert_eq!(b.remaining_motion, from);
        let clear = a.mover_position + a.normal * a.depth;
        assert!((clear.length() - 2).abs() <= TOLERANCE * 2);
        let contact = sweep([clear, clear * 2], [Vec2::ZERO; 2])?;
        assert_eq!(contact.fraction, 0);
        assert_eq!(contact.depth, 0);
        if from.y == 0 {
            assert_eq!(a.depth, 2 - from.x.to_i32());
            assert_eq!(a.normal, vec2(1, 0));
            assert_eq!(clear, vec2(2, 0));
        } else {
            assert!((a.depth - (Num::from(2) - num(2.0).sqrt())).abs() <= TOLERANCE);
        }
    }
    Ok(())
}

#[test]
fn explicit_circle_sweep_reports_mover_centre_and_its_remaining_path() -> Result {
    #[derive(Resource, Default)]
    struct Results([Option<Hit>; 3]);

    fn check(space: Space2d<'_>, mut results: ResMut<'_, Results>) {
        let end = vec2(6, 0);
        let cases = [(vec2(-3, 0), 0), (vec2(2, 0), 0), (vec2(1, 0), 1)];
        for ((from, expected_depth), recorded) in cases.into_iter().zip(&mut results.0) {
            let hit = space
                .sweep_circle(from, end, 1)
                .first_hit()
                .expect("contact");
            assert_eq!(hit.depth, expected_depth);
            assert_eq!(hit.mover_position + hit.remaining_motion, end);
            if from.x < 0 {
                assert!(hit.fraction > 0);
                assert_eq!(hit.mover_position.distance(hit.point), 1);
            } else {
                assert_eq!(hit.fraction, 0);
                assert_eq!(hit.mover_position, from);
            }
            *recorded = Some(hit);
        }
    }

    let mut game = Game::new("explicit sweep")
        .resource(Results::default())
        .scene(|scene: &mut Scene| {
            scene.space2d(Space2d::cells(4));
            scene.rules(check);
        })
        .test()?;
    game.spawn((Transform2d::ORIGIN, Collider2d::circle(1)))?;
    game.step()?;
    let results = game.resource::<Results>()?;
    game.rewind(1)?;
    game.step()?;
    assert_eq!(game.resource::<Results>()?, results);
    Ok(())
}

#[test]
fn a_stomp_uses_the_remaining_motion_to_leave_the_target_clear() -> Result {
    #[expect(clippy::needless_pass_by_value, reason = "rules receive Res by value")]
    fn bounce(paths: Res<'_, Paths>, space: Space2d<'_>, mut poses: Query<'_, &mut Transform2d>) {
        let hero = paths.mover.expect("fixture hero");
        let hit = space.motion_of(hero).sweep().first_hit().expect("stomp");
        assert!(hit.approach_speed > 0);
        poses.get_mut(hero).expect("hero pose").position =
            hit.mover_position + vec2(0, hit.remaining_motion.length());
    }
    let mut game = Game::new("stomp")
        .resource(Paths::default())
        .scene(|scene: &mut Scene| {
            scene.space2d(Space2d::cells(4));
            scene.rules((move_circles, bounce));
        })
        .test()?;
    let hero = game.spawn((Transform2d::at(0, 4), Collider2d::circle(1)))?;
    let watch = game.spawn((Transform2d::ORIGIN, Collider2d::circle(1)))?;
    game.set_resource(Paths {
        mover: Some(hero),
        struck: Some(watch),
        ..Paths::default()
    })?;
    game.step()?;
    assert_eq!(game.get::<Transform2d>(hero)?.position, vec2(0, 4));
    let digest = game.digest();
    game.rewind(1)?;
    game.step()?;
    assert_eq!(game.digest(), digest);
    Ok(())
}
