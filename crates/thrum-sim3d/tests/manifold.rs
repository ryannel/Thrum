use std::collections::BTreeSet;

use thrum_core::profile::Number as N;
use thrum_sim3d::{
    DOMAIN_BOUND, QueryError, Shape, UnitTurn, Vector3, contact_manifold, distance,
    face_contact_manifold,
};

const ORIGIN: Vector3 = Vector3::ZERO;
const CORNER: Vector3 = Vector3::new(
    N::literal(32_740.0),
    N::literal(-32_740.0),
    N::literal(32_740.0),
);
const BASES: [(&str, Vector3); 2] = [("origin", ORIGIN), ("corner", CORNER)];
const TOLERANCE_T: N = N::literal(1.0 / 64.0);
const SEP_EPS: N = N::literal(1.0 / 65_536.0);
const NORMAL_EPS: N = N::literal(1.0 / 1024.0);

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(N::literal(x), N::literal(y), N::literal(z))
}

fn n(x: f32) -> N {
    N::literal(x)
}

fn assert_normal_close(label: &str, got: Vector3, want: Vector3) {
    assert!(
        (got.x - want.x).abs() <= NORMAL_EPS
            && (got.y - want.y).abs() <= NORMAL_EPS
            && (got.z - want.z).abs() <= NORMAL_EPS,
        "{label}: normal {got:?} != {want:?}"
    );
}

fn assert_vec_within(label: &str, got: Vector3, want: Vector3, tol: N) {
    let diff = got - want;
    assert!(
        diff.length() <= tol,
        "{label}: point {got:?} not within {tol:?} of {want:?} (dist={:?})",
        diff.length()
    );
}

fn swap_feature_bits(f: u32) -> u32 {
    let tag = f >> 28;
    let a = (f >> 14) & 0x3FFF;
    let b = f & 0x3FFF;
    (tag << 28) | (b << 14) | a
}

fn rotated_axes(turn: UnitTurn, half: [f32; 3]) -> [Vector3; 3] {
    [
        turn.rotate(v(half[0], 0.0, 0.0)),
        turn.rotate(v(0.0, half[1], 0.0)),
        turn.rotate(v(0.0, 0.0, half[2])),
    ]
}

#[test]
fn flat_cuboid_on_cuboid_and_triangle_four_corners_and_feature_stability() {
    let margin = n(0.05);
    // Small yaw of 0.01 rad around Y: cos(0.005) ≈ 0.9999875, sin(0.005) ≈ 0.005
    let yaw = UnitTurn::new(n(0.999_987_5), n(0.0), n(0.005), n(0.0)).expect("unit yaw");

    for (label, base) in BASES {
        let floor_box = Shape::Cuboid {
            center: base + v(0.0, -0.5, 0.0),
            half_edges: [v(5.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 5.0)],
        };
        let floor_tri = Shape::Triangle {
            corners: [
                base + v(-6.0, 0.0, -6.0),
                base + v(-6.0, 0.0, 6.0),
                base + v(10.0, 0.0, 0.0),
            ],
        };

        for (surf_name, surface) in [("cuboid", floor_box), ("triangle", floor_tri)] {
            for gap in [0.0_f32, 0.01_f32, -0.01_f32] {
                let unit_center = base + v(0.0, 0.5 + gap, 0.0);
                let unit_box = Shape::Cuboid {
                    center: unit_center,
                    half_edges: [v(0.5, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 0.5)],
                };
                let geometric_gap = (unit_center.y - n(0.5)) - base.y;
                let m = contact_manifold(unit_box, surface, margin).expect("manifold");
                assert_eq!(
                    m.count, 4,
                    "{label}/{surf_name}/gap={gap}: expected 4 points"
                );
                assert_normal_close(
                    &format!("{label}/{surf_name}/gap={gap}"),
                    m.normal,
                    v(0.0, -1.0, 0.0),
                );
                let mut features = BTreeSet::new();
                for pt in m.points() {
                    assert!(
                        (pt.separation - geometric_gap).abs() <= SEP_EPS,
                        "{label}/{surf_name}/gap={gap}: sep {:?} != geometric {geometric_gap:?}",
                        pt.separation
                    );
                    features.insert(pt.feature);
                }
                assert_eq!(
                    features.len(),
                    4,
                    "{label}/{surf_name}/gap={gap}: expected 4 distinct feature IDs"
                );

                // Shift tangentially by 0.01 and yaw by 0.01 rad; all 4 feature IDs must match.
                let shifted_box = Shape::Cuboid {
                    center: base + v(0.01, 0.5 + gap, -0.01),
                    half_edges: rotated_axes(yaw, [0.5, 0.5, 0.5]),
                };
                let m_shift = contact_manifold(shifted_box, surface, margin).expect("shifted");
                assert_eq!(m_shift.count, 4, "{label}/{surf_name}: shifted count");
                let shifted_features: BTreeSet<u32> =
                    m_shift.points().iter().map(|p| p.feature).collect();
                assert_eq!(
                    features, shifted_features,
                    "{label}/{surf_name}: feature IDs must survive 0.01 shift + 0.01 rad yaw"
                );
            }
        }
    }
}

#[test]
fn tilted_edge_cuboid_and_parallel_capsule_two_points() {
    let margin = n(0.02);
    // 45-degree tilt around Z: w = cos(pi/8), z = sin(pi/8) -> normalized by UnitTurn::new.
    // Specifically, 45° rotation around Z: q = (cos(22.5°), 0, 0, sin(22.5°)).
    let tilt_45 = UnitTurn::new(n(0.923_879_5), n(0.0), n(0.0), n(0.382_683_43)).expect("tilt");
    let inv_sqrt2 = 0.5_f32 * std::f32::consts::SQRT_2;

    for (label, base) in BASES {
        let floor_box = Shape::Cuboid {
            center: base + v(0.0, -0.5, 0.0),
            half_edges: [v(5.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 5.0)],
        };

        // 1. Unit cuboid tilted 45° around Z resting on its bottom edge along Z (y = 0).
        let tilted = Shape::Cuboid {
            center: base + v(0.0, inv_sqrt2, 0.0),
            half_edges: rotated_axes(tilt_45, [0.5, 0.5, 0.5]),
        };
        let m_edge = contact_manifold(tilted, floor_box, margin).expect("tilted edge");
        assert_eq!(
            m_edge.count, 2,
            "{label}: tilted cuboid should yield 2 points"
        );
        assert_normal_close(&format!("{label}/tilted"), m_edge.normal, v(0.0, -1.0, 0.0));
        assert_ne!(
            m_edge.points[0].feature, m_edge.points[1].feature,
            "{label}: tilted cuboid edge features must be distinct"
        );
        for pt in m_edge.points() {
            assert!(pt.separation.abs() <= n(1.0e-3));
        }
        // Stability across small tangential shift.
        let tilted_shift = Shape::Cuboid {
            center: base + v(0.01, inv_sqrt2, 0.01),
            half_edges: rotated_axes(tilt_45, [0.5, 0.5, 0.5]),
        };
        let m_edge_s = contact_manifold(tilted_shift, floor_box, margin).expect("tilted shift");
        assert_eq!(m_edge_s.count, 2);
        let f0: BTreeSet<u32> = m_edge.points().iter().map(|p| p.feature).collect();
        let f1: BTreeSet<u32> = m_edge_s.points().iter().map(|p| p.feature).collect();
        assert_eq!(
            f0, f1,
            "{label}: tilted cuboid feature IDs stable under shift"
        );

        // 2. Horizontal capsule lying parallel on the floor cuboid face.
        let capsule = Shape::Capsule {
            ends: [base + v(-0.5, 0.25, 0.0), base + v(0.5, 0.25, 0.0)],
            radius: n(0.25),
        };
        let m_cap = contact_manifold(capsule, floor_box, margin).expect("parallel capsule");
        assert_eq!(
            m_cap.count, 2,
            "{label}: parallel capsule on cuboid should yield 2 points"
        );
        assert_normal_close(&format!("{label}/capsule"), m_cap.normal, v(0.0, -1.0, 0.0));
        assert_ne!(
            m_cap.points[0].feature, m_cap.points[1].feature,
            "{label}: parallel capsule features must be distinct"
        );
        let cap_shift = Shape::Capsule {
            ends: [base + v(-0.49, 0.25, 0.01), base + v(0.51, 0.25, 0.01)],
            radius: n(0.25),
        };
        let m_cap_s = contact_manifold(cap_shift, floor_box, margin).expect("cap shift");
        assert_eq!(m_cap_s.count, 2);
        let cf0: BTreeSet<u32> = m_cap.points().iter().map(|p| p.feature).collect();
        let cf1: BTreeSet<u32> = m_cap_s.points().iter().map(|p| p.feature).collect();
        assert_eq!(
            cf0, cf1,
            "{label}: parallel capsule feature IDs stable under shift"
        );
    }
}

#[test]
fn single_point_witnesses_within_tolerance() {
    let margin = n(0.05);
    // Corner-on-face orientation: tilt 45° around Z first, then 35.264° around X so a corner points straight down.
    let qz = UnitTurn::new(n(0.923_879_5), n(0.0), n(0.0), n(0.382_683_43)).expect("qz");
    let qx = UnitTurn::new(n(0.953_020_6), n(0.302_905_44), n(0.0), n(0.0)).expect("qx");
    let corner_axes = rotated_axes(qz, [0.5, 0.5, 0.5]).map(|e| qx.rotate(e));
    let corner_y = corner_axes[0].y.abs() + corner_axes[1].y.abs() + corner_axes[2].y.abs();

    for (label, base) in BASES {
        // 1. Sphere-sphere
        let sa = Shape::Sphere {
            center: base + v(0.0, 0.0, 0.0),
            radius: n(0.5),
        };
        let sb = Shape::Sphere {
            center: base + v(0.99, 0.0, 0.0),
            radius: n(0.5),
        };
        let m = contact_manifold(sa, sb, margin).expect("sphere-sphere");
        assert_eq!(m.count, 1);
        assert_normal_close(&format!("{label}/ss"), m.normal, v(1.0, 0.0, 0.0));
        assert_vec_within(
            &format!("{label}/ss"),
            m.points[0].point,
            base + v(0.495, 0.0, 0.0),
            TOLERANCE_T,
        );

        // 2. Sphere-capsule
        let cap = Shape::Capsule {
            ends: [base + v(0.75, -0.5, 0.0), base + v(0.75, 0.5, 0.0)],
            radius: n(0.25),
        };
        let m = contact_manifold(sa, cap, margin).expect("sphere-capsule");
        assert_eq!(m.count, 1);
        assert_normal_close(&format!("{label}/sc"), m.normal, v(1.0, 0.0, 0.0));
        assert_vec_within(
            &format!("{label}/sc"),
            m.points[0].point,
            base + v(0.5, 0.0, 0.0),
            TOLERANCE_T,
        );

        // 3. Sphere-cuboid
        let box_b = Shape::Cuboid {
            center: base + v(1.0, 0.0, 0.0),
            half_edges: [v(0.5, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 0.5)],
        };
        let m = contact_manifold(sa, box_b, margin).expect("sphere-cuboid");
        assert_eq!(m.count, 1);
        assert_normal_close(&format!("{label}/sb"), m.normal, v(1.0, 0.0, 0.0));
        assert_vec_within(
            &format!("{label}/sb"),
            m.points[0].point,
            base + v(0.5, 0.0, 0.0),
            TOLERANCE_T,
        );

        // 4. Sphere-triangle
        let tri = Shape::Triangle {
            corners: [
                base + v(-2.0, -0.5, -2.0),
                base + v(-2.0, -0.5, 2.0),
                base + v(4.0, -0.5, 0.0),
            ],
        };
        let m = contact_manifold(sa, tri, margin).expect("sphere-triangle");
        assert_eq!(m.count, 1);
        assert_normal_close(&format!("{label}/st"), m.normal, v(0.0, -1.0, 0.0));
        assert_vec_within(
            &format!("{label}/st"),
            m.points[0].point,
            base + v(0.0, -0.5, 0.0),
            TOLERANCE_T,
        );

        // 5. Crossed capsule-capsule
        let cap_x = Shape::Capsule {
            ends: [base + v(-1.0, 0.0, 0.0), base + v(1.0, 0.0, 0.0)],
            radius: n(0.25),
        };
        let cap_z = Shape::Capsule {
            ends: [base + v(0.0, 0.5, -1.0), base + v(0.0, 0.5, 1.0)],
            radius: n(0.25),
        };
        let m = contact_manifold(cap_x, cap_z, margin).expect("crossed capsules");
        assert_eq!(m.count, 1);
        assert_normal_close(&format!("{label}/cc"), m.normal, v(0.0, 1.0, 0.0));
        assert_vec_within(
            &format!("{label}/cc"),
            m.points[0].point,
            base + v(0.0, 0.25, 0.0),
            TOLERANCE_T,
        );

        // 6. Cuboid corner-on-face
        let floor = Shape::Cuboid {
            center: base + v(0.0, -0.5, 0.0),
            half_edges: [v(5.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 5.0)],
        };
        let corner_box = Shape::Cuboid {
            center: base + Vector3::new(n(0.0), corner_y, n(0.0)),
            half_edges: corner_axes,
        };
        let m = contact_manifold(corner_box, floor, margin).expect("corner-on-face");
        assert_eq!(m.count, 1, "{label}: corner-on-face should yield 1 point");
        assert_normal_close(&format!("{label}/corner"), m.normal, v(0.0, -1.0, 0.0));
        assert_vec_within(
            &format!("{label}/corner"),
            m.points[0].point,
            base,
            TOLERANCE_T,
        );
    }
}

#[test]
fn swapping_argument_order_negates_normal_and_preserves_contacts() {
    let margin = n(0.05);
    for (label, base) in BASES {
        let sphere_a = Shape::Sphere {
            center: base + v(0.0, 0.5, 0.0),
            radius: n(0.5),
        };
        let sphere_b = Shape::Sphere {
            center: base + v(0.0, -0.49, 0.0),
            radius: n(0.5),
        };
        let cap_a = Shape::Capsule {
            ends: [base + v(-0.4, 0.25, 0.0), base + v(0.4, 0.25, 0.0)],
            radius: n(0.25),
        };
        let cap_b = Shape::Capsule {
            ends: [base + v(0.0, -0.25, -0.4), base + v(0.0, -0.25, 0.4)],
            radius: n(0.25),
        };
        let box_a = Shape::Cuboid {
            center: base + v(0.0, 0.5, 0.0),
            half_edges: [v(0.5, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 0.5)],
        };
        let box_b = Shape::Cuboid {
            center: base + v(0.0, -0.5, 0.0),
            half_edges: [v(2.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 2.0)],
        };
        let tri = Shape::Triangle {
            corners: [
                base + v(-4.0, 0.0, -4.0),
                base + v(-4.0, 0.0, 4.0),
                base + v(6.0, 0.0, 0.0),
            ],
        };

        let cube = |y: f32, x: f32| Shape::Cuboid {
            center: base + v(x, y, 0.0),
            half_edges: [v(0.5, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 0.5)],
        };
        let lying = |y: f32, [from, to]: [f32; 2]| Shape::Capsule {
            ends: [base + v(from, y, 0.0), base + v(to, y, 0.0)],
            radius: n(0.25),
        };

        let pairs = [
            ("sphere-sphere", sphere_a, sphere_b),
            ("sphere-capsule", sphere_a, cap_b),
            ("sphere-cuboid", sphere_a, box_b),
            ("sphere-triangle", sphere_a, tri),
            ("capsule-capsule", cap_a, cap_b),
            ("capsule-cuboid", cap_a, box_b),
            ("capsule-triangle", cap_a, tri),
            ("cuboid-cuboid", box_a, box_b),
            ("cuboid-triangle", box_a, tri),
            ("equal cubes stacked", cube(0.5, 0.0), cube(-0.5, 0.0)),
            ("equal cubes offset", cube(0.5, 0.2), cube(-0.5, 0.0)),
            ("equal cubes diagonal", cube(0.49, -0.3), cube(-0.5, 0.31)),
            (
                "parallel capsules",
                lying(0.25, [-0.4, 0.4]),
                lying(-0.25, [-0.4, 0.4]),
            ),
            (
                "opposed capsules",
                lying(0.25, [-0.4, 0.4]),
                lying(-0.25, [0.4, -0.4]),
            ),
            (
                "overlapped capsules",
                lying(0.24, [0.4, -0.4]),
                lying(-0.25, [-0.4, 0.4]),
            ),
        ];

        for (name, a, b) in pairs {
            let ab = contact_manifold(a, b, margin).expect("ab");
            let ba = contact_manifold(b, a, margin).expect("ba");
            assert!(ab.count > 0, "{label}/{name}: expected contact");
            assert_eq!(ab.count, ba.count, "{label}/{name}: count mismatch on swap");
            assert_normal_close(&format!("{label}/{name}"), ba.normal, -ab.normal);
            for pa in ab.points() {
                let expected_feat = swap_feature_bits(pa.feature);
                let matched = ba
                    .points()
                    .iter()
                    .find(|pb| pb.feature == expected_feat)
                    .unwrap_or_else(|| {
                        panic!(
                            "{label}/{name}: missing swapped feature {expected_feat:#x} in {:?}",
                            ba.points()
                        )
                    });
                assert!(
                    (pa.separation - matched.separation).abs() <= SEP_EPS,
                    "{label}/{name}: separation mismatch on swap"
                );
                // The same identity has to name the same place, not only exist.
                assert_vec_within(&format!("{label}/{name}"), matched.point, pa.point, SEP_EPS);
            }
        }
    }
}

#[test]
fn separated_shapes_empty_and_invalid_inputs_refused() {
    let a = Shape::Sphere {
        center: v(0.0, 0.0, 0.0),
        radius: n(0.5),
    };
    let b = Shape::Sphere {
        center: v(1.1, 0.0, 0.0),
        radius: n(0.5),
    };
    let m = contact_manifold(a, b, n(0.05)).expect("separated");
    assert_eq!(m.count, 0);
    assert!(m.is_empty());

    let out_of_domain = Shape::Sphere {
        center: Vector3::new(N::from_i32(DOMAIN_BOUND + 10), N::ZERO, N::ZERO),
        radius: n(0.5),
    };
    assert_eq!(
        contact_manifold(a, out_of_domain, n(0.05)),
        Err(QueryError::OutsideDomain)
    );

    let neg_rad = Shape::Sphere {
        center: v(0.0, 0.0, 0.0),
        radius: n(-0.1),
    };
    assert_eq!(
        contact_manifold(neg_rad, b, n(0.05)),
        Err(QueryError::NegativeRadius)
    );

    assert_eq!(
        contact_manifold(a, b, n(-0.01)),
        Err(QueryError::MoveDistanceNegative)
    );

    let tri = Shape::Triangle {
        corners: [v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 0.0, 1.0)],
    };
    assert_eq!(
        contact_manifold(tri, tri, n(0.05)),
        Err(QueryError::TriangleMover)
    );
}

#[test]
fn face_contact_keeps_the_face_normal_and_only_the_part_over_the_face() {
    let margin = n(0.05);
    for (label, base) in BASES {
        let corners = [
            base + v(0.0, 0.0, -2.0),
            base + v(0.0, 0.0, 2.0),
            base + v(4.0, 0.0, 0.0),
        ];
        let cube = |x: f32| Shape::Cuboid {
            center: base + v(x, 0.5, 0.0),
            half_edges: [v(0.5, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 0.5)],
        };
        let ball = |x: f32| Shape::Sphere {
            center: base + v(x, 0.5, 0.0),
            radius: n(0.5),
        };
        let capsule = |x: f32| Shape::Capsule {
            ends: [
                base + v(x, 0.25, 0.0) - v(0.4, 0.0, 0.0),
                base + v(x, 0.25, 0.0) + v(0.4, 0.0, 0.0),
            ],
            radius: n(0.25),
        };
        let face = |shape, open| {
            face_contact_manifold(shape, &corners, open, margin).expect("face contact")
        };

        // Straddling the edge at x = 0: only the half over the face touches.
        for (shape, count) in [(cube(0.25), 4), (ball(0.25), 1), (capsule(0.25), 2)] {
            let found = face(shape, 0);
            assert_eq!(found.count, count, "{label}: {shape:?}");
            assert_normal_close(label, found.normal, v(0.0, -1.0, 0.0));
            for point in found.points() {
                assert!(point.point.x >= base.x - SEP_EPS, "{label}: {point:?}");
                assert!(point.separation.abs() <= SEP_EPS, "{label}: {point:?}");
            }
        }
        // Clear of the face, a shape touches only once that edge is open to it.
        for shape in [cube(-0.8), ball(-0.8), capsule(-0.8)] {
            assert!(face(shape, 0).is_empty(), "{label}: {shape:?}");
            assert!(!face(shape, 1).is_empty(), "{label}: {shape:?}");
        }
        // The face pushes towards whichever side holds the shape.
        let below = Shape::Sphere {
            center: base + v(1.0, -0.5, 0.0),
            radius: n(0.5),
        };
        assert_normal_close(label, face(below, 0).normal, v(0.0, 1.0, 0.0));

        let line = [corners[0], corners[1], corners[0]];
        let flat = face_contact_manifold(ball(0.25), &line, 0, margin).expect("no area");
        assert!(flat.is_empty());
        let triangle = Shape::Triangle { corners };
        assert_eq!(
            face_contact_manifold(triangle, &corners, 0, margin),
            Err(QueryError::TriangleMover)
        );
        assert_eq!(
            face_contact_manifold(ball(0.25), &corners, 0, -margin),
            Err(QueryError::MoveDistanceNegative)
        );
    }
}

/// A capsule beside a triangle is settled by features where that is certain. Its answer has to
/// be the exact distance's, over faces, edges, corners and through the plane.
#[test]
fn capsule_on_triangle_agrees_with_the_exact_distance() {
    let margin = n(0.05);
    let mut state = 7_u32;
    let mut next = |low: f32, high: f32| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let share = N::from_i32(i32::try_from(state >> 12).expect("20 bits")) / n(1_048_576.0);
        n(low) + (n(high) - n(low)) * share
    };
    let corners = [v(-1.0, 0.0, -1.0), v(-0.8, 0.3, 1.2), v(1.3, -0.1, 0.1)];
    let triangle = Shape::Triangle { corners };
    let face = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    let (mut met, mut clear) = (0, 0);
    for case in 0..4_000 {
        let middle = Vector3::new(next(-1.8, 1.8), next(-0.5, 0.5), next(-1.8, 1.8));
        let half = Vector3::new(next(-0.6, 0.6), next(-0.3, 0.3), next(-0.6, 0.6));
        let radius = next(0.05, 0.4);
        let ends = [middle - half, middle + half];
        let capsule = Shape::Capsule { ends, radius };
        let gap = distance(capsule, triangle).expect("distance");
        let manifold = contact_manifold(capsule, triangle, margin).expect("manifold");
        if (gap - margin).abs() > SEP_EPS {
            assert_eq!(
                manifold.is_empty(),
                gap > margin,
                "case {case}: gap {gap:?}"
            );
        }
        if manifold.is_empty() {
            clear += 1;
            continue;
        }
        met += 1;
        assert!((manifold.normal.length() - N::ONE).abs() <= SEP_EPS);
        if gap > SEP_EPS {
            // Points of a capsule lying along the face are measured over the face alone.
            let along_face = manifold.normal.dot(face).abs() > n(0.98) * face.length();
            let allowed = n(if along_face { 0.02 } else { 0.0001 });
            let nearest = manifold
                .points()
                .iter()
                .fold(margin, |low, point| low.min(point.separation));
            assert!(
                (nearest - gap).abs() <= allowed,
                "case {case}: nearest {nearest:?}, exact {gap:?}"
            );
        }
    }
    assert!(met > 400 && clear > 400, "met {met}, clear {clear}");
}

#[test]
fn flipped_is_what_the_other_order_of_arguments_gives() {
    let cube = |y: f32| Shape::Cuboid {
        center: v(0.1, y, 0.0),
        half_edges: [v(0.5, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 0.5)],
    };
    let ab = contact_manifold(cube(0.5), cube(-0.5), n(0.05)).expect("ab");
    let ba = ab.flipped();
    assert_eq!((ba.normal, ba.count), (-ab.normal, ab.count));
    for (a, b) in ab.points().iter().zip(ba.points()) {
        assert_eq!((a.point, a.separation), (b.point, b.separation));
        assert_eq!(b.feature, swap_feature_bits(a.feature));
    }
    assert_eq!(ba.flipped(), ab);
}
