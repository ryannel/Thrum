use super::move_support::*;
use thrum_sim3d::{DOMAIN_BOUND, MAX_MOVE_CONTACTS, MAX_MOVE_MOTION, QueryError};

#[test]
fn requested_length_and_requested_end_are_checked() {
    let empty = MoveScene::default();
    let unit = sphere(ZERO, ONE);
    let bound = n(MAX_MOVE_MOTION);
    let run = |shape, motion| move_shape(shape, motion, ZERO, empty, MoveSettings::default());
    assert_eq!(run(unit, x(bound)).unwrap().end, x(bound));
    assert_eq!(
        run(unit, x(bound + ONE)).unwrap_err(),
        QueryError::HalfGapMotionTooLong
    );
    assert_eq!(
        run(sphere(x(n(DOMAIN_BOUND) - ONE), ONE), x(ONE)).unwrap_err(),
        QueryError::MotionOutsideDomain
    );
}

#[test]
fn overflowing_initial_contacts_keep_the_first_identities_and_a_full_rest() {
    let shape = sphere(ZERO, ONE);
    let pieces = vec![piece(0, cube(ZERO, ONE)); MAX_MOVE_CONTACTS + 5];
    let level = FixedLevel::assemble(&pieces);
    let others = index(&[shape; MAX_MOVE_CONTACTS + 4]);
    let indexes = [MoveIndex {
        index: &others,
        omit: None,
    }];
    let scene = MoveScene {
        fixed: Some((&level, 1)),
        indexes: &indexes,
    };
    let run = || move_shape(shape, ZERO, ZERO, scene, MoveSettings::default()).unwrap();
    let first = run();
    let second = run();
    assert_eq!(first.contacts().len(), MAX_MOVE_CONTACTS);
    assert!(first.contacts().eq(second.contacts()));
    for (piece, contact) in first.contacts().enumerate() {
        assert_eq!(
            contact.surface.target,
            MoveTarget::Fixed(thrum_sim3d::PrimitiveId {
                piece,
                triangle: None
            })
        );
        assert!(contact.depth > ONE);
    }
    assert_eq!(first.legs().len(), 1);
    let leg = first.legs()[0];
    assert_eq!(
        (leg.start, leg.end, leg.start_time, leg.end_time),
        (ZERO, ZERO, Number::ZERO, ONE)
    );
}
