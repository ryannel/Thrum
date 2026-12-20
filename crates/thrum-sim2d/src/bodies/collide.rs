//! Contact manifolds for every pair of shapes, after Box2D 3's collider: up to two points,
//! each with its separation and the features that touch. The normal points from the first
//! body toward the second.
//!
//! A box, a capsule and a convex polygon are each a hull: points with a rounding radius
//! (a capsule is two points rounded by its radius). So there are three routines: two
//! circles, a hull and a circle, and two hulls.
use super::Body;
use super::math::{add, dot, half, length, neg, scale, sub, vector};
use super::shape::{BodyShape, Hull};
use thrum_core::profile::{Number as N, Vector};

/// Below this separation two hulls are treated as overlapping and clipped; above it the
/// closest features are found first, so a corner meeting a corner gets its own normal.
const CLIP_SLOP: N = N::literal(0.0005);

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
    fn one(normal: Vector, point: Vector, separation: N, feature: u32) -> Self {
        Self {
            normal,
            count: 1,
            points: [
                ManifoldPoint {
                    point,
                    separation,
                    feature,
                },
                ManifoldPoint::default(),
            ],
        }
    }
    fn flipped(mut self) -> Self {
        self.normal = neg(self.normal);
        self
    }
    fn moved(mut self, origin: Vector) -> Self {
        for point in &mut self.points[..self.count] {
            point.point = add(point.point, origin);
        }
        self
    }
}

fn hull(body: &Body, origin: Vector) -> Option<Hull> {
    Hull::of(&body.shape, body.position, body.rotation, origin)
}

/// The manifold of two bodies, keeping points whose gap is at most `margin`.
pub(super) fn collide(a: &Body, b: &Body, margin: N) -> Manifold {
    // Work about the first body's centre, so far from the origin nothing is lost.
    let origin = a.position;
    let manifold = match (a.shape, b.shape) {
        (BodyShape::Circle { radius: ra }, BodyShape::Circle { radius: rb }) => {
            circles(Vector::default(), ra, sub(b.position, origin), rb, margin)
        }
        (_, BodyShape::Circle { radius }) => hull_circle(
            &hull(a, origin).expect("a hull"),
            sub(b.position, origin),
            radius,
            margin,
        ),
        (BodyShape::Circle { radius }, _) => hull_circle(
            &hull(b, origin).expect("a hull"),
            Vector::default(),
            radius,
            margin,
        )
        .flipped(),
        _ => hulls(
            &hull(a, origin).expect("a hull"),
            &hull(b, origin).expect("a hull"),
            margin,
        ),
    };
    manifold.moved(origin)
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
    Manifold::one(normal, point, separation, 0)
}

/// A hull against a circle at `centre`; the normal points from the hull to the circle.
fn hull_circle(hull: &Hull, centre: Vector, radius: N, margin: N) -> Manifold {
    let count = hull.count;
    let mut edge = 0;
    let mut separation = dot(hull.normals[0], sub(centre, hull.points[0]));
    for i in 1..count {
        let s = dot(hull.normals[i], sub(centre, hull.points[i]));
        if s > separation {
            separation = s;
            edge = i;
        }
    }
    if separation - hull.radius - radius > margin {
        return Manifold::default();
    }
    let v1 = hull.points[edge];
    let v2 = hull.points[(edge + 1) % count];
    let u1 = dot(sub(centre, v1), sub(v2, v1));
    let u2 = dot(sub(centre, v2), sub(v1, v2));
    let corner = if u1 < N::ZERO && separation > N::ZERO {
        Some(v1)
    } else if u2 < N::ZERO && separation > N::ZERO {
        Some(v2)
    } else {
        None
    };
    let (normal, on_hull) = if let Some(vertex) = corner {
        let d = sub(centre, vertex);
        let distance = length(d);
        if distance - hull.radius - radius > margin || distance == N::ZERO {
            return Manifold::default();
        }
        let normal = scale(d, N::ONE / distance);
        (normal, add(vertex, scale(normal, hull.radius)))
    } else {
        let normal = hull.normals[edge];
        let depth = dot(sub(centre, v1), normal);
        (normal, add(centre, scale(normal, hull.radius - depth)))
    };
    let on_circle = sub(centre, scale(normal, radius));
    let gap = dot(sub(on_circle, on_hull), normal);
    if gap > margin {
        return Manifold::default();
    }
    let point = scale(add(on_hull, on_circle), half());
    Manifold::one(normal, point, gap, 0)
}

/// The edge of `one` along which `other` lies farthest out, and how far.
fn farthest_edge(one: &Hull, other: &Hull) -> (usize, N) {
    let mut best = (0, N::ZERO);
    for edge in 0..one.count {
        let normal = one.normals[edge];
        let start = one.points[edge];
        let mut deepest = dot(normal, sub(other.points[0], start));
        for point in &other.points[1..other.count] {
            deepest = deepest.min(dot(normal, sub(*point, start)));
        }
        if edge == 0 || deepest > best.1 {
            best = (edge, deepest);
        }
    }
    best
}

/// The edge of `hull` whose normal points most against `direction`.
fn incident_edge(hull: &Hull, direction: Vector) -> usize {
    let mut edge = 0;
    let mut least = dot(direction, hull.normals[0]);
    for (i, normal) in hull.normals.iter().enumerate().take(hull.count).skip(1) {
        let along = dot(direction, *normal);
        if along < least {
            least = along;
            edge = i;
        }
    }
    edge
}

/// A contact point's features, the first body's before the second's. As in Box2D 3 the
/// id does not say which hull gave the reference face, so a pair lying flat on each other
/// keeps its impulses when the choice of face changes from tick to tick.
/// `reference` and `incident` index the hull that gave the reference face and the other.
fn feature(reference: usize, incident: usize, flip: bool) -> u32 {
    let (first, second) = if flip {
        (incident, reference)
    } else {
        (reference, incident)
    };
    let first = u32::try_from(first).expect("edge index");
    let second = u32::try_from(second).expect("edge index");
    first | (second << 4)
}

/// The closest points of two segments and where along each they lie, after Box2D 3.
struct Closest {
    first: Vector,
    second: Vector,
    along_first: N,
    along_second: N,
}

fn closest(p1: Vector, q1: Vector, p2: Vector, q2: Vector) -> Closest {
    let d1 = sub(q1, p1);
    let d2 = sub(q2, p2);
    let r = sub(p1, p2);
    let dd1 = dot(d1, d1);
    let dd2 = dot(d2, d2);
    let rd1 = dot(r, d1);
    let rd2 = dot(r, d2);
    let tiny = N::literal(f32::EPSILON) * N::literal(f32::EPSILON);
    let (f1, f2) = if dd1 < tiny || dd2 < tiny {
        if dd1 >= tiny {
            ((-rd1 / dd1).clamp(N::ZERO, N::ONE), N::ZERO)
        } else if dd2 >= tiny {
            (N::ZERO, (rd2 / dd2).clamp(N::ZERO, N::ONE))
        } else {
            (N::ZERO, N::ZERO)
        }
    } else {
        let d12 = dot(d1, d2);
        let denominator = dd1 * dd2 - d12 * d12;
        let mut f1 = if denominator == N::ZERO {
            N::ZERO
        } else {
            ((d12 * rd2 - rd1 * dd2) / denominator).clamp(N::ZERO, N::ONE)
        };
        let mut f2 = (d12 * f1 + rd2) / dd2;
        if f2 < N::ZERO {
            f2 = N::ZERO;
            f1 = (-rd1 / dd1).clamp(N::ZERO, N::ONE);
        } else if f2 > N::ONE {
            f2 = N::ONE;
            f1 = ((d12 - rd1) / dd1).clamp(N::ZERO, N::ONE);
        }
        (f1, f2)
    };
    Closest {
        first: add(p1, scale(d1, f1)),
        second: add(p2, scale(d2, f2)),
        along_first: f1,
        along_second: f2,
    }
}

/// Two hulls, after Box2D 3's polygon collider: the axis of least overlap names a
/// reference edge on one and an incident edge on the other; apart, a corner against a
/// corner gets a normal between the two, and otherwise the incident edge is clipped to
/// the reference edge's sides.
fn hulls(a: &Hull, b: &Hull, margin: N) -> Manifold {
    let radius = a.radius + b.radius;
    let (edge_a, gap_a) = farthest_edge(a, b);
    if gap_a > margin + radius {
        return Manifold::default();
    }
    let (edge_b, gap_b) = farthest_edge(b, a);
    if gap_b > margin + radius {
        return Manifold::default();
    }
    // Prefer the first body's face unless the second's is clearly better.
    let flip = gap_b > gap_a + CLIP_SLOP;
    let (reference, edge, incident) = if flip { (b, edge_b, a) } else { (a, edge_a, b) };
    let other_edge = incident_edge(incident, reference.normals[edge]);
    let gap = gap_a.max(gap_b);
    if gap > CLIP_SLOP {
        let v11 = reference.points[edge];
        let v12 = reference.points[(edge + 1) % reference.count];
        let v21 = incident.points[other_edge];
        let v22 = incident.points[(other_edge + 1) % incident.count];
        let near = closest(v11, v12, v21, v22);
        let ends = |f: N| f == N::ZERO || f == N::ONE;
        if ends(near.along_first) && ends(near.along_second) {
            // A corner against a corner.
            let d = sub(near.second, near.first);
            let distance = length(d);
            if distance - radius > margin || distance == N::ZERO {
                return Manifold::default();
            }
            let normal = scale(d, N::ONE / distance);
            let on_reference = add(near.first, scale(normal, reference.radius));
            let on_incident = sub(near.second, scale(normal, incident.radius));
            let corner_first = usize::from(near.along_first == N::ONE);
            let corner_second = usize::from(near.along_second == N::ONE);
            let manifold = Manifold::one(
                normal,
                scale(add(on_reference, on_incident), half()),
                distance - radius,
                feature(
                    (edge + corner_first) % reference.count,
                    (other_edge + corner_second) % incident.count,
                    flip,
                ) | (1 << 13),
            );
            return if flip { manifold.flipped() } else { manifold };
        }
    }
    clip(reference, edge, incident, other_edge, flip, margin)
}

fn clip(
    reference: &Hull,
    edge: usize,
    incident: &Hull,
    other_edge: usize,
    flip: bool,
    margin: N,
) -> Manifold {
    let i11 = edge;
    let i12 = (edge + 1) % reference.count;
    let i21 = other_edge;
    let i22 = (other_edge + 1) % incident.count;
    let normal = reference.normals[i11];
    let v11 = reference.points[i11];
    let v12 = reference.points[i12];
    let v21 = incident.points[i21];
    let v22 = incident.points[i22];
    let tangent = vector(-normal.y, normal.x);
    let lower1 = N::ZERO;
    let upper1 = dot(sub(v12, v11), tangent);
    // The incident edge runs against the tangent, since both hulls wind anticlockwise.
    let upper2 = dot(sub(v21, v11), tangent);
    let lower2 = dot(sub(v22, v11), tangent);
    let span = upper2 - lower2;
    let tiny = N::literal(f32::EPSILON);
    if upper2 < lower1 || upper1 < lower2 || span <= tiny {
        // The edges do not face each other: keep one point between their closest points.
        let near = closest(v11, v12, v21, v22);
        let separation = dot(sub(near.second, near.first), normal);
        let gap = separation - reference.radius - incident.radius;
        if gap > margin {
            return Manifold::default();
        }
        let point = add(
            near.second,
            scale(
                normal,
                (reference.radius - incident.radius - separation) * half(),
            ),
        );
        let manifold = Manifold::one(normal, point, gap, feature(i11, i21, flip) | (1 << 14));
        return if flip { manifold.flipped() } else { manifold };
    }
    let lerp = |from: Vector, to: Vector, t: N| add(from, scale(sub(to, from), t));
    let lower = if lower2 < lower1 {
        lerp(v22, v21, (lower1 - lower2) / span)
    } else {
        v22
    };
    let upper = if upper2 > upper1 {
        lerp(v22, v21, (upper1 - lower2) / span)
    } else {
        v21
    };
    let separation_lower = dot(sub(lower, v11), normal);
    let separation_upper = dot(sub(upper, v11), normal);
    let r1 = reference.radius;
    let r2 = incident.radius;
    let radius = r1 + r2;
    // Each point midway between the two surfaces.
    let lower = add(lower, scale(normal, (r1 - r2 - separation_lower) * half()));
    let upper = add(upper, scale(normal, (r1 - r2 - separation_upper) * half()));
    let candidates = if flip {
        [
            (upper, separation_upper - radius, feature(i12, i21, true)),
            (lower, separation_lower - radius, feature(i11, i22, true)),
        ]
    } else {
        [
            (lower, separation_lower - radius, feature(i11, i22, false)),
            (upper, separation_upper - radius, feature(i12, i21, false)),
        ]
    };
    let mut manifold = Manifold {
        normal: if flip { neg(normal) } else { normal },
        ..Manifold::default()
    };
    for (point, separation, id) in candidates {
        if separation <= margin {
            manifold.points[manifold.count] = ManifoldPoint {
                point,
                separation,
                feature: id | (1 << 15),
            };
            manifold.count += 1;
        }
    }
    manifold
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(value: f32) -> N {
        N::literal(value)
    }
    fn v(x: f32, y: f32) -> Vector {
        vector(n(x), n(y))
    }
    fn at(shape: BodyShape, x: f32, y: f32) -> Body {
        Body::dynamic(shape, N::ONE).at(v(x, y))
    }

    #[test]
    fn a_box_resting_on_a_box_has_two_points_and_an_upward_normal() {
        let floor = at(BodyShape::Box { half: v(5.0, 0.5) }, 0.0, -0.5);
        let block = at(BodyShape::Box { half: v(0.5, 0.5) }, 0.0, 0.49);
        let m = collide(&floor, &block, n(0.02));
        assert_eq!(m.count, 2);
        assert_eq!(m.normal, v(0.0, 1.0));
        for p in &m.points[..2] {
            assert!(
                (p.separation + n(0.01)).abs() < n(1e-5),
                "{:?}",
                p.separation
            );
        }
    }

    #[test]
    fn a_capsule_lying_on_a_box_has_two_points() {
        let floor = at(BodyShape::Box { half: v(5.0, 0.5) }, 0.0, -0.5);
        let capsule = at(
            BodyShape::Capsule {
                half_length: n(0.5),
                radius: n(0.25),
            },
            0.0,
            0.25,
        );
        let m = collide(&floor, &capsule, n(0.02));
        assert_eq!(m.count, 2);
        assert_eq!(m.normal, v(0.0, 1.0));
        assert!(m.points[0].separation.abs() < n(1e-5));
    }

    #[test]
    fn corners_apart_meet_along_the_line_between_them() {
        let a = at(BodyShape::Box { half: v(0.5, 0.5) }, 0.0, 0.0);
        let b = at(BodyShape::Box { half: v(0.5, 0.5) }, 1.5, 1.5);
        let m = collide(&a, &b, n(1.0));
        assert_eq!(m.count, 1);
        assert!((m.normal.x - m.normal.y).abs() < n(1e-6));
        assert!((m.points[0].separation - n(std::f32::consts::SQRT_2 * 0.5)).abs() < n(1e-5));
    }
}
