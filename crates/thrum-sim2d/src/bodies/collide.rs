//! Contact manifolds for circles and boxes: up to two points, each with its separation
//! and the features that touch. The normal points from the first body toward the second.
use super::math::{add, dot, half, length, neg, scale, sub, vector};
use super::{Body, BodyShape, Rotation};
use thrum_core::profile::{Number as N, Vector};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ManifoldPoint {
    /// World point midway between the two surfaces.
    pub(super) point: Vector,
    /// Signed gap along the normal; negative when the shapes overlap.
    pub(super) separation: N,
    /// Which features touch, to carry impulses from tick to tick.
    pub(super) feature: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Manifold {
    pub(super) normal: Vector,
    pub(super) count: usize,
    pub(super) points: [ManifoldPoint; 2],
}

impl Manifold {
    fn one(normal: Vector, point: Vector, separation: N) -> Self {
        Self {
            normal,
            count: 1,
            points: [
                ManifoldPoint {
                    point,
                    separation,
                    feature: 0,
                },
                ManifoldPoint::default(),
            ],
        }
    }
    fn flipped(mut self) -> Self {
        self.normal = neg(self.normal);
        self
    }
}

/// The manifold of two bodies, keeping points whose gap is at most `margin`.
pub(super) fn collide(a: &Body, b: &Body, margin: N) -> Manifold {
    match (a.shape, b.shape) {
        (BodyShape::Circle { radius: ra }, BodyShape::Circle { radius: rb }) => {
            circles(a.position, ra, b.position, rb, margin)
        }
        (BodyShape::Box { half }, BodyShape::Circle { radius }) => {
            box_circle(a.position, a.rotation, half, b.position, radius, margin)
        }
        (BodyShape::Circle { radius }, BodyShape::Box { half }) => {
            box_circle(b.position, b.rotation, half, a.position, radius, margin).flipped()
        }
        (BodyShape::Box { half: ha }, BodyShape::Box { half: hb }) => boxes(
            &corners(a.position, a.rotation, ha),
            &corners(b.position, b.rotation, hb),
            a.rotation,
            b.rotation,
            margin,
        ),
    }
}

fn circles(a: Vector, ra: N, b: Vector, rb: N, margin: N) -> Manifold {
    let d = sub(b, a);
    let distance = length(d);
    let separation = distance - ra - rb;
    if separation > margin {
        return Manifold::default();
    }
    let normal = if distance > N::ZERO {
        scale(d, N::ONE / distance)
    } else {
        vector(N::ZERO, N::ONE)
    };
    let point = add(a, scale(normal, ra + separation * half()));
    Manifold::one(normal, point, separation)
}

fn box_circle(
    position: Vector,
    rotation: Rotation,
    extent: Vector,
    centre: Vector,
    radius: N,
    margin: N,
) -> Manifold {
    let local = rotation.unrotate(sub(centre, position));
    // Faces in a fixed order, so ties resolve the same on every device.
    let faces = [
        (local.x - extent.x, vector(N::ONE, N::ZERO)),
        (local.y - extent.y, vector(N::ZERO, N::ONE)),
        (-local.x - extent.x, vector(-N::ONE, N::ZERO)),
        (-local.y - extent.y, vector(N::ZERO, -N::ONE)),
    ];
    let mut best = faces[0];
    for face in &faces[1..] {
        if face.0 > best.0 {
            best = *face;
        }
    }
    if best.0 > radius + margin {
        return Manifold::default();
    }
    let (normal, separation) = if best.0 <= N::ZERO {
        (best.1, best.0 - radius)
    } else {
        let closest = vector(
            local.x.clamp(-extent.x, extent.x),
            local.y.clamp(-extent.y, extent.y),
        );
        let d = sub(local, closest);
        let distance = length(d);
        if distance > N::ZERO {
            (scale(d, N::ONE / distance), distance - radius)
        } else {
            (best.1, best.0 - radius)
        }
    };
    if separation > margin {
        return Manifold::default();
    }
    let point = sub(local, scale(normal, radius + separation * half()));
    Manifold::one(
        rotation.rotate(normal),
        add(position, rotation.rotate(point)),
        separation,
    )
}

/// A box's corners anticlockwise from its lower left, in the world.
fn corners(position: Vector, rotation: Rotation, extent: Vector) -> [Vector; 4] {
    [
        vector(-extent.x, -extent.y),
        vector(extent.x, -extent.y),
        vector(extent.x, extent.y),
        vector(-extent.x, extent.y),
    ]
    .map(|corner| add(position, rotation.rotate(corner)))
}

/// The outward normal of edge `i`, from corner `i` to corner `i + 1`, in the world.
fn edge_normal(rotation: Rotation, edge: usize) -> Vector {
    let local = match edge {
        0 => vector(N::ZERO, -N::ONE),
        1 => vector(N::ONE, N::ZERO),
        2 => vector(N::ZERO, N::ONE),
        _ => vector(-N::ONE, N::ZERO),
    };
    rotation.rotate(local)
}

/// The edge of `one` along which `other` lies farthest out, and how far.
fn farthest_edge(one: &[Vector; 4], rotation: Rotation, other: &[Vector; 4]) -> (usize, N) {
    let mut best = (0, N::ZERO);
    for (edge, start) in one.iter().enumerate() {
        let normal = edge_normal(rotation, edge);
        let mut deepest = dot(normal, sub(other[0], *start));
        for corner in &other[1..] {
            deepest = deepest.min(dot(normal, sub(*corner, *start)));
        }
        if edge == 0 || deepest > best.1 {
            best = (edge, deepest);
        }
    }
    best
}

#[derive(Clone, Copy)]
struct Clipped {
    point: Vector,
    id: u32,
}

/// Keep the part of a segment on the inner side of a line, `dot(normal, v) <= offset`.
fn clip(segment: [Clipped; 2], normal: Vector, offset: N, id: u32) -> Option<[Clipped; 2]> {
    let d0 = dot(normal, segment[0].point) - offset;
    let d1 = dot(normal, segment[1].point) - offset;
    let mut out = [segment[0]; 2];
    let mut count = 0;
    if d0 <= N::ZERO {
        out[count] = segment[0];
        count += 1;
    }
    if d1 <= N::ZERO {
        out[count] = segment[1];
        count += 1;
    }
    if count == 1 && d0 != d1 {
        let t = d0 / (d0 - d1);
        out[count] = Clipped {
            point: add(
                segment[0].point,
                scale(sub(segment[1].point, segment[0].point), t),
            ),
            id,
        };
        count += 1;
    }
    (count == 2).then_some(out)
}

fn boxes(
    a: &[Vector; 4],
    b: &[Vector; 4],
    rotation_a: Rotation,
    rotation_b: Rotation,
    margin: N,
) -> Manifold {
    let (edge_a, gap_a) = farthest_edge(a, rotation_a, b);
    if gap_a > margin {
        return Manifold::default();
    }
    let (edge_b, gap_b) = farthest_edge(b, rotation_b, a);
    if gap_b > margin {
        return Manifold::default();
    }
    // Prefer the first body's face unless the second's is clearly better.
    let flip = gap_b > gap_a + N::literal(0.0005);
    let (reference, rotation_r, edge, incident, rotation_i) = if flip {
        (b, rotation_b, edge_b, a, rotation_a)
    } else {
        (a, rotation_a, edge_a, b, rotation_b)
    };
    let normal = edge_normal(rotation_r, edge);
    let mut incident_edge = 0;
    let mut least = dot(normal, edge_normal(rotation_i, 0));
    for candidate in 1..4 {
        let along = dot(normal, edge_normal(rotation_i, candidate));
        if along < least {
            least = along;
            incident_edge = candidate;
        }
    }
    let segment = [
        Clipped {
            point: incident[incident_edge],
            id: 0,
        },
        Clipped {
            point: incident[(incident_edge + 1) % 4],
            id: 1,
        },
    ];
    let start = reference[edge];
    let end = reference[(edge + 1) % 4];
    let tangent = vector(-normal.y, normal.x);
    let Some(segment) = clip(segment, neg(tangent), -dot(tangent, start), 2) else {
        return Manifold::default();
    };
    let Some(segment) = clip(segment, tangent, dot(tangent, end), 3) else {
        return Manifold::default();
    };
    let front = dot(normal, start);
    let mut manifold = Manifold {
        normal: if flip { neg(normal) } else { normal },
        ..Manifold::default()
    };
    for clipped in segment {
        let separation = dot(normal, clipped.point) - front;
        if separation <= margin {
            let feature = u32::try_from(edge).expect("edge index")
                | (u32::try_from(incident_edge).expect("edge index") << 4)
                | (clipped.id << 8)
                | (u32::from(flip) << 12);
            manifold.points[manifold.count] = ManifoldPoint {
                point: sub(clipped.point, scale(normal, separation * half())),
                separation,
                feature,
            };
            manifold.count += 1;
        }
    }
    manifold
}
