use super::move_support::*;
use thrum_sim3d::PrimitiveId;

fn axis_wall(axis: usize, face: i32) -> Shape {
    let mut size = [n(8); 3];
    size[axis] = ONE;
    block(
        Vector3::AXES[axis] * n(face + 1),
        xyz(size[0], size[1], size[2]),
    )
}

#[test]
fn slide_crease_corner_and_velocity_use_the_supplied_up() {
    let mover = sphere(ZERO, ONE);
    for up in [1, 2] {
        let [x, y, z] = Vector3::AXES;
        let (up_axis, forward_axis) = if up == 1 { (y, z) } else { (z, y) };
        let forward = if up == 1 { 2 } else { 1 };
        let settings = MoveSettings {
            up: up_axis,
            ..MoveSettings::default()
        };
        let requested = (x + up_axis + forward_axis) * n(3);
        for count in 1..=3 {
            let walls = [axis_wall(0, 2), axis_wall(up, 2), axis_wall(forward, 2)];
            let pieces = walls[..count]
                .iter()
                .map(|&wall| piece(0, wall))
                .collect::<Vec<_>>();
            let level = FixedLevel::assemble(&pieces);
            let moved = run(mover, requested, &level, settings);
            println!(
                "{}: {} contacts, {} legs",
                ["slide", "crease", "corner"][count - 1],
                moved.contacts().len(),
                moved.legs().len()
            );
            let tolerance = ratio(1, 64);
            close(moved.end.dot(x), ONE, tolerance);
            close(
                moved.end.dot(up_axis),
                if count > 1 { ONE } else { n(3) },
                tolerance,
            );
            close(
                moved.end.dot(forward_axis),
                if count > 2 { ONE } else { n(3) },
                tolerance,
            );
            assert!(
                moved.blocked && moved.resting.wall.is_some() && moved.resting.floor.is_none(),
                "{moved:?}"
            );
            assert_eq!(moved.resting.ceiling.is_some(), count > 1);
            assert_eq!(moved.velocity.dot(x), Number::ZERO);
            assert_eq!(
                moved.velocity.dot(up_axis),
                if count > 1 { Number::ZERO } else { n(3) }
            );
            assert_eq!(
                moved.velocity.dot(forward_axis),
                if count > 2 { Number::ZERO } else { n(3) }
            );
            assert_eq!(moved.contacts().len(), count);
            assert!(
                moved
                    .contacts()
                    .zip(moved.contacts().skip(1))
                    .all(|(a, b)| a.fraction <= b.fraction)
            );
        }
        let floor = axis_wall(up, 2).translated(-up_axis * n(6));
        let level = FixedLevel::assemble(&[piece(0, floor)]);
        let down = -up_axis * n(4);
        let moved = run(mover, down, &level, settings);
        assert_eq!(moved.velocity, ZERO);
        assert!(moved.resting.floor.is_some() && moved.resting.ceiling.is_none());
        let outgoing = move_shape(mover, down, up_axis, fixed(&level), settings).unwrap();
        assert_eq!(outgoing.velocity, up_axis);
    }
}

#[test]
fn final_wall_uses_skin_and_the_overhang_uses_its_normal() {
    let wall = block(v(2, 0, 0), v(1, 8, 8));
    let level = FixedLevel::assemble(&[piece(0, wall)]);
    for (clearance, expected) in [(ratio(3, 128), true), (ratio(3, 64), false)] {
        let moved = run(
            sphere(x(-clearance), ONE),
            v(0, -3, 0),
            &level,
            MoveSettings::default(),
        );
        assert_eq!(moved.resting.wall.is_some(), expected);
        assert!(moved.resting.floor.is_none() && moved.resting.ceiling.is_none());
        assert_eq!(moved.contacts().len(), 0);
    }
    let overhang = FixedLevel::assemble(&[mesh(
        vec![v(-6, 2, -8), v(6, 5, -8), v(0, 0, 12)],
        vec![[0, 1, 2]],
    )]);
    let moved = run(
        sphere(v(0, -4, 0), ONE),
        v(0, 8, 0),
        &overhang,
        MoveSettings::default(),
    );
    assert_eq!(
        moved.contacts().next().unwrap().surface.class,
        Surface::Ceiling
    );
    assert!(moved.resting.ceiling.is_some());
}

fn ramp(steep: bool) -> FixedLevel {
    let (length, height) = if steep { (6, 8) } else { (8, 6) };
    let plane = mesh(
        vec![
            v(0, 0, -8),
            v(length, height, -8),
            v(length, height, 8),
            v(0, 0, 8),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    );
    FixedLevel::assemble(&[piece(0, block(v(-4, -1, 0), v(4, 1, 8))), plane])
}

#[test]
fn slope_limit_controls_uphill_travel_and_fall_only_ticks_hold_the_floor() {
    let settings = MoveSettings::default();
    let flat = sphere(v(-2, 1, 2), ONE);
    let request = v(6, 0, 0);
    let level = ramp(false);
    let climbed = run(flat, request, &level, settings);
    let floor = climbed.resting.floor.unwrap();
    assert!(
        matches!(
            floor.target,
            MoveTarget::Fixed(PrimitiveId { piece: 1, .. })
        ),
        "{climbed:?}"
    );
    close(floor.normal.y, ratio(4, 5), ratio(1, 128));
    close(climbed.end.x, n(4), ratio(1, 64));

    for (level, settings, cosine) in [
        (
            ramp(false),
            MoveSettings {
                slope_limit: ratio(7, 8),
                ..settings
            },
            ratio(4, 5),
        ),
        (ramp(true), settings, ratio(3, 5)),
    ] {
        let blocked = run(flat, request, &level, settings);
        assert!(blocked.blocked && blocked.end.x < ONE, "{blocked:?}");
        let wall = blocked.resting.wall.unwrap();
        close(wall.normal.y, cosine, ratio(1, 64));
    }
    let original = climbed.end;
    let mut position = original;
    for _ in 0..600 {
        let moved = run(sphere(position, ONE), v(0, -1, 0), &level, settings);
        position = moved.end;
        assert!(moved.resting.floor.is_some());
    }
    assert_eq!(position, original);

    let airborne = run(sphere(v(3, 8, 2), ONE), v(0, -6, 0), &ramp(true), settings);
    assert_eq!(
        airborne.contacts().next().unwrap().surface.class,
        Surface::Wall
    );
    assert!(airborne.end.x < n(2), "{airborne:?}");
}
