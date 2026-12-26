//! Contacts where surfaces meet, so a body crosses a seam as if the ground were whole.
//!
//! A pair test sees one primitive at a time. To it, the edge between two floor triangles is the
//! edge of a plate, and a crate sliding over that edge gets a contact facing along the floor.
//! Two static boxes side by side make the same false step. Here each contact is judged against
//! the surfaces around it. The edge of a triangle can only push a body along a direction that
//! points into none of the surfaces that meet there. A box can only push from where it stands
//! clear of the surface that the body is on, as a kerb and a wall do and the next tile of a floor
//! does not. A contact that fails is replaced by the primitive's own face contact, or dropped
//! when the body is not over that face, because the primitive it is over makes the real contact.
use thrum_core::profile::{Number as N, StateEncode};
use thrum_sim3d::{ContactManifold, ManifoldPoint, Shape, Vector3, face_contact_manifold};

/// How far a direction may lean into neighbouring ground, as a sine, before it is refused.
/// Any lean that is let through rolls a ball resting on the seam away from it, so this is only
/// rounding. Refusing a sound contact costs nothing, because the face contact replaces it.
const LEAN: N = N::literal(1.0 / 16_384.0);
/// Largest component by which a normal may differ from the triangle's own and still be it.
const SAME_NORMAL: N = N::literal(1.0 / 65_536.0);
/// How far rounding may move a contact point, near the origin and as a share of the coordinates.
/// Beside a corner the least error in the point turns the direction to that corner by more than
/// `LEAN`, and a real edge would be refused.
const ROUNDING: N = N::literal(1.0 / 1_048_576.0);
const ROUNDING_SHARE: N = N::literal(1.0 / 8_388_608.0);
/// Distance within which a primitive passes through a contact point, near the origin.
const MEETS: N = N::literal(1.0 / 1024.0);
/// How far a box may stand above a surface the body is on and still be level with it.
///
/// Boxes are laid by hand, so they miss each other by more than a mesh's shared corners do. For a
/// body so thin that this is most of its width, it is a share of the body's least half width.
const LIP: N = N::literal(1.0 / 256.0);
const LIP_SHARE: N = N::literal(0.5);
/// The same distance as a share of the coordinates, for contacts far from the origin.
const MEETS_SHARE: N = N::literal(1.0 / 2_097_152.0);
/// How far along an edge a primitive must follow it to count as sharing that edge.
const EDGE_PROBE: N = N::literal(0.05);
/// How far above a neighbour's surface to look for more of a box.
const CLEAR: N = N::literal(0.05);
/// How much deeper than the best separating axis a face contact may be. Past this the primitive
/// was touched at its rim, and pushing the body out through the face would throw it.
const DEEPER: N = N::literal(0.01);
/// Half the height a triangle's open edge is given, so that it can meet a cuboid as a face.
const RIM: N = N::literal(0.01);

/// Where a surface comes from. The order is the one contacts are judged in.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum SurfaceId {
    Level {
        piece: u64,
        primitive: u32,
    },
    /// One part of a static or kinematic body, by its slot in the tick's index.
    Body {
        slot: usize,
    },
}

/// A level primitive, or a part of a static or kinematic body, near a dynamic body's part.
#[derive(Clone, Copy)]
pub(super) struct Surface {
    pub(super) id: SurfaceId,
    pub(super) shape: Shape,
    /// Its place among the level's pieces, for what is made of it. Zero for a body's part.
    pub(super) piece: usize,
}

/// Judge `manifold`, between `part` and `near[index]`, against the primitives in `near`.
pub(super) fn settle_on_surface(
    manifold: ContactManifold,
    part: Shape,
    index: usize,
    near: &[Surface],
    margin: N,
) -> ContactManifold {
    if manifold.is_empty() {
        return manifold;
    }
    match near[index].shape {
        Shape::Triangle { corners } => {
            settle_on_triangle(manifold, part, corners, index, near, margin)
        }
        Shape::Cuboid { center, half_edges } => {
            settle_on_box(manifold, part, (center, half_edges), index, near, margin)
        }
        Shape::Sphere { .. } | Shape::Capsule { .. } | Shape::Hull { .. } => manifold,
    }
}

fn settle_on_triangle(
    manifold: ContactManifold,
    part: Shape,
    corners: [Vector3; 3],
    index: usize,
    near: &[Surface],
    margin: N,
) -> ContactManifold {
    let Some(face) = unit((corners[1] - corners[0]).cross(corners[2] - corners[0])) else {
        return manifold;
    };
    let up = if (middle(part) - corners[0]).dot(face) >= N::ZERO {
        face
    } else {
        -face
    };
    let lean = manifold.normal + up;
    if lean.x.abs().max(lean.y.abs()).max(lean.z.abs()) <= SAME_NORMAL {
        return manifold;
    }
    let mut kept = ContactManifold {
        normal: manifold.normal,
        ..ContactManifold::default()
    };
    let mut open = 0;
    for &point in manifold.points() {
        let at = on_primitive(near[index].shape, &manifold, point);
        // A point inside this triangle's own area is no edge, so only its face can push there.
        if points_into(near[index].shape, at, -manifold.normal)
            || points_into_ground(at, -manifold.normal, index, near)
        {
            open |= open_edges(at, corners, up, index, near);
        } else {
            keep(&mut kept, point);
        }
    }
    if !kept.is_empty() {
        return kept;
    }
    let found = on_face(part, &corners, open, margin, deepest(&manifold));
    if found.is_empty() && matches!(part, Shape::Cuboid { .. } | Shape::Hull { .. }) {
        return on_rim(part, corners, face, index, near, margin);
    }
    found
}

/// A cuboid's contact with the open edges of a triangle, met as the narrow sides of a plate.
///
/// Beside a corner along such an edge the best separating axis can be one of the cuboid's own,
/// which leans into the next triangle and is refused though the edge is there.
fn on_rim(
    part: Shape,
    corners: [Vector3; 3],
    face: Vector3,
    index: usize,
    near: &[Surface],
    margin: N,
) -> ContactManifold {
    let rise = face * RIM;
    let mut best = ContactManifold::default();
    for edge in 0..3 {
        let (from, to) = (corners[edge], corners[(edge + 1) % 3]);
        let side = [from - rise, to - rise, to + rise, from + rise];
        let Ok(found) = face_contact_manifold(part, &side, 0, margin) else {
            continue;
        };
        let meets_ground = |point: &ManifoldPoint| {
            let at = nearest_on_segment(from, to, point.point);
            points_into(near[index].shape, at, -found.normal)
                || points_into_ground(at, -found.normal, index, near)
        };
        if !found.is_empty()
            && (best.is_empty() || deepest(&found) > deepest(&best))
            && !found.points().iter().any(meets_ground)
        {
            best = found;
        }
    }
    best
}

/// Drop the points at which the box is only level with a surface the part is on. If none is left,
/// fall back to the box's own faces.
fn settle_on_box(
    manifold: ContactManifold,
    part: Shape,
    (center, half_edges): (Vector3, [Vector3; 3]),
    index: usize,
    near: &[Surface],
    margin: N,
) -> ContactManifold {
    if near.len() < 2 {
        return manifold;
    }
    let kept = stepped_points(&manifold, part, index, near);
    if !kept.is_empty() {
        return kept;
    }
    let mut best = ContactManifold::default();
    for axis in 0..3 {
        let toward = (middle(part) - center).dot(half_edges[axis]);
        let out = if toward >= N::ZERO {
            half_edges[axis]
        } else {
            -half_edges[axis]
        };
        let (u, w) = (half_edges[(axis + 1) % 3], half_edges[(axis + 2) % 3]);
        let base = center + out;
        let face = [base - u - w, base + u - w, base + u + w, base - u + w];
        let found = on_face(part, &face, 0, margin, deepest(&manifold));
        let found = stepped_points(&found, part, index, near);
        if !found.is_empty() && (best.is_empty() || deepest(&found) > deepest(&best)) {
            best = found;
        }
    }
    best
}

/// The points of `manifold` where the box `near[index]` is a step or a floor of its own, and not
/// level with a surface the part is on.
///
/// A neighbour that the push leans into does not settle it: a floor beside a wall and a tile
/// beside a tile both have one. They differ in whether the box stands clear of the neighbour's
/// surface at the contact, as the floor does of the wall and the tile does not.
fn stepped_points(
    manifold: &ContactManifold,
    part: Shape,
    index: usize,
    near: &[Surface],
) -> ContactManifold {
    let (shape, out) = (near[index].shape, -manifold.normal);
    let lip = LIP.min(least_half_width(part) * LIP_SHARE);
    let level_with = |other: Shape, at: Vector3| {
        let reach = reach(lip, at);
        let mut sides = sides_facing(other, middle(part)).into_iter().flatten();
        sides.any(|(base, up)| {
            let height = |at: Vector3| (at - base).dot(up);
            let beside = height(at).abs() <= reach || (nearest(other, at) - at).length() <= reach;
            if !beside || !points_into(other, at, out - up * out.dot(up)) {
                return false;
            }
            // Across the push, to where the box would stand clear if it went that far. A box that
            // drops away from that line was touched on its rim, and has a face to push with.
            let along = up - out * up.dot(out);
            let clear = (CLEAR - height(at)) / along.dot(along);
            let ahead = nearest(shape, at + along * clear);
            height(ahead) <= reach || leans(at, ahead, -out)
        })
    };
    let mut kept = ContactManifold {
        normal: manifold.normal,
        ..ContactManifold::default()
    };
    for &point in manifold.points() {
        let at = on_primitive(shape, manifold, point);
        let mut others = near.iter().enumerate().filter(|&(other, _)| other != index);
        if !others.any(|(_, surface)| level_with(surface.shape, at)) {
            keep(&mut kept, point);
        }
    }
    kept
}

/// The sides of a surface that face `from`, each as a point on it and its unit normal.
fn sides_facing(shape: Shape, from: Vector3) -> [Option<(Vector3, Vector3)>; 3] {
    let mut sides = [None; 3];
    match shape {
        Shape::Triangle { corners } => {
            let face = unit((corners[1] - corners[0]).cross(corners[2] - corners[0]));
            sides[0] = face.map(|face| {
                let above = (from - corners[0]).dot(face) >= N::ZERO;
                (corners[0], if above { face } else { -face })
            });
        }
        Shape::Cuboid { center, half_edges } => {
            for (side, edge) in sides.iter_mut().zip(half_edges) {
                let away = (from - center).dot(edge);
                if away.abs() > edge.dot(edge) {
                    let edge = if away >= N::ZERO { edge } else { -edge };
                    *side = unit(edge).map(|up| (center + edge, up));
                }
            }
        }
        Shape::Sphere { .. } | Shape::Capsule { .. } | Shape::Hull { .. } => {}
    }
    sides
}

fn on_face(
    part: Shape,
    corners: &[Vector3],
    open: u8,
    margin: N,
    separation: N,
) -> ContactManifold {
    match face_contact_manifold(part, corners, open, margin) {
        Ok(found) if !found.is_empty() && deepest(&found) >= separation.min(N::ZERO) - DEEPER => {
            found
        }
        _ => ContactManifold::default(),
    }
}

/// Whether a push along `out` at `at` would drive into a primitive that meets `near[index]` there.
fn points_into_ground(at: Vector3, out: Vector3, index: usize, near: &[Surface]) -> bool {
    neighbours_at(at, reach(MEETS, at), index, near).any(|shape| points_into(shape, at, out))
}

/// Whether the way from `at` to `to` goes along `out` by more than rounding.
fn leans(at: Vector3, to: Vector3, out: Vector3) -> bool {
    let away = to - at;
    away.dot(out) > LEAN * away.length() + ROUNDING + largest(at) * ROUNDING_SHARE
}

/// Whether `shape`, which passes through `at`, reaches further along `out` than `at` does.
///
/// A flat-sided shape is the hull of its corners, so its corners answer for all of it.
fn points_into(shape: Shape, at: Vector3, out: Vector3) -> bool {
    let past = |corner: Vector3| leans(at, corner, out);
    match shape {
        Shape::Triangle { corners } => corners.into_iter().any(past),
        Shape::Cuboid { center, half_edges } => {
            // The corner furthest along `out` leans into it most of all but at a grazing angle.
            let furthest = half_edges.iter().fold(center, |corner, &edge| {
                if edge.dot(out) >= N::ZERO {
                    corner + edge
                } else {
                    corner - edge
                }
            });
            past(furthest)
        }
        Shape::Hull { .. } => past(shape.farthest(out)),
        Shape::Sphere { .. } | Shape::Capsule { .. } => false,
    }
}

/// The edges of `corners` through `at` where the surface folds up, out of `up`'s plane.
///
/// Past such an edge the triangle's plane runs below the ground the body is over, so a body
/// about to reach the fold can already be held off the plane.
fn open_edges(
    at: Vector3,
    corners: [Vector3; 3],
    up: Vector3,
    index: usize,
    near: &[Surface],
) -> u8 {
    let reach = reach(MEETS, at);
    let mut open = 0;
    for edge in 0..3 {
        let (from, to) = (corners[edge], corners[(edge + 1) % 3]);
        let on_edge = nearest_on_segment(from, to, at);
        if (on_edge - at).length() > reach {
            continue;
        }
        let far = if (to - at).length() >= (from - at).length() {
            to
        } else {
            from
        };
        let length = (far - at).length();
        let along = at + (far - at) * (EDGE_PROBE.min(length) / length);
        let mut folds_up = false;
        let mut runs_on = false;
        for shape in neighbours_at(at, reach, index, near) {
            if (nearest(shape, along) - along).length() > reach {
                continue;
            }
            let rises = points_into(shape, at, up);
            folds_up |= rises;
            runs_on |= !rises;
        }
        if folds_up && !runs_on {
            open |= 1 << edge;
        }
    }
    open
}

fn neighbours_at(
    at: Vector3,
    reach: N,
    index: usize,
    near: &[Surface],
) -> impl Iterator<Item = Shape> + '_ {
    near.iter()
        .enumerate()
        .filter(move |&(other, primitive)| {
            other != index && (nearest(primitive.shape, at) - at).length() <= reach
        })
        .map(|(_, primitive)| primitive.shape)
}

/// The point of the primitive's surface that `point` of `manifold` was measured from.
fn on_primitive(shape: Shape, manifold: &ContactManifold, point: ManifoldPoint) -> Vector3 {
    let half = N::ONE / N::from_i32(2);
    nearest(
        shape,
        point.point + manifold.normal * (point.separation * half),
    )
}

/// Nearest point of a level primitive to `at`.
fn nearest(shape: Shape, at: Vector3) -> Vector3 {
    match shape {
        Shape::Triangle { corners } => nearest_on_triangle(corners, at),
        Shape::Cuboid { center, half_edges } => {
            let from = at - center;
            half_edges.iter().fold(center, |found, &edge| {
                let square = edge.dot(edge);
                if square == N::ZERO {
                    return found;
                }
                found + edge * (from.dot(edge) / square).clamp(-N::ONE, N::ONE)
            })
        }
        Shape::Hull { .. } => shape.nearest(at),
        Shape::Sphere { center, .. } => center,
        Shape::Capsule { ends, .. } => nearest_on_segment(ends[0], ends[1], at),
    }
}

fn nearest_on_triangle(corners: [Vector3; 3], at: Vector3) -> Vector3 {
    if let Some(face) = unit((corners[1] - corners[0]).cross(corners[2] - corners[0])) {
        let inside = (0..3).all(|edge| {
            let (from, to) = (corners[edge], corners[(edge + 1) % 3]);
            (to - from).cross(at - from).dot(face) >= N::ZERO
        });
        if inside {
            return at - face * (at - corners[0]).dot(face);
        }
    }
    let mut best = nearest_on_segment(corners[0], corners[1], at);
    for (from, to) in [(corners[1], corners[2]), (corners[2], corners[0])] {
        let found = nearest_on_segment(from, to, at);
        if (found - at).length() < (best - at).length() {
            best = found;
        }
    }
    best
}

fn nearest_on_segment(from: Vector3, to: Vector3, at: Vector3) -> Vector3 {
    let along = to - from;
    let square = along.dot(along);
    if square == N::ZERO {
        return from;
    }
    from + along * ((at - from).dot(along) / square).clamp(N::ZERO, N::ONE)
}

/// `near_origin` widened by what rounding costs at `at`.
fn reach(near_origin: N, at: Vector3) -> N {
    near_origin + largest(at) * MEETS_SHARE
}

fn largest(at: Vector3) -> N {
    at.x.abs().max(at.y.abs()).max(at.z.abs())
}

fn middle(part: Shape) -> Vector3 {
    match part {
        Shape::Sphere { center, .. }
        | Shape::Cuboid { center, .. }
        | Shape::Hull { center, .. } => center,
        Shape::Capsule { ends, .. } => (ends[0] + ends[1]) * (N::ONE / N::from_i32(2)),
        Shape::Triangle { corners } => corners[0],
    }
}

fn least_half_width(part: Shape) -> N {
    match part {
        Shape::Sphere { radius, .. } | Shape::Capsule { radius, .. } => radius,
        Shape::Cuboid { half_edges, .. } => half_edges
            .into_iter()
            .map(Vector3::length)
            .fold(LIP / LIP_SHARE, N::min),
        Shape::Hull { .. } => part.inner_radius().min(LIP / LIP_SHARE),
        Shape::Triangle { .. } => N::ZERO,
    }
}

fn deepest(manifold: &ContactManifold) -> N {
    manifold
        .points()
        .iter()
        .fold(N::literal(1.0e30), |low, point| low.min(point.separation))
}

fn keep(manifold: &mut ContactManifold, point: ManifoldPoint) {
    manifold.points[usize::from(manifold.count)] = point;
    manifold.count += 1;
}

pub(super) fn unit(v: Vector3) -> Option<Vector3> {
    let length = v.length();
    (length.is_finite() && length > N::ZERO).then(|| v / length)
}
