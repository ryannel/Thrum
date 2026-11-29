use super::move_support::*;
use thrum_sim3d::{depth, distance};

fn depths_never_increase(mover: Shape, target: Shape, moved: &MoveResult) {
    let original = moved.legs()[0].start;
    for leg in moved.legs() {
        let before = depth(mover.translated(leg.start - original), target)
            .expect("valid fixture")
            .depth;
        let after = depth(mover.translated(leg.end - original), target)
            .expect("valid fixture")
            .depth;
        assert!(after <= before, "{before:?} -> {after:?}");
    }
}

#[test]
fn initial_depth_uses_the_exit_direction_but_does_not_depenetrate() {
    let mover = sphere(ZERO, ONE);
    let struck = sphere(v(1, 0, 0), ONE);
    let targets = index(&[struck]);
    let indexes = [MoveIndex {
        index: &targets,
        omit: None,
    }];
    let run = |motion| {
        move_shape(
            mover,
            motion,
            motion,
            MoveScene {
                fixed: None,
                indexes: &indexes,
            },
            MoveSettings::default(),
        )
        .expect("valid fixture")
    };
    for motion in [ZERO, v(3, 0, 0), v(-2, 0, 0)] {
        let moved = run(motion);
        let hit = moved.contacts().next().expect("valid fixture");
        assert_eq!(
            (
                hit.depth,
                hit.surface.normal,
                hit.mover_position,
                hit.fraction
            ),
            (ONE, v(-1, 0, 0), ZERO, Number::ZERO)
        );
        if motion.x < Number::ZERO {
            assert_eq!(moved.end, motion);
            assert_eq!(
                depth(mover.translated(motion), struck)
                    .expect("valid fixture")
                    .depth,
                Number::ZERO
            );
        } else {
            assert_eq!(moved.end, ZERO);
            assert_eq!(moved.legs().len(), 1);
        }
        depths_never_increase(mover, struck, &moved);
    }
    let targets = index(&[mover]);
    let indexes = [MoveIndex {
        index: &targets,
        omit: None,
    }];
    let away = -depth(mover, mover).expect("valid fixture").normal * n(3);
    let moved = move_shape(
        mover,
        away,
        away,
        MoveScene {
            fixed: None,
            indexes: &indexes,
        },
        MoveSettings::default(),
    )
    .expect("valid fixture");
    assert_eq!(moved.end, away);
    depths_never_increase(mover, mover, &moved);

    let wide = block(v(5, 0, 0), v(5, 4, 4));
    let level = FixedLevel::assemble(&[piece(0, wide)]);
    assert_eq!(depth(mover, wide).expect("valid fixture").depth, ONE);
    let moved = super::move_support::run(mover, v(12, 0, 0), &level, MoveSettings::default());
    assert_eq!(moved.end, ZERO);
    depths_never_increase(mover, wide, &moved);
}

#[test]
fn contact_and_ride_clearance_clip_only_inward_motion() {
    let wall = block(v(2, 0, 0), v(1, 8, 8));
    let level = FixedLevel::assemble(&[piece(0, wall)]);
    for clearance in [Number::ZERO, ratio(3, 256)] {
        let start = x(-clearance);
        let mover = sphere(start, ONE);
        let moved = run(mover, v(1, 0, 0), &level, MoveSettings::default());
        let contact = moved.contacts().next().expect("valid fixture");
        assert_eq!(
            (
                contact.depth,
                contact.fraction,
                contact.mover_position,
                contact.motion_left
            ),
            (Number::ZERO, Number::ZERO, start, v(1, 0, 0))
        );
        assert_eq!(moved.legs().len(), 1);
        let leg = moved.legs()[0];
        assert_eq!(
            (leg.start, leg.end, leg.start_time, leg.end_time),
            (start, start, Number::ZERO, ONE)
        );

        let outward = run(mover, v(-1, 0, 0), &level, MoveSettings::default());
        assert!(!outward.blocked && outward.contacts().len() == 0);
        assert_eq!(outward.end, start + v(-1, 0, 0));

        let tangent = run(mover, v(0, 0, 2), &level, MoveSettings::default());
        assert!(!tangent.blocked && tangent.contacts().len() == 0);
        assert!(tangent.resting.wall.is_some());
        assert_eq!(tangent.end.z, n(2));
        assert!(distance(sphere(tangent.end, ONE), wall).expect("valid fixture") <= ratio(1, 64));
    }
}
