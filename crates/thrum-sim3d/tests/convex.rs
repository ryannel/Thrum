//! Hulls against the shapes that are known to be right.

#![allow(
    clippy::disallowed_methods,
    reason = "what is expected is worked out in plain floats, beside the numbers under test"
)]

use thrum_core::profile::Number as N;
use thrum_sim3d::{
    ConvexHull, HullError, PartShape, Shape, SweepGap, UnitTurn, Vector3, contact_manifold, depth,
    distance, face_contact_manifold, ray, sweep,
};

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(N::literal(x), N::literal(y), N::literal(z))
}

fn f(value: N) -> f32 {
    f32::from_bits(value.to_bits())
}

const CUBE: [[u8; 4]; 6] = [
    [1, 3, 7, 5],
    [0, 4, 6, 2],
    [2, 6, 7, 3],
    [0, 1, 5, 4],
    [4, 5, 7, 6],
    [0, 2, 3, 1],
];

fn cube(at: Vector3, half: [f32; 3]) -> &'static ConvexHull {
    let corners: Vec<_> = (0..8)
        .map(|corner| {
            let side = |axis: usize| {
                if corner >> axis & 1 == 0 {
                    -half[axis]
                } else {
                    half[axis]
                }
            };
            at + v(side(0), side(1), side(2))
        })
        .collect();
    ConvexHull::keep(&corners, &CUBE.map(Vec::from)).expect("a cube")
}

/// A drum on its end: `sides` corners round each lid.
fn drum(sides: u8, radius: f32, half: f32) -> &'static ConvexHull {
    let mut corners = Vec::new();
    for height in [-half, half] {
        for side in 0..sides {
            let (sin, cos) = (f32::from(side) * std::f32::consts::TAU / f32::from(sides)).sin_cos();
            corners.push(v(cos * radius, height, -sin * radius));
        }
    }
    let mut faces = vec![
        (0..sides).rev().collect::<Vec<_>>(),
        (sides..2 * sides).collect(),
    ];
    faces.extend((0..sides).map(|side| {
        let next = (side + 1) % sides;
        vec![side, next, next + sides, side + sides]
    }));
    ConvexHull::keep(&corners, &faces).expect("a drum")
}

/// Turns and places that a small generator picks.
struct Dice(u32);

impl Dice {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / 8_388_608.0 - 1.0
    }

    fn point(&mut self, far: f32) -> Vector3 {
        v(self.next() * far, self.next() * far, self.next() * far)
    }

    fn turn(&mut self) -> UnitTurn {
        let [w, x, y, z] = [0; 4].map(|_| N::literal(self.next()));
        UnitTurn::new(w, x, y, z).expect("a turn")
    }
}

fn close(a: Vector3, b: Vector3, within: f32) -> bool {
    f((a - b).length()) <= within
}

#[test]
fn a_hull_knows_its_middle_and_its_mass_wherever_it_was_drawn() {
    let hull = cube(v(10.0, -3.0, 4.0), [0.5, 1.0, 1.5]);
    assert!(close(hull.middle(), v(10.0, -3.0, 4.0), 1e-5));
    let one = v(1.0, 1.0, 1.0);
    assert!((f(hull.volume(one)) - 6.0).abs() < 1e-4);
    // A solid box: a third of its half length squared, for each unit of mass.
    let moments = hull.moments(one).map(f);
    for (moment, half) in moments.iter().zip([0.5_f32, 1.0, 1.5]) {
        assert!(
            (moment - 6.0 * half * half / 3.0).abs() < 1e-3,
            "{moments:?}"
        );
    }
    assert!(moments[3..].iter().all(|product| product.abs() < 1e-4));
    let twice = hull.moments(v(2.0, 1.0, 1.0)).map(f);
    assert!((twice[0] - moments[0] * 8.0).abs() < 1e-3);
    assert_eq!(ConvexHull::find(hull.id()), Some(hull));
}

#[test]
fn faces_that_do_not_close_are_no_hull() {
    let corners = [
        v(0.0, 0.0, 0.0),
        v(1.0, 0.0, 0.0),
        v(0.0, 1.0, 0.0),
        v(0.0, 0.0, 1.0),
    ];
    let mut faces = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]].map(Vec::from);
    ConvexHull::keep(&corners, &faces).expect("a cube");
    assert_eq!(
        ConvexHull::keep(&corners[..3], &faces),
        Err(HullError::Corners)
    );
    faces[3] = vec![1, 2, 9];
    assert_eq!(ConvexHull::keep(&corners, &faces), Err(HullError::Face));
    faces[3] = vec![3, 2, 1];
    assert_eq!(ConvexHull::keep(&corners, &faces), Err(HullError::Open));
    let inside_out = [[1, 2, 0], [3, 1, 0], [2, 3, 0], [3, 2, 1]].map(Vec::from);
    assert_eq!(
        ConvexHull::keep(&corners, &inside_out),
        Err(HullError::Open)
    );
}

/// A hull that is a box answers every question as the box does.
#[test]
fn a_hull_that_is_a_box_meets_what_the_box_meets() {
    let half = [0.5, 1.0, 0.75];
    let (hull, size) = (cube(Vector3::ZERO, half), v(1.0, 1.0, 1.0));
    let mut dice = Dice(7);
    let (mut met, mut missed, mut shorter) = ([0; 2], 0, 0);
    for round in 0..3_000 {
        let (at, turn) = (dice.point(2.0), dice.turn());
        let own = PartShape::Hull { hull, size }.place(at, turn);
        let half_extents = v(half[0], half[1], half[2]);
        let same = PartShape::Cuboid { half_extents }.place(at, turn);
        let other = match round % 4 {
            0 => Shape::Sphere {
                center: dice.point(1.0),
                radius: N::literal(0.3),
            },
            1 => Shape::Capsule {
                ends: [dice.point(1.0), dice.point(1.0)],
                radius: N::literal(0.25),
            },
            2 => Shape::Triangle {
                corners: [dice.point(2.0), dice.point(2.0), dice.point(2.0)],
            },
            _ => PartShape::Cuboid {
                half_extents: v(0.7, 0.3, 0.5),
            }
            .place(dice.point(1.0), dice.turn()),
        };
        let [gap, known] = [own, same].map(|shape| f(distance(other, shape).unwrap()));
        // The closest points that were found are points of the two, so the way between them is never
        // too short.
        assert!(gap < known + 2e-3, "{round}: {gap} is not {known}");
        shorter += usize::from(gap < known - 2e-3);
        let [deep, known_deep] = [own, same].map(|shape| depth(other, shape).unwrap());
        if known == 0.0 && gap == 0.0 {
            met[0] += 1;
            let [deep, known] = [deep, known_deep].map(|way| f(way.depth));
            assert!(deep > known - 4e-3, "{round}: {deep} deep, not {known}");
            shorter += usize::from(deep > known + 4e-3);
        }
        if !matches!(other, Shape::Triangle { .. }) {
            let motion = dice.point(4.0);
            let hits = [own, same].map(|shape| {
                let hit = sweep(other, motion, shape, SweepGap::Tolerance).unwrap()?;
                let stopped = other.translated(motion * hit.fraction);
                assert!(
                    f(distance(stopped, shape).unwrap()) <= 0.0157,
                    "{round}: {hit:?}"
                );
                Some(hit)
            });
            missed += usize::from(hits[0].is_none() && hits[1].is_some());
        }
        let start = dice.point(4.0);
        let motion = (at + dice.point(0.9) - start) * N::literal(1.0 + dice.next());
        let [own, same] = [own, same].map(|shape| ray(start, motion, shape).unwrap());
        assert_eq!(
            own.is_some(),
            same.is_some(),
            "{round}: {own:?} is not {same:?}"
        );
        if let (Some(own), Some(same)) = (own, same) {
            met[1] += 1;
            assert!((f(own.fraction) - f(same.fraction)).abs() < 1e-4);
            assert!(
                close(own.normal, same.normal, 1e-3),
                "{own:?} is not {same:?}"
            );
        }
    }
    assert!(met.iter().all(|&met| met > 500), "{met:?}");
    // One that passes by a hair may be called either way.
    assert!(missed < 2 && shorter < 3, "{missed}, {shorter}");
}

#[test]
fn a_hull_that_is_a_box_stands_on_the_points_the_box_stands_on() {
    let half = [0.5, 0.5, 0.5];
    let (hull, size) = (cube(Vector3::ZERO, half), v(1.0, 1.0, 1.0));
    let mut dice = Dice(3);
    let margin = N::literal(0.05);
    let mut most = 0;
    for round in 0..1_200 {
        // Nearly upright, a little over the ground or in it.
        let lean = UnitTurn::new(
            N::ONE,
            N::literal(dice.next() * 0.02),
            N::literal(dice.next()),
            N::literal(dice.next() * 0.02),
        )
        .unwrap();
        let at = v(0.2, 0.5 + dice.next() * 0.03, 0.1);
        let own = PartShape::Hull { hull, size }.place(at, lean);
        let same = PartShape::Cuboid {
            half_extents: v(0.5, 0.5, 0.5),
        }
        .place(at, lean);
        let floor = if round % 2 == 0 {
            Shape::Triangle {
                corners: [v(-9.0, 0.0, 9.0), v(9.0, 0.0, 9.0), v(0.0, 0.0, -9.0)],
            }
        } else {
            PartShape::Cuboid {
                half_extents: v(3.0, 1.0, 3.0),
            }
            .place(v(0.0, -1.0, 0.0), UnitTurn::IDENTITY)
        };
        let [own, same] = [own, same].map(|shape| {
            let found = contact_manifold(shape, floor, margin).unwrap();
            let turned = contact_manifold(floor, shape, margin).unwrap().flipped();
            assert_eq!(found.count, turned.count);
            found
        });
        assert_eq!(own.count, same.count, "{round}: {own:?} is not {same:?}");
        most = most.max(own.count);
        assert!(close(own.normal, same.normal, 2e-3), "{round}");
        for point in own.points() {
            let near = |other: &&thrum_sim3d::ManifoldPoint| close(point.point, other.point, 3e-3);
            let other = same.points().iter().find(near);
            let other = other.unwrap_or_else(|| panic!("{round}: {own:?} is not {same:?}"));
            assert!((f(point.separation) - f(other.separation)).abs() < 1e-3);
        }
    }
    assert_eq!(most, 4);
}

#[test]
fn a_drum_stands_on_its_lid_lies_on_its_side_and_is_told_from_the_floor() {
    let hull = drum(16, 0.5, 0.8);
    let size = v(1.0, 1.0, 1.0);
    let floor = [
        v(-9.0, 0.0, 9.0),
        v(9.0, 0.0, 9.0),
        v(9.0, 0.0, -9.0),
        v(-9.0, 0.0, -9.0),
    ];
    let margin = N::literal(0.02);
    let up = PartShape::Hull { hull, size }.place(v(0.0, 0.8, 0.0), UnitTurn::IDENTITY);
    let standing = face_contact_manifold(up, &floor, 0, margin).unwrap();
    assert_eq!(standing.count, 4);
    let spread = |points: &[thrum_sim3d::ManifoldPoint]| {
        let far = points
            .iter()
            .flat_map(|a| points.iter().map(|b| (a.point - b.point).length()));
        far.fold(N::ZERO, N::max)
    };
    assert!(f(spread(standing.points())) > 0.95);
    // On its side it rests on one of its long faces, or on the edge between two.
    let quarter = std::f32::consts::FRAC_PI_4;
    let (sin, cos) = quarter.sin_cos();
    let lying = UnitTurn::new(N::literal(cos), N::literal(sin), N::ZERO, N::ZERO).unwrap();
    let inner = 0.5 * (std::f32::consts::PI / 16.0).cos();
    let side = PartShape::Hull { hull, size }.place(v(0.0, 0.5, 0.0), lying);
    let rests = face_contact_manifold(side, &floor, 0, N::literal(0.03)).unwrap();
    assert!((2..=4).contains(&rests.count), "{rests:?}");
    assert!(f(side.inner_radius()) > inner - 1e-3);
    // Two drums, one on the other.
    let above = PartShape::Hull { hull, size }.place(v(0.1, 2.39, 0.0), UnitTurn::IDENTITY);
    let stacked = contact_manifold(up, above, margin).unwrap();
    assert_eq!(stacked.count, 4);
    assert!(close(stacked.normal, v(0.0, 1.0, 0.0), 1e-4));
    assert!(
        stacked
            .points()
            .iter()
            .all(|point| (f(point.separation) + 0.01).abs() < 1e-3)
    );
}
