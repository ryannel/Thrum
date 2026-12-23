//! Conservative inscribed diameters for the Sun caster size rule.

use glam::DVec3;
use std::collections::BTreeMap;

use super::super::mesh_arena::MeshVertex;

/// A sampled interior point gives a lower bound: no ball centred there can
/// cross the nearest triangle. Search at registration, independently of the Sun.
pub(in crate::synthetic) fn measure(
    vertices: &[MeshVertex],
    indices: &[u32],
    [minimum, maximum]: [[f32; 3]; 2],
) -> f32 {
    let minimum = DVec3::from_array(minimum.map(f64::from));
    let maximum = DVec3::from_array(maximum.map(f64::from));
    let span = maximum - minimum;
    let centre = (minimum + maximum) * 0.5;
    if span.max_element() == 0.0 {
        return 0.0;
    }
    let points: Vec<_> = vertices
        .iter()
        .map(|vertex| DVec3::from_array(vertex.position.map(f64::from)))
        .collect();
    let mut edges = BTreeMap::new();
    let mut triangles = Vec::with_capacity(indices.len() / 3);
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        let triangle = [a, b, c].map(|index| points[index as usize]);
        let [a, b, c] = triangle;
        let normal = (b - a).cross(c - a);
        if normal.length_squared() == 0.0 {
            continue;
        }
        triangles.push((triangle, normal.normalize()));
        for (a, b) in [(a, b), (b, c), (c, a)] {
            let key = |p: DVec3| p.to_array().map(|v| if v == 0.0 { 0 } else { v.to_bits() });
            let mut edge = [key(a), key(b)];
            edge.sort_unstable();
            edges.entry(edge).or_insert(([a, b], 0)).1 += 1;
        }
    }
    let Some(&(first, normal)) = triangles.first() else {
        return 0.0;
    };
    let closed = edges.values().all(|&(_, count)| count % 2 == 0);
    let boundary: Vec<_> = if closed {
        Vec::new()
    } else {
        if points
            .iter()
            .any(|&p| normal.dot(p - first[0]).abs() > 1e-10 * span.max_element())
        {
            return inward(open_diameter(&triangles, centre, span));
        }
        // An open flat surface is as wide as the disc it holds.
        edges
            .values()
            .filter_map(|&(edge, count)| (count % 2 != 0).then_some(edge))
            .collect()
    };

    let axis = DVec3::new(1.0, 0.357_406_744, 0.709_811_225).normalize();
    let mut best = 0.0_f64;
    for sample in samples(centre, span) {
        let point = if closed {
            sample
        } else {
            sample - normal * normal.dot(sample - first[0])
        };
        if closed {
            let mut intersections = 0;
            let mut radius_squared = f64::INFINITY;
            for &([a, b, c], normal) in &triangles {
                radius_squared =
                    radius_squared.min(triangle_distance_squared(point, [a, b, c], normal));
                if radius_squared <= best * best {
                    break;
                }
                let divisor = normal.dot(axis);
                if divisor.abs() > 1e-10 {
                    let ray = normal.dot(a - point) / divisor;
                    if ray > 0.0 && inside_triangle(point + ray * axis, [a, b, c], normal) {
                        intersections += 1;
                    }
                }
            }
            if intersections % 2 != 0 {
                best = best.max(radius_squared.sqrt());
            }
        } else if triangles
            .iter()
            .any(|&(triangle, normal)| inside_triangle(point, triangle, normal))
        {
            let radius_squared = boundary
                .iter()
                .map(|&edge| segment_distance_squared(point, edge))
                .fold(f64::INFINITY, f64::min);
            if radius_squared.is_finite() {
                best = best.max(radius_squared.sqrt());
            }
        }
    }
    inward(2.0 * best)
}

/// Round inward when recording a width in the GPU's precision.
#[expect(
    clippy::cast_possible_truncation,
    reason = "The mesh and GPU width use f32"
)]
fn inward(width: f64) -> f32 {
    ((1.0 - f64::from(f32::EPSILON)) * width) as f32
}

fn samples(centre: DVec3, span: DVec3) -> impl Iterator<Item = DVec3> {
    (0..125_u8).map(move |sample| {
        let step = |stride| f64::from(sample / stride % 5) - 2.0;
        centre + span * DVec3::new(step(25), step(5), step(1)) * 0.18
    })
}

/// How many triangles an open mesh's search may visit before it settles for
/// what it has. Terrain and scans are open too, and have millions.
const OPEN_SEARCH: usize = 4_000_000;

/// The width of a curved surface with a gap in it: the largest ball found on its
/// inside, where the surface covers more than half of the directions. That
/// ball counts when the surface covers nine tenths of them, so a crack or an open
/// tube end changes nothing. A surface that wraps around nothing that closely,
/// like a cup or a bent sheet, is as wide as the middle side of its box: it
/// casts by its face, not by its thickness.
fn open_diameter(triangles: &[([DVec3; 3], DVec3)], centre: DVec3, span: DVec3) -> f64 {
    let (mut best, mut best_cover) = (0.0_f64, 0.0);
    let searched = OPEN_SEARCH / triangles.len().max(1);
    for point in samples(centre, span).take(searched.max(1)) {
        let mut radius_squared = f64::INFINITY;
        for &(triangle, normal) in triangles {
            radius_squared = radius_squared.min(triangle_distance_squared(point, triangle, normal));
            if radius_squared <= best * best {
                break;
            }
        }
        if radius_squared > best * best {
            let cover = coverage(point, triangles);
            if cover > 0.5 {
                (best, best_cover) = (radius_squared.sqrt(), cover);
            }
        }
    }
    if best_cover > 0.9 {
        2.0 * best
    } else {
        let mut sides = span.to_array();
        sides.sort_unstable_by(f64::total_cmp);
        sides[1]
    }
}

/// How much of the sphere around `point` the triangles cover, counting each by
/// its facing (van Oosterom and Strackee's solid angle): one inside a closed
/// surface, and nothing outside it.
fn coverage(point: DVec3, triangles: &[([DVec3; 3], DVec3)]) -> f64 {
    let angle: f64 = triangles
        .iter()
        .map(|&(triangle, _)| {
            let [a, b, c] = triangle.map(|corner| corner - point);
            let (la, lb, lc) = (a.length(), b.length(), c.length());
            let volume = a.dot(b.cross(c));
            let base = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
            2.0 * volume.atan2(base)
        })
        .sum();
    angle.abs() / (2.0 * std::f64::consts::TAU)
}

fn inside_triangle(p: DVec3, [a, b, c]: [DVec3; 3], n: DVec3) -> bool {
    [(a, b), (b, c), (c, a)]
        .into_iter()
        .all(|(a, b)| (b - a).cross(p - a).dot(n) >= 0.0)
}

fn segment_distance_squared(p: DVec3, [a, b]: [DVec3; 2]) -> f64 {
    let d = b - a;
    let fraction = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
    p.distance_squared(a + d * fraction)
}

fn triangle_distance_squared(p: DVec3, [a, b, c]: [DVec3; 3], n: DVec3) -> f64 {
    let depth = n.dot(p - a);
    if inside_triangle(p - depth * n, [a, b, c], n) {
        depth * depth
    } else {
        [[a, b], [b, c], [c, a]]
            .into_iter()
            .map(|edge| segment_distance_squared(p, edge))
            .fold(f64::INFINITY, f64::min)
    }
}
