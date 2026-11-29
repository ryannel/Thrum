use super::move_support::*;
use thrum_sim3d::{PrimitiveId, distance, overlap};

pub(crate) fn stair_move(height: Number, allowance: Number, ceiling: bool) -> MoveResult {
    let (level, shapes) = stair(height, ceiling);
    let start = xyz(-ONE, half(), Number::ZERO);
    let mover = cube(start, half());
    let moved = run(
        mover,
        v(2, 0, 0),
        &level,
        MoveSettings {
            step_height: allowance,
            ..MoveSettings::default()
        },
    );
    for leg in moved.legs() {
        let pose = mover.translated(leg.end - start);
        for shape in &shapes[..2 + usize::from(ceiling)] {
            assert!(
                !overlap(pose, *shape).expect("valid fixture"),
                "{leg:?}: {shape:?}"
            );
        }
    }
    moved
}

#[test]
fn step_height_scales_the_trial_and_headroom_is_required() {
    let low = ratio(29, 64);
    let high = ratio(35, 64);
    let climbed = stair_move(low, half(), false);
    println!(
        "{}: {} contacts, {} legs",
        "climbed step",
        climbed.contacts().len(),
        climbed.legs().len()
    );
    assert!(!climbed.blocked);
    assert!(climbed.end.x >= ONE);
    assert_eq!(
        climbed.resting.floor.expect("valid fixture").target,
        MoveTarget::Fixed(PrimitiveId {
            piece: 1,
            triangle: None
        })
    );
    assert!(climbed.resting.wall.is_none() && climbed.resting.ceiling.is_none());
    assert_eq!(climbed.legs().len(), 4);
    for (height, allowance, ceiling) in [
        (low, ratio(13, 32), false),
        (high, half(), false),
        (low, Number::ZERO, false),
        (low, half(), true),
    ] {
        let stopped = stair_move(height, allowance, ceiling);
        println!(
            "{}: {} contacts, {} legs",
            "refused step",
            stopped.contacts().len(),
            stopped.legs().len()
        );
        assert!(stopped.blocked && stopped.end.x < Number::ZERO);
        close(stopped.end.y, half(), ratio(1, 64));
        assert_eq!(
            stopped.resting.floor.expect("valid fixture").target,
            MoveTarget::Fixed(PrimitiveId {
                piece: 0,
                triangle: None
            })
        );
        assert!(stopped.resting.wall.is_some() && stopped.resting.ceiling.is_none());
        assert!(stopped.contacts().all(|contact| contact.surface.target
            == MoveTarget::Fixed(PrimitiveId {
                piece: 1,
                triangle: None
            })));
        assert!(
            stopped
                .legs()
                .iter()
                .all(|leg| (leg.end.y - leg.start.y).abs() <= ratio(1, 64))
        );
    }
}

pub(crate) fn snap_move(
    gap: Number,
    allowance: Number,
    airborne: bool,
    jumping: bool,
) -> MoveResult {
    // Start at the ride so the pre-snap gap, measured at the last travelled pose, is exact.
    let ride = ratio(3, 256);
    let floor = block(v(-4, -1, 0), v(4, 1, 5));
    let descending = block(xyz(n(4), -ONE + ride - gap, Number::ZERO), v(4, 1, 5));
    let level = FixedLevel::assemble(&[piece(0, floor), piece(0, descending)]);
    let start = xyz(
        -ONE,
        half() + if airborne { ratio(1, 8) } else { ride },
        Number::ZERO,
    );
    let mover = cube(start, half());
    let travel = if jumping {
        xyz(n(2), ratio(1, 8), Number::ZERO)
    } else {
        v(2, 0, 0)
    };
    let moved = run(
        mover,
        travel,
        &level,
        MoveSettings {
            snap_distance: allowance,
            ..MoveSettings::default()
        },
    );
    for leg in moved.legs() {
        for shape in [floor, descending] {
            assert!(
                distance(mover.translated(leg.end - start), shape).expect("valid fixture")
                    > Number::ZERO
            );
        }
    }
    moved
}

#[test]
fn snap_uses_the_requested_distance_only_from_a_grounded_nonjump() {
    let low = ratio(29, 64);
    let high = ratio(35, 64);
    let snapped = snap_move(low, half(), false, false);
    println!(
        "{}: {} contacts, {} legs",
        "downhill snap",
        snapped.contacts().len(),
        snapped.legs().len()
    );
    assert!(!snapped.blocked);
    assert_eq!(
        snapped.resting.floor.expect("valid fixture").target,
        MoveTarget::Fixed(PrimitiveId {
            piece: 1,
            triangle: None
        })
    );
    assert!(snapped.resting.wall.is_none() && snapped.resting.ceiling.is_none());
    assert_eq!(snapped.legs().len(), 2);
    assert!(snapped.legs()[1].end.y < snapped.legs()[1].start.y);
    for (gap, allowance, airborne, jumping) in [
        (low, ratio(13, 32), false, false),
        (high, half(), false, false),
        (low, half(), true, false),
        (low, half(), false, true),
    ] {
        let refused = snap_move(gap, allowance, airborne, jumping);
        assert!(
            refused.resting.floor.is_none()
                && refused.resting.wall.is_none()
                && refused.resting.ceiling.is_none()
        );
        assert_eq!(refused.legs().len(), 1);
        assert!(refused.legs()[0].end.y >= refused.legs()[0].start.y);
    }
}
