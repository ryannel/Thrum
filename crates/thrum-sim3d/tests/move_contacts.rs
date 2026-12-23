use super::move_support::*;
use thrum_sim3d::{PrimitiveId, SweepGap, distance, sweep};

fn thin(face: i32) -> Shape {
    block(x(n(face) + ratio(1, 16)), xyz(ratio(1, 16), n(4), n(4)))
}

#[test]
fn three_movers_do_not_tunnel_through_fixed_and_indexed_obstructions() {
    let wall = thin(3);
    let level = FixedLevel::assemble(&[piece(0, wall)]);
    let first = index(&[wall]);
    let second = index(&[thin(6)]);
    let first = MoveIndex {
        index: &first,
        omit: &[],
    };
    let second = MoveIndex {
        index: &second,
        omit: &[],
    };
    let sources = [first, second];
    for scene in [
        fixed(&level),
        MoveScene {
            fixed: None,
            indexes: &sources[..1],
        },
        MoveScene {
            fixed: Some((&level, 1)),
            indexes: &sources,
        },
    ] {
        for mover in [
            sphere(ZERO, ONE),
            capsule([ZERO, v(0, 1, 0)], half()),
            cube(ZERO, half()),
        ] {
            assert!(distance(mover.translated(v(8, 0, 0)), wall).unwrap() > ONE);
            let moved = move_shape(
                mover,
                v(8, 0, 0),
                v(8, 0, 0),
                scene,
                MoveSettings::default(),
            )
            .unwrap();
            assert!(moved.blocked);
            assert!(moved.end.x < n(3));
            let gap = distance(mover.translated(moved.end), wall).unwrap();
            assert!(gap > Number::ZERO && gap <= ratio(1, 128), "{gap:?}");
        }
    }
}

#[test]
fn earliest_fraction_competes_across_sources_and_exclusions() {
    let motion = v(8, 0, 0);
    let mover = sphere(ZERO, ONE);
    for fixed_nearer in [true, false] {
        let (fixed_x, indexed_x) = if fixed_nearer { (3, 6) } else { (6, 3) };
        let level = FixedLevel::assemble(&[piece(4, thin(fixed_x))]);
        let indexed = index(&[thin(indexed_x)]);
        for omit_near in [false, true] {
            let indexes = [MoveIndex {
                index: &indexed,
                omit: if !fixed_nearer && omit_near {
                    &[0]
                } else {
                    &[]
                },
            }];
            let layers = if fixed_nearer && omit_near { 1 } else { 1 << 4 };
            let target = if fixed_nearer == omit_near {
                MoveTarget::Indexed { index: 0, slot: 0 }
            } else {
                MoveTarget::Fixed(PrimitiveId {
                    piece: 0,
                    triangle: None,
                })
            };
            let wall = thin(if omit_near { 6 } else { 3 });
            let expected = sweep(mover, motion, wall, SweepGap::HalfTolerance)
                .unwrap()
                .unwrap();
            let moved = move_shape(
                mover,
                motion,
                motion,
                MoveScene {
                    fixed: Some((&level, layers)),
                    indexes: &indexes,
                },
                MoveSettings::default(),
            )
            .unwrap();
            let first = moved.contacts().next().unwrap();
            assert_eq!(first.surface.target, target);
            assert_eq!(first.surface.class, Surface::Wall);
            assert_eq!(first.surface.normal, expected.normal);
            assert_eq!(first.surface.point, expected.point);
            assert_eq!(first.depth, expected.depth);
            assert_eq!(first.mover_position, motion * expected.fraction);
            assert_eq!(first.fraction, expected.fraction);
            assert_eq!(first.motion_left, motion * (ONE - expected.fraction));
            let gap = distance(mover.translated(moved.end), wall).unwrap();
            assert!(gap > Number::ZERO && gap <= ratio(1, 128));
        }
    }
    let near = index(&[thin(3)]);
    let far = index(&[thin(6)]);
    let indexes = [
        MoveIndex {
            index: &near,
            omit: &[0],
        },
        MoveIndex {
            index: &far,
            omit: &[],
        },
    ];
    let moved = move_shape(
        mover,
        motion,
        motion,
        MoveScene {
            fixed: None,
            indexes: &indexes,
        },
        MoveSettings::default(),
    )
    .unwrap();
    assert_eq!(
        moved.contacts().next().unwrap().surface.target,
        MoveTarget::Indexed { index: 1, slot: 0 }
    );
}

#[test]
fn tilted_triangle_keeps_the_turned_cuboids_face_witness() {
    let [a, b, c] = [v(1, 2, 5), v(40, -20, 0), v(100, 200, -100)].map(|axis| axis / n(8));
    let tolerance = ratio(1, 64);
    for translation in [ZERO, v(32_720, 32_720, 32_720)] {
        let corners = [b, c, -(b + c)].map(|corner| translation + corner);
        let mover = box_at(translation + a * n(4), [a, b, c]);
        let motion = -a * n(8);
        let surface = Shape::Triangle { corners };
        let level = FixedLevel::assemble(&[mesh(corners.to_vec(), vec![[0, 1, 2]])]);
        let moved = run(mover, motion, &level, MoveSettings::default());
        let contact = moved.contacts().next().unwrap();
        let cast = sweep(mover, motion, surface, SweepGap::HalfTolerance)
            .unwrap()
            .unwrap();
        let normal = a / a.length();
        assert_eq!(
            contact.surface.target,
            MoveTarget::Fixed(PrimitiveId {
                piece: 0,
                triangle: Some(0)
            })
        );
        assert_eq!(contact.surface.point, cast.point);
        near(contact.surface.normal, normal, ratio(1, 128));
        close(
            (contact.surface.point - translation).dot(normal),
            Number::ZERO,
            tolerance,
        );
        assert!(
            distance(sphere(contact.surface.point, Number::ZERO), surface).unwrap() <= tolerance
        );
        close(contact.fraction, ratio(3, 8), tolerance / motion.length());
    }
}
