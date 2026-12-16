//! Cut the puncture once, before the next solid, shadow and mirror draws.
//! Projecting onto the plane of the opening also cuts a hoop or rivet
//! that crosses the hole. Only the small forward strip can ever change.
use super::{PINE, Vertex, strip};
use crate::floating::dock::{BARREL_RADIUS, BASE, OUTLET_AREA};
use glam::{Vec2, Vec3, vec2, vec3};
use std::f32::consts::TAU;

const SIDES: usize = 24;

#[expect(
    clippy::cast_possible_truncation,
    reason = "dock mesh uses single precision"
)]
fn apothem() -> f32 {
    // Match the projected area of the hydraulic opening.
    (OUTLET_AREA as f32 / (SIDES as f32 * (TAU / (2 * SIDES) as f32).tan())).sqrt()
}

pub(in crate::floating::draw) fn take(mesh: &mut Vec<Vertex>) -> Vec<Vertex> {
    let mut moving = Vec::new();
    let mut end = 0;
    for start in (0..mesh.len()).step_by(3) {
        let t = &mesh[start..start + 3];
        let outside = t.iter().all(|v| v.position[0] < -0.07)
            || t.iter().all(|v| v.position[0] > 0.07)
            || t.iter().all(|v| v.position[1] < 0.56)
            || t.iter().all(|v| v.position[1] > 1.4)
            || t.iter().all(|v| v.position[2] < 0.28);
        if outside {
            mesh.copy_within(start..start + 3, end);
            end += 3;
        } else {
            moving.extend_from_slice(t);
        }
    }
    mesh.truncate(end);
    moving
}

struct Plane {
    n: Vec2,
    offset: f32,
}
impl Plane {
    fn distance(&self, p: Vec3) -> f32 {
        self.n.dot(p.truncate()) - self.offset
    }
}

fn emit(out: &mut Vec<Vertex>, points: &[Vec3], v: Vertex) {
    for pair in points[1..].windows(2) {
        let tri = [points[0], pair[0], pair[1]];
        out.extend(tri.map(|p| Vertex {
            position: p.to_array(),
            ..v
        }));
    }
}

fn cut(out: &mut Vec<Vertex>, t: &[Vertex; 3], sides: &[Plane; SIDES]) {
    let mut polygon = [Vec3::ZERO; SIDES + 3];
    let mut rest = [Vec3::ZERO; SIDES + 3];
    let mut outside = [Vec3::ZERO; SIDES + 3];
    polygon[..3].copy_from_slice(&t.map(|v| Vec3::from_array(v.position)));
    let mut count = 3;
    for plane in sides {
        let mut a = polygon[count - 1];
        let mut da = plane.distance(a);
        let mut kept = 0;
        let mut shed = 0;
        for &b in &polygon[..count] {
            let db = plane.distance(b);
            if (da > 0.0) != (db > 0.0) {
                let cross = a.lerp(b, da / (da - db));
                rest[kept] = cross;
                outside[shed] = cross;
                kept += 1;
                shed += 1;
            }
            if db > 0.0 {
                outside[shed] = b;
                shed += 1;
            } else {
                rest[kept] = b;
                kept += 1;
            }
            a = b;
            da = db;
        }
        if shed >= 3 {
            emit(out, &outside[..shed], t[0]);
        }
        if kept < 3 {
            return;
        }
        std::mem::swap(&mut polygon, &mut rest);
        count = kept;
    }
}

pub(in crate::floating::draw) fn capacity(strip: &[Vertex]) -> usize {
    // Splitting a convex polygon by a plane adds at most two triangles
    // to the total triangulated output. Three bands finish the wood.
    // Only triangles with overlapping vertical support can split at
    // the same height. Round outwards to include either fencepost.
    let mut bounds = Vec::with_capacity(strip.len() / 3 * 2);
    let r = radius();
    for face in strip.as_chunks::<3>().0 {
        let y = face.map(|v| v.position[1]);
        bounds.push((
            (y.into_iter().fold(f32::INFINITY, f32::min) - r).next_down(),
            false,
        ));
        bounds.push((
            (y.into_iter().fold(f32::NEG_INFINITY, f32::max) + r).next_up(),
            true,
        ));
    }
    bounds.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let (mut active, mut peak) = (0, 0);
    for (_, end) in bounds {
        if end {
            active -= 1;
        } else {
            active += 1;
            peak = peak.max(active);
        }
    }
    strip.len() + peak * 3 * 2 * SIDES + 3 * SIDES * 6
}

fn radius() -> f32 {
    apothem() / (TAU / (2 * SIDES) as f32).cos()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "metre-scale barrel coordinates"
)]
pub(in crate::floating::draw) fn wall(
    out: &mut Vec<Vertex>,
    faces: &[Vertex],
    opening: Option<f64>,
) {
    let Some(sill) = opening else {
        out.extend_from_slice(faces);
        return;
    };
    let base = BASE as f32;
    let y = base + sill as f32;
    let a = apothem();
    let planes = std::array::from_fn(|i| {
        let (s, c) = ((i as f32 + 0.5) * TAU / SIDES as f32).sin_cos();
        Plane {
            n: vec2(c, s),
            offset: a + y * s,
        }
    });
    let r = radius();
    for t in faces.as_chunks::<3>().0 {
        if t.iter().all(|p| p.position[1] < y - r)
            || t.iter().all(|p| p.position[1] > y + r)
            || planes
                .iter()
                .any(|plane| t.iter().all(|p| plane.distance(p.position.into()) > 0.))
        {
            out.extend_from_slice(t);
        } else {
            cut(out, t, &planes);
        }
    }
    let ring = |layer: u8| {
        std::array::from_fn::<_, SIDES, _>(|i| {
            let (s, c) = (i as f32 * TAU / SIDES as f32).sin_cos();
            let fibre = (i as f32 * 43.2).sin();
            let radius = if layer == 3 {
                r * (1.15 + fibre * 0.12)
            } else {
                r
            };
            let x = c * radius;
            let v = y + s * radius;
            let bulge = if v < base + 0.44 {
                (v - base) / 0.44
            } else {
                (base + 0.94 - v) / 0.5
            };
            let shell = match layer {
                0 => BARREL_RADIUS as f32 - 0.001,
                1 => BARREL_RADIUS as f32 + 0.019,
                _ => BARREL_RADIUS as f32 + 0.026 + bulge * 0.034,
            };
            let angle = TAU / 28.0;
            let seam = angle * 0.496;
            let mid = if x.abs() > shell * seam.sin() {
                angle
            } else {
                0.
            };
            let z = (shell * seam.cos() - x.abs() * mid.sin()) / mid.cos();
            let exposed = match layer {
                2 => 0.006 + 0.005 * fibre,
                3 => 0.0007,
                _ => 0.,
            };
            vec3(x, v, z + exposed)
        })
    };
    let inner = ring(1);
    let lip = ring(2);
    strip(out, ring(0), inner, [0.087, 0.041, 0.018]);
    strip(out, inner, lip, PINE);
    strip(out, lip, ring(3), [0.35, 0.175, 0.069]);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blocked(mesh: &[Vertex], p: Vec2) -> bool {
        mesh.as_chunks::<3>().0.iter().any(|t| {
            let [a, b, c] = t.map(|v| Vec3::from_array(v.position));
            if a.z.max(b.z).max(c.z) < 0.28 {
                return false;
            }
            let edge = |u: Vec3, v: Vec3| (u.truncate() - p).perp_dot(v.truncate() - p);
            let area = edge(a, b) + edge(b, c) + edge(c, a);
            if area.abs() < 1e-10 {
                return false;
            }
            let w = vec3(edge(b, c), edge(c, a), edge(a, b)) / area;
            w.min_element() >= -1e-6 && w.dot(vec3(a.z, b.z, c.z)) > 0.28
        })
    }

    #[test]
    #[expect(clippy::cast_possible_truncation, reason = "ray origins on the mesh")]
    fn puncture_clears_the_wood_and_any_overlapping_hoop() {
        let mut mesh = Vec::new();
        super::super::pier(&mut mesh, false);
        let original = mesh.len();
        let strip = take(&mut mesh);
        let mut out = Vec::new();
        wall(&mut out, &strip, None);
        assert_eq!(out.len() + mesh.len(), original);
        assert!(blocked(&out, vec2(0., BASE as f32 + 0.32)));
        for i in 8..=78 {
            let sill = f64::from(i) * 0.01;
            let y = (BASE + sill) as f32;
            out.clear();
            wall(&mut out, &strip, Some(sill));
            assert!(out.len() <= capacity(&strip));
            assert!(
                out.iter()
                    .flat_map(|v| v.position.into_iter().chain(v.normal))
                    .all(f32::is_finite)
            );
            for x in [-0.048, -0.025, 0., 0.025, 0.048] {
                for dy in [-0.048, -0.024, 0., 0.024, 0.048] {
                    if vec2(x, dy).length() > 0.054 {
                        continue;
                    }
                    let p = vec2(x, y + dy);
                    assert!(
                        !blocked(&out, p) && !blocked(&mesh, p),
                        "blocked at {p} with sill {sill}"
                    );
                }
            }
            for x in [-0.09, 0.09] {
                let p = vec2(x, y);
                assert!(blocked(&out, p) || blocked(&mesh, p), "missing wood at {p}");
            }
        }
        out.clear();
        wall(&mut out, &strip, None);
        assert!(blocked(&out, vec2(0., BASE as f32 + 0.32)));
    }
}
