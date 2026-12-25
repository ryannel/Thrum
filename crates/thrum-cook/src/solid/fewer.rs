//! A surface with as few triangles as keep it where it is drawn.

use glam::Vec3;
use rayon::prelude::*;
use thrum_scenery::Surface;

/// A surface of no more triangles than this is taken as it is.
const FEW: usize = 24;
/// Above this many triangles, a surface may stray further.
const MANY: usize = 8_000;

/// The surface of triangles with fewer of them, and how far it strays in metres at most.
pub(crate) fn surface(soup: &[[Vec3; 3]]) -> (Surface, f32) {
    let own = welded(soup);
    if own.triangles.len() <= FEW {
        return (own, 0.0);
    }
    let corners = || own.corners.iter().copied().map(Vec3::from);
    let low = corners().fold(Vec3::INFINITY, Vec3::min);
    let high = corners().fold(Vec3::NEG_INFINITY, Vec3::max);
    // A centimetre is less than a foot or a wheel notices, and a small thing has less to spare.
    let finest = ((high - low).length() * 0.004).clamp(0.0005, 0.01);
    let mut best = (own.clone(), 0.0);
    for allowed in [1.0, 2.0, 5.0, 10.0, 25.0].map(|times: f32| finest * times) {
        // The simplifier weighs its error over an area, so that one corner may stray by more. What
        // counts is how far the farthest is.
        for error in [1.0, 0.4, 0.15].map(|share: f32| allowed * share) {
            let simpler = simplified(&own, error);
            if simpler.triangles.len() * 4 > best.0.triangles.len() * 3 {
                break;
            }
            let away = strays(&own, &simpler);
            if !simpler.triangles.is_empty() && away <= allowed {
                best = (simpler, away);
                break;
            }
        }
        if best.0.triangles.len() <= MANY {
            break;
        }
    }
    best
}

/// Corners in one place made one, without the triangles that are lines or are there twice.
fn welded(soup: &[[Vec3; 3]]) -> Surface {
    let mut places = std::collections::HashMap::new();
    let mut corners = Vec::new();
    let mut known = std::collections::HashSet::new();
    let mut triangles = Vec::with_capacity(soup.len());
    for triangle in soup {
        // Zero is written one way, so that a corner on an axis is one corner.
        let named = triangle.map(|corner| {
            let corner = (corner + Vec3::ZERO).to_array();
            *places.entry(corner.map(f32::to_bits)).or_insert_with(|| {
                corners.push(corner);
                u32::try_from(corners.len() - 1).expect("fewer corners than numbers")
            })
        });
        let [a, b, c] = named;
        let turned = [named, [b, c, a], [c, a, b]];
        let first = turned.into_iter().min().expect("three turns");
        let flat = (triangle[1] - triangle[0])
            .cross(triangle[2] - triangle[0])
            .length_squared()
            <= 0.0;
        if a != b && b != c && a != c && !flat && known.insert(first) {
            triangles.push(named);
        }
    }
    used(corners, triangles)
}

/// Only the corners that a triangle has.
fn used(corners: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) -> Surface {
    let mut names = vec![u32::MAX; corners.len()];
    let mut kept = Vec::new();
    let triangles = triangles
        .into_iter()
        .map(|triangle| {
            triangle.map(|corner| {
                let name = &mut names[corner as usize];
                if *name == u32::MAX {
                    *name = u32::try_from(kept.len()).expect("fewer corners than numbers");
                    kept.push(corners[corner as usize]);
                }
                *name
            })
        })
        .collect();
    Surface {
        corners: kept,
        triangles,
    }
}

fn simplified(own: &Surface, allowed: f32) -> Surface {
    let bytes: &[u8] = bytemuck::cast_slice(&own.corners);
    let adapter = meshopt::VertexDataAdapter::new(bytes, size_of::<[f32; 3]>(), 0)
        .expect("corners of three numbers");
    let indices = own.triangles.as_flattened();
    let mut error = 0.0;
    let fewer = meshopt::simplify(
        indices,
        &adapter,
        0,
        allowed,
        meshopt::SimplifyOptions::ErrorAbsolute,
        Some(&mut error),
    );
    used(own.corners.clone(), fewer.as_chunks::<3>().0.to_vec())
}

/// How far two surfaces lie apart at most, where a few thousand looks find it.
fn strays(own: &Surface, simpler: &Surface) -> f32 {
    let far = |from: &Surface, to: &Surface, looks: usize| {
        let step = from.corners.len() / looks + 1;
        let middles = from
            .triangles
            .iter()
            .step_by(from.triangles.len() / looks + 1);
        let middles = middles.map(|triangle| {
            let [a, b, c] = triangle.map(|corner| Vec3::from(from.corners[corner as usize]));
            (a + b + c) / 3.0
        });
        let corners = from.corners.iter().step_by(step).copied().map(Vec3::from);
        let looks: Vec<Vec3> = corners.chain(middles).collect();
        let sides: Vec<_> = to
            .triangles
            .iter()
            .map(|triangle| triangle.map(|corner| Vec3::from(to.corners[corner as usize])))
            .map(|[a, b, c]| ([a, b, c], a.min(b).min(c), a.max(b).max(c)))
            .collect();
        looks
            .par_iter()
            .map(|&point| {
                let mut nearest = f32::INFINITY;
                for (triangle, low, high) in &sides {
                    let outside = (*low - point).max(point - *high).max(Vec3::ZERO);
                    if outside.length_squared() < nearest {
                        nearest = nearest.min((closest(*triangle, point) - point).length_squared());
                    }
                }
                nearest
            })
            .reduce(|| 0.0, f32::max)
            .sqrt()
    };
    far(own, simpler, 2_000).max(far(simpler, own, 600))
}

/// The point of a triangle that is closest to another (Ericson, Real-Time Collision Detection 5.1.5).
pub(crate) fn closest([a, b, c]: [Vec3; 3], point: Vec3) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, point - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = point - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = point - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let share = 1.0 / (va + vb + vc);
    a + ab * (vb * share) + ac * (vc * share)
}
