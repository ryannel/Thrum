//! Copies of one shared mesh answer as if each held its own placed triangles.

use std::sync::Arc;

use thrum_core::profile::Number;
use thrum_sim3d::{
    FixedLevel, MeshPlacement, MeshShape, MeshSource, PieceBuilder, RayMode, Shape, SweepGap,
    SweepMode, Vector3,
};

use crate::cases::{n, ratio, v};

/// Numbers that look random and are the same in every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, from: i32, to: i32) -> Number {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let share = i32::try_from(self.0 >> 40 & 0xffff).expect("16 bits");
        n(from) + n(to - from) * ratio(share, 0xffff)
    }

    fn place(&mut self, reach: i32) -> Vector3 {
        Vector3::new(
            self.roll(-reach, reach),
            self.roll(-reach, reach),
            self.roll(-reach, reach),
        )
    }
}

/// A house of two walls with a gap between them and a roof over both.
fn house() -> MeshSource {
    let mut corners = Vec::new();
    let mut triangles = Vec::new();
    for [low, high] in [
        [v(-3, 0, 0), v(-1, 3, 1)],
        [v(1, 0, 0), v(3, 3, 1)],
        [v(-3, 3, 0), v(3, 4, 1)],
    ] {
        let first = u32::try_from(corners.len()).expect("few corners");
        for corner in 0..8 {
            let of = |axis: usize| if corner >> axis & 1 == 0 { low } else { high };
            corners.push(Vector3::new(of(0).x, of(1).y, of(2).z));
        }
        for [a, b, c, d] in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            triangles.push([a, b, c].map(|corner| first + corner));
            triangles.push([a, c, d].map(|corner| first + corner));
        }
    }
    MeshSource::new(corners, triangles).expect("a house")
}

/// The same street of turned, sized and mirrored copies, built each way.
fn streets() -> [FixedLevel; 2] {
    let source = house();
    let shared = Arc::new(MeshShape::new(source.clone()));
    let mut builder = PieceBuilder::default();
    let mut pieces = [Vec::new(), Vec::new()];
    for at in 0..12 {
        let (cos, sin) =
            [(1, 0), (0, 1), (-1, 0), (3, 4)][usize::try_from(at).expect("a place") % 4];
        let by = ratio(1 + at % 3, if at % 4 == 3 { 10 } else { 2 });
        let side = if at % 5 == 0 { -by } else { by };
        let placement = MeshPlacement {
            origin: v(at * 7 - 40, at % 2, at % 3 * 5),
            axes: [
                Vector3::new(side * n(cos), Number::ZERO, -side * n(sin)),
                Vector3::new(Number::ZERO, ratio(3, 2), Number::ZERO),
                Vector3::new(by * n(sin), Number::ZERO, by * n(cos)),
            ],
        };
        pieces[0].push(builder.mesh(0, &source, placement).expect("placed"));
        pieces[1].push(builder.placed(0, &shared, placement).expect("placed"));
    }
    for (own, copy) in pieces[0].iter().zip(&pieces[1]) {
        assert_eq!(own.world_bounds(), copy.world_bounds());
    }
    pieces.map(|pieces| FixedLevel::assemble(&pieces))
}

#[test]
fn copies_of_a_mesh_answer_as_placed_triangles_do() {
    let [own, copies] = streets();
    let mut dice = Dice(7);
    let mut met = [0; 3];
    for _ in 0..400 {
        let from = Vector3::new(dice.roll(-42, 42), dice.roll(-1, 6), dice.roll(-2, 14));
        let motion = dice.place(20);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let counted = own.ray(from, motion, 1, RayMode::All, &mut a).expect("ray");
        let fewer = copies
            .ray(from, motion, 1, RayMode::All, &mut b)
            .expect("ray");
        assert_eq!(a, b);
        assert!(fewer.pair_tests < 180, "{fewer:?} of {counted:?}");
        met[0] += a.len();
        let ball = Shape::Capsule {
            ends: [from, from + v(0, 1, 0)],
            radius: ratio(1, 3),
        };
        let step = motion / n(4);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for (level, out) in [(&own, &mut a), (&copies, &mut b)] {
            level
                .sweep(ball, step, 1, SweepGap::Tolerance, SweepMode::All, out)
                .expect("sweep");
        }
        assert_eq!(a, b);
        met[1] += a.len();
        let (mut a, mut b) = (Vec::new(), Vec::new());
        own.overlap(ball, 1, &mut a).expect("overlap");
        copies.overlap(ball, 1, &mut b).expect("overlap");
        assert_eq!(a, b);
        met[2] += a.len();
        assert_eq!(
            own.ground_height(from.x, from.z, 1),
            copies.ground_height(from.x, from.z, 1)
        );
        // A copy leaves out a triangle whose own box reaches the asked one while no part of it does.
        let mut seen = [Vec::new(), Vec::new()];
        for (level, out) in [&own, &copies].into_iter().zip(&mut seen) {
            level.visit_primitives(from, from + v(5, 5, 5), 1, |id, _| out.push(id));
        }
        let half = ratio(5, 2);
        let asked = Shape::Cuboid {
            center: from + Vector3::new(half, half, half),
            half_edges: Vector3::AXES.map(|axis| axis * half),
        };
        own.overlap(asked, 1, &mut a).expect("overlap");
        assert!(seen[1].iter().all(|id| seen[0].contains(id)));
        assert!(a.iter().all(|met| seen[1].contains(&met.id)), "{from:?}");
    }
    assert!(met.iter().all(|&met| met > 40), "{met:?}");
}

#[test]
fn a_copy_that_is_flat_or_leaves_the_world_is_refused() {
    let shared = Arc::new(MeshShape::new(house()));
    let mut builder = PieceBuilder::default();
    let mut flat = MeshPlacement::IDENTITY;
    flat.axes[1] = Vector3::ZERO;
    assert!(builder.placed(0, &shared, flat).is_err());
    let mut far = MeshPlacement::IDENTITY;
    far.origin = v(32_767, 0, 0);
    assert!(builder.placed(0, &shared, far).is_err());
}

#[test]
fn a_point_is_in_what_is_closed_around_it_and_not_in_a_room() {
    let house = MeshShape::new(house());
    let half = |x: i32, y: i32, z: i32| Vector3::new(ratio(x, 2), ratio(y, 2), ratio(z, 2));
    for (at, inside) in [
        (half(-4, 2, 1), true),
        (half(5, 3, 1), true),
        (half(0, 7, 1), true),
        // In the gap between the walls, over the roof and before a wall.
        (half(0, 2, 1), false),
        (half(0, 9, 1), false),
        (half(-4, 2, 3), false),
    ] {
        assert_eq!(house.holds(at), inside, "{at:?}");
    }
    // On a line through the edges and corners that the triangles of a face share.
    assert!(house.holds(v(-2, 1, 0) + half(0, 1, 1)));
}
