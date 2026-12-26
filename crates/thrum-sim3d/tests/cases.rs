// This fixture is also compiled by the cross-target runner.
use thrum_core::profile::Number;
use thrum_sim3d::{DOMAIN_BOUND, Shape, SweepGap, Vector3};

pub(crate) fn n(value: i32) -> Number {
    Number::from_i32(value)
}

pub(crate) fn ratio(numerator: i32, denominator: i32) -> Number {
    n(numerator) / n(denominator)
}

pub(crate) fn v(x: i32, y: i32, z: i32) -> Vector3 {
    Vector3::new(n(x), n(y), n(z))
}

pub(crate) fn x(value: Number) -> Vector3 {
    Vector3::new(value, Number::ZERO, Number::ZERO)
}

pub(crate) fn sphere(center: Vector3, radius: Number) -> Shape {
    Shape::Sphere { center, radius }
}

pub(crate) fn capsule(ends: [Vector3; 2], radius: Number) -> Shape {
    Shape::Capsule { ends, radius }
}

pub(crate) fn box_at(center: Vector3, half_edges: [Vector3; 3]) -> Shape {
    Shape::Cuboid { center, half_edges }
}

pub(crate) fn cube(center: Vector3, half: Number) -> Shape {
    box_at(center, Vector3::AXES.map(|axis| axis * half))
}

pub(crate) fn triangle(corners: [Vector3; 3]) -> Shape {
    Shape::Triangle { corners }
}

pub(crate) fn face() -> Shape {
    triangle([v(0, -4, -4), v(0, 4, -4), v(0, 0, 4)])
}

pub(crate) fn turned_box() -> Shape {
    box_at(Vector3::ZERO, [v(2, 2, 1), v(2, -1, -2), v(-1, 2, -2)])
}

pub(crate) const GAPS: [SweepGap; 2] = [SweepGap::Tolerance, SweepGap::HalfTolerance];
pub(crate) const STOP: Vector3 = Vector3::ZERO;
pub(crate) const FORWARD: Vector3 = Vector3::AXES[0];

#[derive(Clone, Copy)]
pub(crate) struct Frame {
    pub(crate) name: &'static str,
    signs: [i32; 3],
    offset: Vector3,
}

impl Frame {
    pub(crate) fn vector(self, value: Vector3) -> Vector3 {
        Vector3::new(
            value.x * n(self.signs[0]),
            value.y * n(self.signs[1]),
            value.z * n(self.signs[2]),
        )
    }

    pub(crate) fn point(self, point: Vector3) -> Vector3 {
        self.offset + self.vector(point)
    }

    pub(crate) fn shape(self, shape: Shape) -> Shape {
        match shape {
            Shape::Sphere { center, radius } => sphere(self.point(center), radius),
            Shape::Capsule { ends, radius } => capsule(ends.map(|point| self.point(point)), radius),
            Shape::Cuboid { center, half_edges } => {
                box_at(self.point(center), half_edges.map(|edge| self.vector(edge)))
            }
            Shape::Triangle { corners } => triangle(corners.map(|point| self.point(point))),
            Shape::Hull { .. } => unreachable!("hulls have cases of their own"),
        }
    }
}

pub(crate) fn frames() -> [Frame; 9] {
    let corner = DOMAIN_BOUND - 48;
    [
        Frame {
            name: "origin",
            signs: [1; 3],
            offset: STOP,
        },
        Frame {
            name: "ppp",
            signs: [1, 1, 1],
            offset: v(corner, corner, corner),
        },
        Frame {
            name: "ppn",
            signs: [1, 1, -1],
            offset: v(corner, corner, -corner),
        },
        Frame {
            name: "pnp",
            signs: [1, -1, 1],
            offset: v(corner, -corner, corner),
        },
        Frame {
            name: "pnn",
            signs: [1, -1, -1],
            offset: v(corner, -corner, -corner),
        },
        Frame {
            name: "npp",
            signs: [-1, 1, 1],
            offset: v(-corner, corner, corner),
        },
        Frame {
            name: "npn",
            signs: [-1, 1, -1],
            offset: v(-corner, corner, -corner),
        },
        Frame {
            name: "nnp",
            signs: [-1, -1, 1],
            offset: v(-corner, -corner, corner),
        },
        Frame {
            name: "nnn",
            signs: [-1, -1, -1],
            offset: v(-corner, -corner, -corner),
        },
    ]
}

pub(crate) fn canonical_shapes() -> [Shape; 4] {
    [
        sphere(STOP, n(1)),
        capsule([v(0, -2, 0), v(0, 2, 0)], n(1)),
        box_at(STOP, [v(1, 0, 0), v(0, 2, 0), v(0, 0, 2)]),
        face(),
    ]
}

pub(crate) struct PairCase {
    pub(crate) id: String,
    pub(crate) mover: Shape,
    pub(crate) struck: Shape,
    pub(crate) gap: Number,
}

pub(crate) fn overlap_cases(frame: Frame) -> Vec<PairCase> {
    let shapes = canonical_shapes();
    let mut cases = Vec::new();
    for (a, mover) in shapes[..3].iter().copied().enumerate() {
        for (b, struck) in shapes.iter().copied().enumerate().skip(a) {
            let contact = if b == 3 { n(1) } else { n(2) };
            for (label, separation, gap) in [
                ("apart", contact + n(1), n(1)),
                ("cross", contact - ratio(1, 2), n(0)),
                ("touch", contact, n(0)),
            ] {
                cases.push(PairCase {
                    id: format!("{a}-{b}-{label}"),
                    mover: mover.translated(x(-separation)),
                    struck,
                    gap,
                });
            }
            if b < 3 {
                let small = [
                    sphere(STOP, ratio(1, 4)),
                    capsule(
                        [v(0, -1, 0) * ratio(1, 4), v(0, 1, 0) * ratio(1, 4)],
                        ratio(1, 4),
                    ),
                    cube(STOP, ratio(1, 4)),
                ];
                cases.push(PairCase {
                    id: format!("{a}-{b}-inside"),
                    mover: small[a],
                    struck,
                    gap: n(0),
                });
                if a != b {
                    cases.push(PairCase {
                        id: format!("{a}-{b}-contains"),
                        mover: small[b],
                        struck: mover,
                        gap: n(0),
                    });
                }
            } else {
                cases.push(PairCase {
                    id: format!("{a}-{b}-contains-triangle"),
                    mover: match a {
                        0 => sphere(STOP, n(8)),
                        1 => capsule([v(0, -2, 0), v(0, 2, 0)], n(8)),
                        _ => cube(STOP, n(8)),
                    },
                    struck,
                    gap: n(0),
                });
            }
        }
    }

    let degenerates = [
        sphere(STOP, n(0)),
        capsule([STOP; 2], n(1)),
        box_at(STOP, [STOP, v(0, 2, 0), v(0, 0, 2)]),
        turned_box(),
        triangle([v(0, -1, 0), STOP, v(0, 1, 0)]),
    ];
    // A sphere of radius three reaches the turned box along its first half-edge.
    let axis = v(2, 2, 1);
    for (index, (struck, touching, beyond, inside)) in [
        (degenerates[0], FORWARD, v(2, 0, 0), STOP),
        (degenerates[1], v(2, 0, 0), v(3, 0, 0), STOP),
        (degenerates[2], FORWARD, v(2, 0, 0), STOP),
        (degenerates[3], axis * n(2), axis * n(3), STOP),
        (degenerates[4], FORWARD, v(2, 0, 0), STOP),
    ]
    .into_iter()
    .enumerate()
    {
        let radius = if index == 3 { n(3) } else { n(1) };
        let away = if index == 3 { n(3) } else { n(1) };
        for (label, center, gap) in [
            ("apart", beyond, away),
            ("touch", touching, n(0)),
            ("cross", inside, n(0)),
        ] {
            cases.push(PairCase {
                id: format!("degenerate-{index}-{label}"),
                mover: sphere(center, radius),
                struck,
                gap,
            });
        }
    }
    for (index, axis) in [v(1, 3, 11), v(1, 1, 3), v(3, -7, 5)]
        .into_iter()
        .enumerate()
    {
        for (label, center, gap) in [
            ("inside", STOP, n(0)),
            ("endpoint", axis * n(4), n(0)),
            ("beyond", axis * ratio(17, 4), axis.length() / n(4)),
        ] {
            cases.push(PairCase {
                id: format!("collinear-triangle-{index}-{label}"),
                mover: sphere(center, n(0)),
                struck: triangle([-axis, axis * n(2), axis * n(4)]),
                gap,
            });
        }
    }
    let edges = [v(1, 1, 4), v(1, -1, 0), v(4, 4, -2)];
    let vertex = v(4, 6, 2); // +first, -second, +third half-edge.
    for (index, edge) in edges.into_iter().enumerate() {
        let outward = if index == 1 { -edge } else { edge };
        for (label, center, gap) in [
            ("touch", vertex, n(0)),
            ("outside", vertex + outward / n(4), outward.length() / n(4)),
            ("inside", vertex - outward / n(4), n(0)),
        ] {
            cases.push(PairCase {
                id: format!("turned-vertex-{index}-{label}"),
                mover: sphere(center, n(0)),
                struck: box_at(STOP, edges),
                gap,
            });
        }
    }
    let b = v(11, -2, 0) / n(16);
    let c = v(20, 110, -125) / n(16);
    let line = v(50, 100, -125);
    let line = if frame.offset == STOP {
        line
    } else {
        line / n(16)
    };
    for (name, center, struck) in [
        ("sphere-triangle", v(2, 11, 10), triangle([b, c, -b - c])),
        ("sphere-capsule", v(5, 10, 10), capsule([-line, line], n(0))),
    ] {
        for (label, radius, gap) in [
            ("apart", n(14), n(1)),
            ("touch", n(15), n(0)),
            ("unit-depth", n(16), n(0)),
        ] {
            cases.push(PairCase {
                id: format!("{name}-tangent-{label}"),
                mover: sphere(center, radius),
                struck,
                gap,
            });
        }
    }
    cases
}

pub(crate) struct RayCase {
    pub(crate) id: String,
    pub(crate) start: Vector3,
    pub(crate) motion: Vector3,
    pub(crate) struck: Shape,
    pub(crate) expected: Option<(Number, Vector3, Vector3, Number)>,
}

pub(crate) fn ray_cases(frame: Frame) -> Vec<RayCase> {
    let [ball, capsule_shape, cuboid, face] = canonical_shapes();
    let mut cases = Vec::new();
    let turned_axis = v(2, 2, 1);
    for (kind, shape, axis, scale, extent) in [
        ("sphere", ball, FORWARD, n(1), n(1)),
        ("capsule", capsule_shape, FORWARD, n(1), n(1)),
        ("cuboid", cuboid, FORWARD, n(1), n(1)),
        ("turned", turned_box(), turned_axis, n(3), n(1)),
    ] {
        let start = axis * n(5);
        let depth = scale * ratio(1, 2);
        let inside = axis * ratio(1, 2);
        let expected_outside = Some((ratio(1, 2), axis * extent, axis / scale, n(0)));
        let expected_inside = Some((n(0), inside, axis / scale, depth));
        for (case, ray_start, motion, expected) in [
            ("hit", start, axis * n(-8), expected_outside),
            ("inside", inside, -axis, expected_inside),
            ("short", start, axis * n(-3), None),
            ("away", start, axis * n(8), None),
            ("beside", start + v(0, 0, 12), axis * n(-8), None),
            ("still-in", inside, STOP, expected_inside),
            ("still-out", start, STOP, None),
        ] {
            cases.push(RayCase {
                id: format!("{kind}-{case}"),
                start: ray_start,
                motion,
                struck: shape,
                expected,
            });
        }
    }
    let through_point = v(1, 1, 7);
    for (id, shape) in [
        ("point-sphere-tilted-ray", sphere(STOP, n(0))),
        (
            "point-capsule-tilted-ray",
            Shape::Capsule {
                ends: [STOP; 2],
                radius: n(0),
            },
        ),
    ] {
        cases.push(RayCase {
            id: id.into(),
            start: -through_point,
            motion: through_point * n(2),
            struck: shape,
            expected: Some((
                ratio(1, 2),
                STOP,
                -through_point / through_point.length(),
                n(0),
            )),
        });
        for (label, steps, meets) in [
            ("flush", 0, true),
            ("short-one", 1, true),
            ("short-two", 2, true),
            ("short-four", 4, false),
        ] {
            // The entry is the origin. An underrun of k/1024 leaves
            // k*sqrt(51)/1024 units of forward travel to that point.
            let start = -through_point;
            let motion = through_point * (n(1) - ratio(steps, 1024));
            cases.push(RayCase {
                id: format!("{id}-{label}"),
                start,
                motion,
                struck: shape,
                expected: meets.then_some((
                    n(1),
                    start + motion,
                    -through_point / through_point.length(),
                    n(0),
                )),
            });
        }
    }
    if frame.offset == STOP {
        wide_point_rays(&mut cases);
        shallow_sphere_endpoints(&mut cases);
        cases.extend(capsule_wall_rays());
        tilted_capsule_endpoints(&mut cases);
    }
    rounded_triangle_rays(frame, &mut cases);
    line_target_endpoints(&mut cases);
    tilted_segment_rays(&mut cases);
    oblique_sphere_allowance(&mut cases, n(2), "");
    oblique_sphere_allowance(&mut cases, n(128), "-sub-unit");
    sub_unit_sphere_allowance(&mut cases);
    for sign in [-1, 1] {
        let start = x(n(2 * sign));
        cases.push(RayCase {
            id: format!("triangle-side-{sign}"),
            start,
            motion: -start * n(2),
            struck: face,
            expected: Some((ratio(1, 2), STOP, x(n(sign)), n(0))),
        });
    }
    let line = v(1, 1, 11);
    let arm = v(3, -2, 1);
    let tilted = triangle([-line - arm, line - arm, arm * n(2)]);
    let degenerate = v(1, 1, 3);
    let tilted_normal = v(23, 32, -5);
    let unit_normal = tilted_normal / tilted_normal.length();
    cases.push(RayCase {
        id: "triangle-tilted-transverse".into(),
        start: tilted_normal,
        motion: tilted_normal * n(-2),
        struck: tilted,
        expected: Some((ratio(1, 2), STOP, unit_normal, n(0))),
    });
    let toward_centroid = line * n(3) - tilted_normal;
    for (label, short_by, hits) in [
        ("flush", n(0), true),
        ("within-allowance", ratio(1, 8192), true),
        ("beyond-allowance", ratio(1, 1024), false),
    ] {
        let start = -toward_centroid;
        let motion = toward_centroid * (n(1) - short_by);
        cases.push(RayCase {
            id: format!("triangle-tilted-endpoint-{label}"),
            start,
            motion,
            struck: tilted,
            expected: hits.then_some((n(1), start + motion, unit_normal, n(0))),
        });
    }
    for (id, start, motion, struck) in [
        ("triangle-edge-on", v(0, -8, 0), v(0, 16, 0), face),
        (
            "triangle-no-area",
            FORWARD,
            v(-2, 0, 0),
            triangle([v(0, -1, 0), STOP, v(0, 1, 0)]),
        ),
        ("triangle-short", v(-4, 0, 0), v(3, 0, 0), face),
        ("triangle-away", v(-4, 0, 0), v(-3, 0, 0), face),
        ("triangle-beside", v(-4, 6, 0), v(8, 0, 0), face),
        ("triangle-tilted-edge-on", -line * n(3), line * n(6), tilted),
        (
            "triangle-tilted-edge-on-at-centroid",
            -line * n(3),
            line * n(3),
            tilted,
        ),
        (
            "triangle-tilted-parallel-short",
            -line * n(3) + FORWARD,
            line * n(3),
            tilted,
        ),
        (
            "triangle-tilted-parallel",
            -line * n(3) + FORWARD,
            line * n(6),
            tilted,
        ),
        (
            "triangle-tilted-no-area",
            -FORWARD,
            FORWARD * n(2),
            triangle([-degenerate, degenerate * n(2), degenerate * n(4)]),
        ),
        ("triangle-still", STOP, STOP, face),
    ] {
        cases.push(RayCase {
            id: id.into(),
            start,
            motion,
            struck,
            expected: None,
        });
    }
    oblique_ray_endpoints(&mut cases, turned_axis);
    grazing_sphere_rays(&mut cases);
    axial_ray_endpoints(&mut cases);
    cases
}

fn grazing_sphere_rays(cases: &mut Vec<RayCase>) {
    let grazing_start = v(-6, 4, 0);
    let grazing_motion = -grazing_start * n(2);
    let center = v(2, 3, 6);
    let entry = ratio(1, 2) - ratio(15, 208).sqrt();
    let entry_point = grazing_start + grazing_motion * entry;
    for (label, radius, expected) in [
        ("miss", n(6), None),
        (
            "optional",
            n(7),
            Some((ratio(1, 2), STOP, -center / n(7), n(0))),
        ),
        (
            "entry",
            n(8),
            Some((entry, entry_point, (entry_point - center) / n(8), n(0))),
        ),
    ] {
        cases.push(RayCase {
            id: format!("sphere-graze-{label}"),
            start: grazing_start,
            motion: grazing_motion,
            struck: sphere(center, radius),
            expected,
        });
    }
}

pub(crate) fn capsule_wall_rays() -> [RayCase; 2] {
    let radial = v(4, -3, 0);
    let motion = v(3, 4, 0) * n(2000) - radial / n(32);
    let start = radial - motion / n(2);
    let wall_time = ratio(1, 2) - n(2) / motion.x;
    [
        RayCase {
            id: "long-tilted-capsule-entry".into(),
            start,
            motion,
            struck: capsule([v(-3000, -4000, 0), v(3000, 4000, 0)], n(5)),
            expected: Some((ratio(1, 2), radial, radial / n(5), n(0))),
        },
        RayCase {
            id: "long-tilted-capsule-nearer-wall".into(),
            start,
            motion,
            struck: triangle([v(2, -64, -64), v(2, 64, -64), v(2, 0, 64)]),
            expected: Some((wall_time, start + motion * wall_time, -FORWARD, n(0))),
        },
    ]
}

fn tilted_capsule_endpoints(cases: &mut Vec<RayCase>) {
    let start = Vector3::new(ratio(-1183, 4), ratio(-6451, 16), n(0));
    let normal = v(4, -3, 0) / n(5);
    let a = v(-3000, -4000, 0);
    let b = -a;
    for (order, ends) in [("ab", [a, b]), ("ba", [b, a])] {
        // The near side lies at 4x - 3y = 25. The first two motions
        // reach it at 5120/5119 and 51200/51201 respectively.
        for (label, motion, fraction) in [
            (
                "short",
                Vector3::new(ratio(2_455_061, 8192), ratio(6_555_361, 16_384), n(0)),
                None,
            ),
            (
                "entered",
                Vector3::new(ratio(9_822_405, 32_768), ratio(13_113_607, 32_768), n(0)),
                Some(ratio(51_200, 51_201)),
            ),
            (
                "flush",
                Vector3::new(ratio(1199, 4), ratio(6403, 16), n(0)),
                Some(n(1)),
            ),
        ] {
            cases.push(RayCase {
                id: format!("tilted-capsule-endpoint-{order}-{label}"),
                start,
                motion,
                struck: capsule(ends, n(5)),
                expected: fraction
                    .map(|fraction| (fraction, start + motion * fraction, normal, n(0))),
            });
        }
        for (label, d, meets) in [
            ("within", ratio(1, 128), true),
            ("limit", ratio(1, 64), true),
            ("beyond", ratio(1, 32), false),
        ] {
            let start = v(36, -3, 0) + x(d);
            let motion = v(-32, 0, 0);
            cases.push(RayCase {
                id: format!("tilted-capsule-endpoint-{order}-{label}"),
                start,
                motion,
                struck: capsule(ends, n(5)),
                expected: meets.then_some((n(1), start + motion, normal, n(0))),
            });
        }
    }
    let point = v(3, 4, 0) / n(256);
    let motion = v(8192, -16384, 0);
    let fraction = ratio(11, 16);
    cases.push(RayCase {
        id: "small-capsule-long-ray-normal".into(),
        start: point - motion * fraction,
        motion,
        struck: capsule([v(0, 0, -2), v(0, 0, 2)], ratio(5, 256)),
        expected: Some((fraction, point, point / ratio(5, 256), n(0))),
    });
}

fn rounded_triangle_rays(frame: Frame, cases: &mut Vec<RayCase>) {
    // Both stored coordinates of the review's middle corner satisfy y = 3x.
    // The corner frames require dyadic coordinates to keep that exact plane.
    let (middle_x, middle_y) = if frame.offset == STOP {
        (ratio(8, 25), ratio(24, 25))
    } else {
        (ratio(5, 16), ratio(15, 16))
    };
    let normal = v(3, -1, 0) / v(3, -1, 0).length();
    for height in [0, 1] {
        let corners = [
            v(1, 3, 0),
            Vector3::new(middle_x, middle_y, n(height)),
            v(2, 6, 0),
        ];
        for (order, corners) in [
            (0, corners),
            (1, [corners[1], corners[2], corners[0]]),
            (2, [corners[2], corners[0], corners[1]]),
        ] {
            for (label, start, motion, expected) in [
                ("edge-on", v(0, 0, 1), v(0, 0, -2), None),
                (
                    "transverse-at-vertex",
                    v(4, 2, 0),
                    v(-6, 2, 0),
                    (height != 0).then_some((ratio(1, 2), v(1, 3, 0), normal, n(0))),
                ),
            ] {
                cases.push(RayCase {
                    id: format!("triangle-rounded-{label}-{height}-{order}"),
                    start,
                    motion,
                    struck: triangle(corners),
                    expected,
                });
            }
        }
    }
}

fn wide_point_rays(cases: &mut Vec<RayCase>) {
    // The exact offset is (8192 + 1/512) times (1,1,7). Its z component
    // rounds at a coarser grid than x and y if the subtraction loses its tail.
    let start = v(-8192, -8192, -32768);
    let axis = v(1, 1, 7);
    let motion = axis * n(8193);
    let center = v(0, 0, 24576) + axis / n(512);
    let normal = -axis / axis.length();
    for (label, struck) in [
        ("sphere", sphere(center, n(0))),
        ("capsule", capsule([center; 2], n(0))),
        ("cuboid", cube(center, n(0))),
    ] {
        cases.push(RayCase {
            id: format!("wide-point-{label}-entry"),
            start,
            motion,
            struck,
            expected: Some(((n(8192) + ratio(1, 512)) / n(8193), center, normal, n(0))),
        });
    }
}

fn line_target_endpoints(cases: &mut Vec<RayCase>) {
    let axis = v(3, 7, 1);
    let start = -axis;
    let half_edge = v(0, 0, 4);
    let transverse = v(3, 7, 0);
    for (kind, struck, normal) in [
        (
            "capsule",
            capsule([-half_edge, half_edge], n(0)),
            -transverse / transverse.length(),
        ),
        (
            "cuboid",
            box_at(STOP, [STOP, STOP, half_edge]),
            -Vector3::AXES[1],
        ),
    ] {
        for (label, steps, meets) in [("within", 2, true), ("beyond", 4, false)] {
            // First entry is the origin, with overrun k*sqrt(59)/1024.
            let motion = axis * (n(1) - ratio(steps, 1024));
            cases.push(RayCase {
                id: format!("{kind}-oblique-line-endpoint-{label}"),
                start,
                motion,
                struck,
                expected: meets.then_some((n(1), start + motion, normal, n(0))),
            });
        }
    }
}

fn shallow_sphere_endpoints(cases: &mut Vec<RayCase>) {
    let radius = n(3569);
    let normal = v(-24, -3568, -81) / radius;
    // 3569² - 3568² - 81² = 24², so the first entry is at x = d.
    for (label, d, fraction) in [
        ("before", ratio(-1, 32), Some(ratio(1023, 1024))),
        ("flush", n(0), Some(n(1))),
        ("inside-allowance", ratio(1, 128), Some(n(1))),
        ("at-allowance", ratio(1, 64), Some(n(1))),
        ("outside-allowance", ratio(1, 32), None),
    ] {
        let center = v(24, 3568, 81) + x(d);
        let axis = v(0, 81, -3568);
        for (kind, struck) in [
            ("sphere", sphere(center, radius)),
            ("capsule", capsule([center; 2], radius)),
            (
                "capsule-side",
                capsule([center - axis, center + axis], radius),
            ),
        ] {
            cases.push(RayCase {
                id: format!("{kind}-shallow-endpoint-{label}"),
                start: v(-32, 0, 0),
                motion: v(32, 0, 0),
                struck,
                expected: fraction.map(|fraction| (fraction, x(d.min(n(0))), normal, n(0))),
            });
        }
    }
}

fn oblique_sphere_allowance(cases: &mut Vec<RayCase>, divisor: Number, scale: &str) {
    // The motion has length 35, so the centre's distance is 35/divisor.
    let motion = v(1, 18, 30);
    let center = motion / divisor;
    let tolerance = SweepGap::Tolerance.units();
    for (label, adjustment, meets) in [
        ("inside", ratio(1, 8192), true),
        ("at", n(0), true),
        ("outside", ratio(-1, 8192), false),
    ] {
        let radius = n(35) / divisor - tolerance + adjustment;
        for (kind, struck) in [
            ("sphere", sphere(center, radius)),
            ("capsule", capsule([center; 2], radius)),
        ] {
            cases.push(RayCase {
                id: format!("{kind}-oblique-allowance{scale}-{label}"),
                start: -motion,
                motion,
                struck,
                expected: meets.then_some((n(1), STOP, -motion / n(35), n(0))),
            });
        }
    }
}

fn sub_unit_sphere_allowance(cases: &mut Vec<RayCase>) {
    for (size, radius) in [
        ("small", ratio(1, 512)),
        ("quarter", ratio(1, 4)),
        ("half", ratio(1, 2)),
        ("near-unit", ratio(127, 128)),
    ] {
        for (label, d, fraction) in [
            ("before", ratio(-1, 32), Some(ratio(1023, 1024))),
            ("flush", n(0), Some(n(1))),
            ("inside", ratio(1, 128), Some(n(1))),
            ("at", ratio(1, 64), Some(n(1))),
            ("outside", ratio(1, 32), None),
        ] {
            let center = x(radius + d);
            for (kind, struck) in [
                ("sphere", sphere(center, radius)),
                ("capsule", capsule([center; 2], radius)),
            ] {
                cases.push(RayCase {
                    id: format!("{kind}-{size}-axial-allowance-{label}"),
                    start: x(n(-32)),
                    motion: x(n(32)),
                    struck,
                    expected: fraction.map(|fraction| (fraction, x(d.min(n(0))), -FORWARD, n(0))),
                });
            }
        }
    }
}

fn tilted_segment_rays(cases: &mut Vec<RayCase>) {
    let edge = v(1, 2, 3);
    let travel = v(4, 3, -1);
    let crossing = edge / n(2);
    let start = crossing - travel;
    for (kind, struck, normal) in [
        (
            "capsule",
            capsule([-edge, edge], n(0)),
            v(-7, -4, 5) / n(90).sqrt(),
        ),
        (
            "cuboid",
            box_at(STOP, [edge, STOP, STOP]),
            v(0, -3, 2) / n(13).sqrt(),
        ),
    ] {
        for (label, motion, fraction) in [
            ("continued", travel * n(2), Some(ratio(1, 2))),
            ("flush", travel, Some(n(1))),
            ("within", travel * ratio(1023, 1024), Some(n(1))),
            ("beyond", travel * ratio(1016, 1024), None),
            ("away", -travel, None),
        ] {
            cases.push(RayCase {
                id: format!("{kind}-tilted-line-{label}"),
                start,
                motion,
                struck,
                expected: fraction
                    .map(|fraction| (fraction, start + motion * fraction, normal, n(0))),
            });
        }
        for (label, shift) in [("skew", v(0, 0, 1) / n(512)), ("past-segment", edge)] {
            cases.push(RayCase {
                id: format!("{kind}-tilted-line-{label}"),
                start: start + shift,
                motion: travel * n(2),
                struck,
                expected: None,
            });
        }
        cases.push(RayCase {
            id: format!("{kind}-tilted-line-collinear"),
            start: edge * n(-2),
            motion: edge * n(2),
            struck,
            expected: Some((ratio(1, 2), -edge, -edge / edge.length(), n(0))),
        });
    }
}

fn oblique_ray_endpoints(cases: &mut Vec<RayCase>, turned_axis: Vector3) {
    for (kind, struck, endpoint, short_by, normal) in [
        (
            "sphere",
            sphere(v(2, 1, 4), n(1)),
            v(1, 1, 4),
            FORWARD,
            -FORWARD,
        ),
        (
            "capsule-side",
            capsule([v(2, 4, -1), v(2, 4, 1)], n(1)),
            v(1, 4, 0),
            FORWARD,
            -FORWARD,
        ),
        (
            "capsule-cap",
            capsule([v(1, 1, 2), v(1, 1, 4)], n(1)),
            v(1, 1, 1),
            Vector3::AXES[2],
            -Vector3::AXES[2],
        ),
        (
            "turned-capsule-side",
            capsule([v(0, 0, -9), v(2, 2, -9)], n(3)),
            v(1, 1, -6),
            -Vector3::AXES[2],
            Vector3::AXES[2],
        ),
        (
            "cuboid",
            cube(v(2, 1, 1), n(1)),
            v(1, 1, 1),
            FORWARD,
            -FORWARD,
        ),
        (
            "turned-cuboid",
            turned_box(),
            turned_axis,
            turned_axis,
            turned_axis / n(3),
        ),
    ] {
        let start = if kind == "turned-cuboid" {
            endpoint * n(2)
        } else {
            STOP
        };
        let motion = endpoint - start;
        let short_by = if kind == "turned-cuboid" {
            -short_by
        } else {
            short_by
        };
        let short_control = if kind == "sphere" {
            Vector3::new(ratio(127, 128), n(1), n(4))
        } else {
            motion / n(2)
        };
        for (label, travel, fraction) in [
            ("contact", motion, Some(n(1))),
            ("short", short_control, None),
            (
                "one-grid-short",
                motion - short_by * ratio(1, 512),
                Some(n(1)),
            ),
            (
                "sub-grid-short",
                motion - short_by * ratio(1, 1 << 20),
                Some(n(1)),
            ),
            ("continued", motion * n(2), Some(ratio(1, 2))),
        ] {
            let reported = if fraction == Some(n(1)) {
                start + travel
            } else {
                endpoint
            };
            let entry_normal = if matches!(kind, "sphere" | "capsule-side" | "capsule-cap")
                && fraction == Some(n(1))
            {
                // The known flush point is one unit from the sphere or cap
                // centre, or from the capsule's z axis in its xy section.
                let radial = normal + (reported - endpoint);
                let along = radial.dot(travel);
                let speed_squared = travel.dot(travel);
                let remaining = (radial.dot(radial) - n(1)).max(n(0));
                let extra =
                    remaining / (-along + (along * along - speed_squared * remaining).sqrt());
                radial + travel * extra
            } else {
                normal
            };
            cases.push(RayCase {
                id: format!("{kind}-endpoint-{label}"),
                start,
                motion: travel,
                struck,
                expected: fraction.map(|fraction| (fraction, reported, entry_normal, n(0))),
            });
        }
    }
}

fn axial_ray_endpoints(cases: &mut Vec<RayCase>) {
    let tolerance = SweepGap::Tolerance.units();
    for (length, delta) in [(n(32), ratio(1, 1 << 20)), (n(16384), ratio(1, 2048))] {
        for (label, d, fraction) in [
            (
                "before",
                -tolerance * n(2),
                Some(n(1) - tolerance * n(2) / length),
            ),
            ("flush", n(0), Some(n(1))),
            ("small-overrun", delta, Some(n(1))),
            ("limit", tolerance, Some(n(1))),
            ("miss", tolerance * n(2), None),
        ] {
            let center = x(n(1) + d);
            let plane = x(d);
            for (kind, struck) in [
                ("sphere", sphere(center, n(1))),
                ("cuboid", cube(center, n(1))),
                (
                    "capsule",
                    capsule([center - v(0, 1, 0), center + v(0, 1, 0)], n(1)),
                ),
                (
                    "triangle",
                    triangle([
                        plane + v(0, -1, -1),
                        plane + v(0, 1, -1),
                        plane + v(0, 0, 1),
                    ]),
                ),
            ] {
                let length_id = if length == n(32) { "32" } else { "16384" };
                cases.push(RayCase {
                    id: format!("{kind}-finite-{length_id}-{label}"),
                    start: x(-length),
                    motion: x(length),
                    struck,
                    expected: fraction.map(|fraction| (fraction, x(d.min(n(0))), -FORWARD, n(0))),
                });
            }
        }
    }
}

pub(crate) fn sweep_movers() -> [Shape; 3] {
    [
        sphere(STOP, n(1)),
        capsule([x(ratio(-1, 2)), x(ratio(1, 2))], ratio(1, 2)),
        cube(STOP, n(1)),
    ]
}

fn turned_triangle_sweep() -> SweepCase {
    let [a, b, c] = [v(1, 2, 5), v(40, -20, 0), v(100, 200, -100)].map(|edge| edge / n(8));
    SweepCase {
        id: "turned-cuboid-triangle-head-on".into(),
        mover: box_at(a * n(4), [a, b, c]),
        motion: a * n(-8),
        struck: triangle([b, c, -b - c]),
        struck_motion: STOP,
        expected: Some(SweepExpected {
            fraction: ratio(3, 8),
            normal: v(1, 2, 5) / n(30).sqrt(),
            point: None,
            precise: true,
        }),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct SweepExpected {
    pub(crate) fraction: Number,
    pub(crate) normal: Vector3,
    pub(crate) point: Option<Vector3>,
    pub(crate) precise: bool,
}

pub(crate) struct SweepCase {
    pub(crate) id: String,
    pub(crate) mover: Shape,
    pub(crate) motion: Vector3,
    pub(crate) struck: Shape,
    pub(crate) struck_motion: Vector3,
    pub(crate) expected: Option<SweepExpected>,
}

pub(crate) fn sweep_cases() -> Vec<SweepCase> {
    let mut cases = Vec::new();
    for (a, mover) in sweep_movers().into_iter().enumerate() {
        for (b, struck) in canonical_shapes().into_iter().enumerate() {
            let face_x = if b == 3 { 0 } else { -1 };
            let fraction = ratio(7 + face_x, 16);
            let contact_point = if a == 2 && b != 0 {
                None
            } else {
                Some(v(face_x, 0, 0))
            };
            let mover_y = if a == 1 { ratio(1, 2) } else { n(1) };
            let struck_y = n([1, 3, 2, 4][b]);
            let passing = Vector3::new(
                n(-8),
                struck_y + mover_y + SweepGap::Tolerance.units() * n(2),
                n(if b == 3 { -4 } else { 0 }),
            );
            for (label, start, motion, expected) in [
                (
                    "head",
                    v(-8, 0, 0),
                    v(16, 0, 0),
                    Some(SweepExpected {
                        fraction,
                        normal: -FORWARD,
                        point: contact_point,
                        precise: true,
                    }),
                ),
                (
                    "slant",
                    Vector3::new(n(-8), -fraction * n(4), n(0)),
                    v(16, 4, 0),
                    Some(SweepExpected {
                        fraction,
                        normal: -FORWARD,
                        point: contact_point,
                        precise: b >= 2,
                    }),
                ),
                ("pass", passing, v(16, 0, 0), None),
                ("leave", v(-8, 0, 0), v(-12, 0, 0), None),
            ] {
                cases.push(SweepCase {
                    id: format!("{a}-{b}-{label}"),
                    mover: mover.translated(start),
                    motion,
                    struck,
                    struck_motion: STOP,
                    expected,
                });
            }
            if b == 3 {
                cases.push(SweepCase {
                    id: format!("{a}-{b}-back"),
                    mover: mover.translated(v(8, 0, 0)),
                    motion: v(-16, 0, 0),
                    struck,
                    struck_motion: STOP,
                    expected: Some(SweepExpected {
                        fraction,
                        normal: FORWARD,
                        point: (a < 2).then_some(STOP),
                        precise: true,
                    }),
                });
            }
        }
    }
    let edge_triangle = triangle([STOP, v(0, 4, 0), v(0, 0, 4)]);
    for (obstacle, struck) in [("box", cube(STOP, n(1))), ("triangle", edge_triangle)] {
        for (feature, raw, magnitude, point) in [
            (
                "edge",
                v(-3, -4, 0),
                n(5),
                if obstacle == "box" {
                    v(-1, -1, 0)
                } else {
                    v(0, 0, 1)
                },
            ),
            (
                "corner",
                v(-2, -3, -6),
                n(7),
                if obstacle == "box" {
                    v(-1, -1, -1)
                } else {
                    STOP
                },
            ),
        ] {
            // Integer offsets along a 3:4 or 2:3:6 normal give exact touching coordinates.
            let direction = raw / magnitude;
            let start = point + raw * n(3);
            let ball = sphere(start, magnitude);
            let cap = capsule([start, start + raw], magnitude);
            for (kind, mover) in [("sphere", ball), ("capsule", cap)] {
                cases.push(SweepCase {
                    id: format!("{kind}-{obstacle}-{feature}"),
                    mover,
                    motion: raw * n(-4),
                    struck,
                    struck_motion: STOP,
                    expected: Some(SweepExpected {
                        fraction: ratio(1, 2),
                        normal: direction,
                        point: Some(point),
                        precise: true,
                    }),
                });
            }
            // Independent constraints first bind simultaneously for two touching
            // box faces, so their diagonal is the limiting separation direction.
            let offset = v(-1, -1, if feature == "corner" { -1 } else { 0 });
            let start = point + offset * n(9);
            cases.push(SweepCase {
                id: format!("box-{obstacle}-{feature}"),
                mover: cube(start, n(1)),
                motion: offset * n(-16),
                struck,
                struck_motion: STOP,
                expected: Some(SweepExpected {
                    fraction: ratio(1, 2),
                    normal: offset / offset.length(),
                    point: (feature == "corner").then_some(point),
                    precise: true,
                }),
            });
        }
    }

    for (index, (edges, squared_length)) in [
        ([v(1, 4, 3), v(4, -1, 0), v(3, 12, -17)], 26),
        ([v(1, 1, 3), v(1, -1, 0), v(3, 3, -2) / n(4)], 11),
        ([v(1, 3, 1), v(3, -1, 0), v(1, 3, -10) / n(4)], 11),
    ]
    .into_iter()
    .enumerate()
    {
        let [axis, ..] = edges;
        let turned = box_at(STOP, edges);
        cases.push(SweepCase {
            id: format!("turned-cuboids-head-on-{index}"),
            mover: turned.translated(axis * n(4)),
            motion: axis * n(-6),
            struck: turned,
            struck_motion: STOP,
            expected: Some(SweepExpected {
                fraction: ratio(1, 3),
                normal: axis / n(squared_length).sqrt(),
                point: None,
                precise: true,
            }),
        });
    }
    cases.push(turned_triangle_sweep());
    cases.push(SweepCase {
        id: "through-thick-cuboid".into(),
        mover: sphere(v(-10, 0, 0), n(1)),
        motion: v(20, 0, 0),
        struck: cube(STOP, n(3)),
        struck_motion: STOP,
        expected: Some(SweepExpected {
            fraction: ratio(3, 10),
            normal: -FORWARD,
            point: Some(v(-3, 0, 0)),
            precise: true,
        }),
    });
    for (id, struck) in [
        ("through-thin-triangle", face()),
        (
            "through-flat-box",
            box_at(STOP, [STOP, v(0, 2, 0), v(0, 0, 2)]),
        ),
    ] {
        let radius = ratio(1, 16);
        cases.push(SweepCase {
            id: id.into(),
            mover: sphere(v(-1249, 0, 0), radius),
            motion: v(1250, 0, 0),
            struck,
            struck_motion: STOP,
            expected: Some(SweepExpected {
                fraction: (n(1249) - radius) / n(1250),
                normal: -FORWARD,
                point: Some(STOP),
                precise: true,
            }),
        });
    }
    cases
}

pub(crate) struct DepthCase {
    pub(crate) id: &'static str,
    pub(crate) mover: Shape,
    pub(crate) struck: Shape,
    pub(crate) depth: Number,
    pub(crate) normal: Option<Vector3>,
    pub(crate) perpendicular_to: Vec<Vector3>,
}

pub(crate) fn depth_cases() -> Vec<DepthCase> {
    let half = ratio(1, 2);
    let ball = sphere(STOP, n(1));
    let big = cube(STOP, n(4));
    let near_face = x(n(3) + half);
    let mut cases = Vec::new();
    for (id, mover, struck, depth, normal) in [
        ("sphere-sphere", sphere(FORWARD, n(1)), ball, n(1), FORWARD),
        (
            "radii-cross",
            sphere(v(2, 0, 0), n(2)),
            capsule([v(0, -2, 0), v(0, 2, 0)], n(1)),
            n(1),
            FORWARD,
        ),
        ("cuboid-cuboid", cube(v(4, 0, 0), n(1)), big, n(1), FORWARD),
        (
            "capsule-cuboid",
            capsule([near_face + v(0, -6, 0), near_face + v(0, 6, 0)], half),
            big,
            n(1),
            FORWARD,
        ),
        (
            "sphere-cuboid",
            sphere(near_face, n(1)),
            big,
            n(1) + half,
            FORWARD,
        ),
        ("point-cuboid", sphere(near_face, n(0)), big, half, FORWARD),
        (
            "capsule-triangle",
            capsule([v(-1, 0, 0), v(3, 0, 0)], half),
            face(),
            n(1) + half,
            FORWARD,
        ),
        (
            "cuboid-triangle",
            cube(x(half), n(1)),
            face(),
            half,
            FORWARD,
        ),
        (
            "contained",
            cube(v(2, 0, 0), half),
            big,
            n(2) + half,
            FORWARD,
        ),
        ("separate", sphere(v(6, 0, 0), n(1)), big, n(0), STOP),
    ] {
        cases.push(DepthCase {
            id,
            mover,
            struck,
            depth,
            normal: Some(normal),
            perpendicular_to: Vec::new(),
        });
    }
    let flat = box_at(STOP, [v(3, 0, 0), v(0, 3, 0), STOP]);
    cases.push(DepthCase {
        id: "capsule-flat-cuboid",
        mover: capsule([v(-2, 0, 0), v(2, 0, 0)], n(1)),
        struck: flat,
        depth: n(1),
        normal: None,
        perpendicular_to: vec![FORWARD, v(0, 1, 0)],
    });
    for (id, line) in [
        ("capsule-x", v(2, 0, 0)),
        ("capsule-y", v(0, 2, 0)),
        ("capsule-z", v(0, 0, 2)),
        ("capsule-turned", v(3, 4, 0)),
    ] {
        cases.push(DepthCase {
            id,
            mover: ball,
            struck: capsule([-line, line], n(1)),
            depth: n(2),
            normal: None,
            perpendicular_to: vec![line / line.length()],
        });
    }
    cases.push(DepthCase {
        id: "collinear-capsules",
        mover: capsule([v(-3, 0, 0), v(3, 0, 0)], n(1)),
        struck: capsule([STOP, v(4, 0, 0)], n(1)),
        depth: n(2),
        normal: None,
        perpendicular_to: vec![FORWARD],
    });
    for (index, line) in [v(1, 1, 11), v(3, -7, 5)].into_iter().enumerate() {
        let ids = [
            ("skew-line-capsules", "skew-line-sphere"),
            ("reflected-line-capsules", "reflected-line-sphere"),
        ];
        for (id, mover, struck) in [
            (
                ids[index].0,
                capsule([line * n(-2), line * n(2)], n(1)),
                capsule([line * n(-3), line * n(4)], n(1)),
            ),
            (
                ids[index].1,
                ball,
                capsule([line * n(-2), line * n(3)], n(1)),
            ),
        ] {
            cases.push(DepthCase {
                id,
                mover,
                struck,
                depth: n(2),
                normal: None,
                perpendicular_to: vec![line / line.length()],
            });
        }
    }
    cases.push(DepthCase {
        id: "coincident-spheres",
        mover: ball,
        struck: ball,
        depth: n(2),
        normal: None,
        perpendicular_to: Vec::new(),
    });
    cases
}

/// Candidate start-contact cases use all twelve shape pairs at each requested gap.
pub(crate) fn start_cases(gap: SweepGap) -> Vec<SweepCase> {
    let mut cases = Vec::new();
    let tolerance = SweepGap::Tolerance.units();
    for (a, mover) in sweep_movers().into_iter().enumerate() {
        for (b, struck) in canonical_shapes().into_iter().enumerate() {
            let touch_x = if b == 3 { n(-1) } else { n(-2) };
            for (label, separation) in [
                ("close", gap.units() / n(2)),
                ("shallow", -tolerance / n(2)),
                ("clear", tolerance * n(2)),
            ] {
                for (index, motion) in [FORWARD, v(0, 1, 0), -FORWARD, STOP]
                    .into_iter()
                    .enumerate()
                {
                    if label == "clear" && index == 0 {
                        continue;
                    }
                    cases.push(SweepCase {
                        id: format!("{a}-{b}-{label}-{index}"),
                        mover: mover.translated(x(touch_x - separation)),
                        struck,
                        motion,
                        struck_motion: STOP,
                        expected: (label != "clear").then_some(SweepExpected {
                            fraction: n(0),
                            normal: -FORWARD,
                            point: None,
                            precise: true,
                        }),
                    });
                }
            }
        }
    }
    cases
}

pub(crate) fn moving_cases() -> Vec<SweepCase> {
    let ball = |at| sphere(at, ratio(1, 2));
    let mut cases = Vec::new();
    for (id, mover, motion, struck, struck_motion, expected) in [
        (
            "head",
            ball(STOP),
            v(6, 0, 0),
            ball(v(4, 0, 0)),
            v(-2, 0, 0),
            Some(SweepExpected {
                fraction: ratio(3, 8),
                normal: -FORWARD,
                point: Some(x(ratio(11, 4))),
                precise: true,
            }),
        ),
        (
            "overtake",
            ball(STOP),
            v(8, 0, 0),
            ball(v(3, 0, 0)),
            v(4, 0, 0),
            Some(SweepExpected {
                fraction: ratio(1, 2),
                normal: -FORWARD,
                point: Some(x(ratio(9, 2))),
                precise: true,
            }),
        ),
        (
            "cross",
            ball(v(-6, 0, 0)),
            v(12, 0, 0),
            ball(v(0, -8, 0)),
            v(0, 16, 0),
            Some(SweepExpected {
                fraction: ratio(9, 20),
                normal: Vector3::new(ratio(-3, 5), ratio(4, 5), n(0)),
                point: None,
                precise: false,
            }),
        ),
        (
            "slant",
            sweep_movers()[1].translated(v(-5, -2, 0)),
            v(4, 3, 0),
            cube(STOP, n(1)),
            v(-2, -1, 0),
            Some(SweepExpected {
                fraction: ratio(1, 2),
                normal: -FORWARD,
                point: Some(Vector3::new(n(-2), ratio(-1, 2), n(0))),
                precise: true,
            }),
        ),
        (
            "apart",
            ball(STOP),
            v(-3, 0, 0),
            ball(v(4, 0, 0)),
            v(2, 0, 0),
            None,
        ),
        (
            "together",
            ball(STOP),
            v(4, 0, 0),
            ball(v(2, 0, 0)),
            v(4, 0, 0),
            None,
        ),
    ] {
        cases.push(SweepCase {
            id: id.into(),
            mover,
            motion,
            struck,
            struck_motion,
            expected,
        });
    }
    cases
}

pub(crate) fn opposing_cases() -> [SweepCase; 2] {
    let diagonal = v(1, 1, 1);
    [
        ("opposing-solids", 32760, 50002, 8),
        ("opposing-points", DOMAIN_BOUND, 60000, 0),
    ]
    .map(|(id, corner, speed, radius)| {
        let extent = diagonal * n(corner);
        let motion = diagonal * n(speed);
        SweepCase {
            id: id.into(),
            mover: sphere(-extent, n(radius)),
            motion,
            struck: sphere(extent, n(radius)),
            struck_motion: -motion,
            expected: Some(SweepExpected {
                fraction: (n(corner) - n(radius) / diagonal.length()) / n(speed),
                normal: -diagonal / diagonal.length(),
                point: Some(STOP),
                precise: true,
            }),
        }
    })
}

pub(crate) fn domain_frames() -> [Frame; 8] {
    let [_, corners @ ..] = frames();
    corners.map(|frame| Frame {
        offset: STOP,
        ..frame
    })
}

pub(crate) fn depth_motions(normal: Vector3) -> [Vector3; 4] {
    let axis = if normal.x.abs() < ratio(3, 4) {
        FORWARD
    } else {
        v(0, 1, 0)
    };
    [-normal, normal.cross(axis), normal, STOP]
}
