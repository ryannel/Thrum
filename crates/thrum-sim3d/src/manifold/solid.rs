//! Contact with a hull, and between two solids where one is a hull.
use thrum_core::profile::Number;

use super::clip::{
    CandidatePoint, ClipPoly, ClipVertex, clip_polygon_against_plane, clip_segment_against_plane,
    closest_segment_segment, reduce_to_four,
};
use super::{ContactManifold, ManifoldPoint, pack_feature, single_point_manifold};
use crate::{
    Shape, Vector3,
    convex::{MAX_HULL_CORNERS, Rim, Solid, core},
    n,
};

/// The most corners when one face of a solid is cut by the sides of another's.
pub(super) const MAX_SOLID_VERTS: usize = 2 * MAX_HULL_CORNERS;
/// How much deeper an edge pair must be before it is taken over two faces, as for boxes.
const EDGE_BIAS: Number = Number::literal(0.002);
/// Two faces this much alike in depth go to the first.
const TIE: Number = Number::literal(1.0 / 16_384.0);
/// Edges closer to parallel than this sine meet as faces do.
const PARALLEL: Number = Number::literal(1.0 / 1024.0);

fn origin(first: Shape, second: Shape) -> Vector3 {
    (crate::query::center(first) + crate::query::center(second)) * (Number::ONE / n(2))
}

/// A face's sides as planes that look out of it.
fn sides<'s>(
    solid: &'s Solid,
    face: &'s [u8],
    normal: Vector3,
) -> impl Iterator<Item = (u16, Vector3, Vector3)> + 's {
    let ends = face.iter().zip(face.iter().cycle().skip(1));
    (0_u16..).zip(ends).filter_map(move |(side, (&from, &to))| {
        let from = solid.corner(from);
        let out = (solid.corner(to) - from).cross(normal).unit()?;
        Some((side, from, out))
    })
}

/// A ball or a capsule against a hull.
pub(super) fn line_solid(line: Shape, hull: Shape, margin: Number) -> ContactManifold {
    let half = Number::ONE / n(2);
    let origin = origin(line, hull);
    let (core_of, solid) = (Solid::new(line, origin), Solid::new(hull, origin));
    let radius = line.radius();
    let (normal, separation, on_hull) = match core(&core_of, &solid) {
        Ok([on_line, on_hull]) => {
            let away = on_line - on_hull;
            let length = away.length();
            (away / length, length - radius, on_hull)
        }
        Err((normal, depth)) => {
            let deepest = core_of.corners()[core_of.farthest(-normal)];
            (normal, -depth - radius, deepest + normal * depth)
        }
    };
    if separation > margin {
        return ContactManifold::default();
    }
    // A capsule that lies on a face stands on two points of it.
    if let [from, to] = *core_of.corners()
        && let Some((index, face, out)) = solid.facing(-normal)
        && out.dot(normal) > Number::literal(0.98)
        && (to - from)
            .unit()
            .is_some_and(|along| along.dot(out).abs() < Number::literal(0.05))
    {
        let mut interval = (Number::ZERO, Number::ONE, 0_u16, 1_u16);
        let over = sides(&solid, face, out).all(|(side, point, out)| {
            clip_segment_against_plane(from, to, point, out, 2 + side, &mut interval)
        });
        let (start, end, start_feature, end_feature) = interval;
        if over && end - start > Number::literal(1.0e-4) {
            let mut manifold = ContactManifold {
                normal: -out,
                ..ContactManifold::default()
            };
            for (at, feature) in [(start, start_feature), (end, end_feature)] {
                let at = from + (to - from) * at;
                let separation = (at - solid.corner(face[0])).dot(out) - radius;
                if separation <= margin {
                    let index = u16::try_from(index).expect("a face of a hull");
                    manifold.points[usize::from(manifold.count)] = ManifoldPoint {
                        point: origin + (at - out * (radius + separation * half)),
                        separation,
                        feature: pack_feature(4, feature, index),
                    };
                    manifold.count += 1;
                }
            }
            if !manifold.is_empty() {
                return manifold;
            }
        }
    }
    single_point_manifold(
        -normal,
        origin + (on_hull + normal * (separation * half)),
        separation,
        pack_feature(5, 0, 0),
    )
}

#[derive(Clone, Copy)]
enum By {
    /// A face of the first solid or of the second.
    Face(bool, usize),
    Edges(Rim, Rim),
}

/// Two solids with faces: hulls, boxes and triangles.
pub(super) fn solid_solid(first: Shape, second: Shape, margin: Number) -> ContactManifold {
    let origin = origin(first, second);
    let solids = [Solid::new(first, origin), Solid::new(second, origin)];
    // Out of the face, and how far apart the two are along it.
    let mut best: Option<(Number, Vector3, By)> = None;
    // The ground's own face goes before a face of what stands on it.
    let order = if matches!(second, Shape::Triangle { .. }) {
        [1, 0]
    } else {
        [0, 1]
    };
    for own in order {
        let (solid, other) = (&solids[own], &solids[1 - own]);
        for (index, face) in solid.faces().enumerate() {
            let Some(out) = solid.normal(face) else {
                continue;
            };
            let apart = -other.reach(-out) - solid.corner(face[0]).dot(out);
            if apart > margin {
                return ContactManifold::default();
            }
            if best.is_none_or(|(most, ..)| apart > most + TIE) {
                best = Some((apart, out, By::Face(own == 1, index)));
            }
        }
    }
    let Some((face_apart, ..)) = best else {
        return ContactManifold::default();
    };
    let mut rims = [Rim::default(); super::super::convex::MAX_EDGES];
    let mut count = 0;
    for (rim, own) in rims.iter_mut().zip(solids[1].rims()) {
        *rim = own;
        count += 1;
    }
    let mut most = face_apart + EDGE_BIAS;
    for a in solids[0].rims() {
        for b in &rims[..count] {
            let cross = a.along.cross(b.along);
            let forward = a.leads(cross) && b.leads(-cross);
            let back = || a.leads(-cross) && b.leads(cross);
            if !(forward || back()) {
                continue;
            }
            let size = cross.length();
            if size <= PARALLEL * a.along.length() * b.along.length() {
                continue;
            }
            let out = if forward { cross } else { -cross } / size;
            let apart = (b.start - a.start).dot(out);
            if apart > margin {
                return ContactManifold::default();
            }
            if apart > most {
                most = apart;
                best = Some((apart, out, By::Edges(a, *b)));
            }
        }
    }
    let Some((apart, out, by)) = best else {
        return ContactManifold::default();
    };
    match by {
        By::Edges(a, b) => {
            let (on_a, on_b, _, _) =
                closest_segment_segment(a.start, a.start + a.along, b.start, b.start + b.along);
            single_point_manifold(
                out,
                origin + (on_a + on_b) * (Number::ONE / n(2)),
                apart,
                pack_feature(2, feature(a.index), feature(b.index)),
            )
        }
        By::Face(of_second, index) => {
            let [ground, stander] = if of_second {
                [&solids[1], &solids[0]]
            } else {
                [&solids[0], &solids[1]]
            };
            let mut manifold = on_face(ground, stander, (index, out), (!of_second, margin));
            for point in &mut manifold.points[..usize::from(manifold.count)] {
                point.point = origin + point.point;
            }
            manifold.normal = if of_second { -out } else { out };
            manifold
        }
    }
}

fn feature(index: usize) -> u16 {
    u16::try_from(index).expect("a hull has fewer than a hundred faces and edges")
}

/// The points where `stander` rests on a face of `ground`, about the pair's origin.
fn on_face(
    ground: &Solid,
    stander: &Solid,
    (index, out): (usize, Vector3),
    (ground_is_first, margin): (bool, Number),
) -> ContactManifold {
    let half = Number::ONE / n(2);
    let Some(face) = ground.faces().nth(index) else {
        return ContactManifold::default();
    };
    let Some((_, resting, _)) = stander.facing(out) else {
        return ContactManifold::default();
    };
    let of_ground = feature(index);
    let mut poly = ClipPoly::<MAX_SOLID_VERTS>::new();
    for &corner in resting {
        let of_stander = u16::from(corner);
        let (feat_a, feat_b) = if ground_is_first {
            (of_ground, of_stander)
        } else {
            (of_stander, of_ground)
        };
        poly.push(ClipVertex {
            pos: stander.corner(corner),
            feat_a,
            feat_b,
        });
    }
    let faces = feature(MAX_HULL_CORNERS);
    for (side, point, out) in sides(ground, face, out) {
        let edge = 64 + of_ground * faces + side;
        poly = clip_polygon_against_plane(&poly, point, out, ground_is_first, edge);
    }
    let base = ground.corner(face[0]);
    let mut candidates = [CandidatePoint::default(); MAX_SOLID_VERTS];
    let mut count = 0;
    for vertex in &poly.verts[..poly.count] {
        let separation = (vertex.pos - base).dot(out);
        if separation <= margin {
            candidates[count] = CandidatePoint {
                pos: vertex.pos - out * (separation * half),
                separation,
                feature: pack_feature(1, vertex.feat_a, vertex.feat_b),
            };
            count += 1;
        }
    }
    let (kept, count) = reduce_to_four(&candidates[..count], out);
    let mut manifold = ContactManifold {
        count: u8::try_from(count).expect("four points"),
        ..ContactManifold::default()
    };
    for (point, kept) in manifold.points.iter_mut().zip(&kept[..count]) {
        *point = ManifoldPoint {
            point: kept.pos,
            separation: kept.separation,
            feature: kept.feature,
        };
    }
    manifold
}
