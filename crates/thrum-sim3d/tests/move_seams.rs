use super::move_support::*;
use thrum_sim3d::{PrimitiveId, distance};

#[test]
fn level_box_and_mesh_seams_keep_full_forward_travel_in_both_frames() {
    for offset in [ZERO, v(32_720, 32_720, 32_720)] {
        let start = offset + xyz(-ONE, half(), Number::ZERO);
        let mover = cube(start, half());
        let a = block(offset + v(-4, -1, 0), v(4, 1, 4));
        let b = block(offset + v(4, -1, 0), v(4, 1, 4));
        let boxes = FixedLevel::assemble(&[piece(0, a), piece(0, b)]);
        let moved = run(mover, v(2, 0, 0), &boxes, MoveSettings::default());
        assert!(!moved.blocked, "{moved:?}");
        assert_eq!(moved.end.x, offset.x + ONE);
        assert_eq!(moved.legs().len(), 1);
        assert_eq!(
            moved.resting.floor.unwrap().target,
            MoveTarget::Fixed(PrimitiveId {
                piece: 1,
                triangle: None
            })
        );
        let raised = b.translated(xyz(Number::ZERO, ratio(1, 32), Number::ZERO));
        let lip = FixedLevel::assemble(&[piece(0, a), piece(0, raised)]);
        let moved = run(mover, v(2, 0, 0), &lip, MoveSettings::default());
        assert!(moved.blocked && moved.end.x < offset.x);

        let corners =
            [v(-4, 0, -4), v(4, 0, -4), v(4, 0, 4), v(-4, 0, 4)].map(|corner| corner + offset);
        let mesh = FixedLevel::assemble(&[mesh(corners.to_vec(), vec![[0, 1, 2], [0, 2, 3]])]);
        let moved = run(mover, v(2, 0, 0), &mesh, MoveSettings::default());
        assert!(
            !moved.blocked && moved.end.x == offset.x + ONE && moved.legs().len() == 1,
            "{moved:?}"
        );
        assert_eq!(
            moved.resting.floor.unwrap().target,
            MoveTarget::Fixed(PrimitiveId {
                piece: 0,
                triangle: Some(0)
            })
        );
    }
}

#[test]
fn narrowed_passage_cannot_set_the_mover_into_the_opposing_face() {
    let start = xyz(-ONE, half(), Number::ZERO);
    let mover = cube(start, half());
    let first = block(v(-4, -1, 0), v(4, 1, 5));
    let next = block(v(4, -1, 0), v(4, 1, 5));
    for (gap, clears) in [(ratio(1, 32), true), (ratio(1, 256), false)] {
        let ceiling = block(xyz(Number::ZERO, n(2) + gap, Number::ZERO), v(8, 1, 5));
        let level = FixedLevel::assemble(&[piece(0, first), piece(0, next), piece(0, ceiling)]);
        let moved = run(mover, v(2, 0, 0), &level, MoveSettings::default());
        assert_eq!(!moved.blocked, clears);
        assert!(distance(mover.translated(moved.end - start), ceiling).unwrap() > Number::ZERO);
    }
}
