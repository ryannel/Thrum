//! Contact against one flat face, whichever axis would separate the pair best.
use thrum_core::profile::{Number, StateEncode};

use super::clip::{
    CandidatePoint, ClipPoly, ClipVertex, MAX_CLIP_VERTS, clip_polygon_against_plane,
    clip_segment_against_plane, reduce_to_four,
};
use super::cuboid::LocalBox;
use super::solid::MAX_SOLID_VERTS;
use super::{ContactManifold, ManifoldPoint, pack_feature, single_point_manifold};
use crate::{QueryError, Shape, Vector3, convex::Solid, n, shape::validate_point};

/// Feature identity of a triangle's or quad's face, as the other routines give it.
const FACE_FEATURE: u16 = 6;
/// How far past an edge a sphere's centre may be and still count as over the face, so that a
/// sphere on the edge between two faces is over at least one of them.
const ON_EDGE: Number = Number::literal(1.0 / 16_384.0);

/// Contact points between `shape` and one side of the flat convex polygon `corners`.
///
/// Unlike [`contact_manifold`](super::contact_manifold) the normal is always the face's own,
/// on the side that holds the shape's centre, and only the part of the shape over the face
/// makes contact. A caller whose polygon is one facet of a larger surface uses this where the
/// best separating axis would point along the surface into the next facet.
///
/// Bit `i` of `open` lets the face reach past edge `i`, from corner `i` to the next, which is
/// right where the surface folds up towards the shape at that edge. A polygon without area, or
/// with other than three or four corners, makes no contact.
///
/// # Errors
/// Returns [`QueryError`] when the shape is invalid, out of domain or a triangle, a corner is
/// out of domain, or `margin` is negative or not finite.
pub fn face_contact_manifold(
    shape: Shape,
    corners: &[Vector3],
    open: u8,
    margin: Number,
) -> Result<ContactManifold, QueryError> {
    shape.validate()?;
    if !margin.is_finite() {
        return Err(QueryError::NonFinite);
    }
    if margin < Number::ZERO {
        return Err(QueryError::MoveDistanceNegative);
    }
    if !(3..=4).contains(&corners.len()) {
        return Ok(ContactManifold::default());
    }
    for &corner in corners {
        validate_point(corner)?;
    }
    let half = Number::ONE / n(2);
    let center = match shape {
        Shape::Sphere { center, .. }
        | Shape::Cuboid { center, .. }
        | Shape::Hull { center, .. } => center,
        Shape::Capsule { ends, .. } => (ends[0] + ends[1]) * half,
        Shape::Triangle { .. } => return Err(QueryError::TriangleMover),
    };
    let origin = (center + corners[0]) * half;
    let mut local = [Vector3::ZERO; 4];
    for (out, &corner) in local.iter_mut().zip(corners) {
        *out = corner - origin;
    }
    let Some(face) = Face::new(&local[..corners.len()], center - origin, open) else {
        return Ok(ContactManifold::default());
    };
    Ok(match shape {
        Shape::Sphere { center, radius } => face.sphere(center - origin, radius, origin, margin),
        Shape::Capsule { ends, radius } => {
            face.capsule(ends.map(|end| end - origin), radius, origin, margin)
        }
        Shape::Cuboid { center, half_edges } => {
            let cuboid = LocalBox::new(center, half_edges, origin);
            let (axis, sign) = cuboid.incident_face(face.normal);
            face.polygon::<MAX_CLIP_VERTS>(cuboid.face_quad(axis, sign), origin, margin)
        }
        Shape::Hull { .. } => {
            let solid = Solid::new(shape, origin);
            let Some((_, nearest, _)) = solid.facing(face.normal) else {
                return Ok(ContactManifold::default());
            };
            let corners = nearest.iter();
            let corners = corners.map(|&corner| (solid.corner(corner), u16::from(corner)));
            face.polygon::<MAX_SOLID_VERTS>(corners, origin, margin)
        }
        Shape::Triangle { .. } => ContactManifold::default(),
    })
}

struct Face {
    base: Vector3,
    /// Out of the face, towards the shape.
    normal: Vector3,
    /// Outward side planes of the closed edges, by edge.
    sides: [Option<(Vector3, Vector3)>; 4],
}

impl Face {
    fn new(corners: &[Vector3], center: Vector3, open: u8) -> Option<Self> {
        let wound = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .unit()?;
        let mut sides = [None; 4];
        for (edge, side) in sides.iter_mut().enumerate().take(corners.len()) {
            if open & (1 << edge) == 0 {
                let along = corners[(edge + 1) % corners.len()] - corners[edge];
                *side = along.cross(wound).unit().map(|out| (corners[edge], out));
            }
        }
        let above = (center - corners[0]).dot(wound) >= Number::ZERO;
        Some(Self {
            base: corners[0],
            normal: if above { wound } else { -wound },
            sides,
        })
    }

    fn height(&self, point: Vector3) -> Number {
        (point - self.base).dot(self.normal)
    }

    fn closed_sides(&self) -> impl Iterator<Item = (u16, Vector3, Vector3)> + '_ {
        self.sides
            .iter()
            .zip(0_u16..)
            .filter_map(|(side, edge)| side.map(|(point, out)| (edge, point, out)))
    }

    fn sphere(
        &self,
        center: Vector3,
        radius: Number,
        origin: Vector3,
        margin: Number,
    ) -> ContactManifold {
        let separation = self.height(center) - radius;
        if separation > margin
            || self
                .closed_sides()
                .any(|(_, point, out)| (center - point).dot(out) > ON_EDGE)
        {
            return ContactManifold::default();
        }
        let half = Number::ONE / n(2);
        single_point_manifold(
            -self.normal,
            origin + (center - self.normal * (radius + separation * half)),
            separation,
            pack_feature(0, 0, FACE_FEATURE),
        )
    }

    fn capsule(
        &self,
        ends: [Vector3; 2],
        radius: Number,
        origin: Vector3,
        margin: Number,
    ) -> ContactManifold {
        let mut interval = (Number::ZERO, Number::ONE, 0_u16, 1_u16);
        for (edge, point, out) in self.closed_sides() {
            if !clip_segment_against_plane(ends[0], ends[1], point, out, 2 + edge, &mut interval) {
                return ContactManifold::default();
            }
        }
        let (from, to, from_feature, to_feature) = interval;
        let half = Number::ONE / n(2);
        let mut manifold = ContactManifold {
            normal: -self.normal,
            ..ContactManifold::default()
        };
        for (at, feature) in [(from, from_feature), (to, to_feature)] {
            let center = ends[0] + (ends[1] - ends[0]) * at;
            let separation = self.height(center) - radius;
            if separation <= margin {
                manifold.points[usize::from(manifold.count)] = ManifoldPoint {
                    point: origin + (center - self.normal * (radius + separation * half)),
                    separation,
                    feature: pack_feature(4, feature, FACE_FEATURE),
                };
                manifold.count += 1;
            }
        }
        if manifold.count == 0 {
            return ContactManifold::default();
        }
        manifold
    }

    /// Contact with the face of a solid that looks at this one.
    fn polygon<const N: usize>(
        &self,
        corners: impl IntoIterator<Item = (Vector3, u16)>,
        origin: Vector3,
        margin: Number,
    ) -> ContactManifold {
        let mut poly = ClipPoly::<N>::new();
        for (pos, corner) in corners {
            poly.push(ClipVertex {
                pos,
                feat_a: corner,
                feat_b: FACE_FEATURE,
            });
        }
        for (edge, point, out) in self.closed_sides() {
            poly = clip_polygon_against_plane(&poly, point, out, false, 16 + edge);
        }
        let half = Number::ONE / n(2);
        let mut candidates = [CandidatePoint::default(); N];
        let mut count = 0;
        for vertex in &poly.verts[..poly.count] {
            let separation = self.height(vertex.pos);
            if separation <= margin {
                candidates[count] = CandidatePoint {
                    pos: vertex.pos - self.normal * (separation * half),
                    separation,
                    feature: pack_feature(1, vertex.feat_a, vertex.feat_b),
                };
                count += 1;
            }
        }
        if count == 0 {
            return ContactManifold::default();
        }
        let (kept, count) = reduce_to_four(&candidates[..count], self.normal);
        let mut manifold = ContactManifold {
            normal: -self.normal,
            count: u8::try_from(count).expect("four points"),
            ..ContactManifold::default()
        };
        for (out, point) in manifold.points.iter_mut().zip(&kept[..count]) {
            *out = ManifoldPoint {
                point: origin + point.pos,
                separation: point.separation,
                feature: point.feature,
            };
        }
        manifold
    }
}
