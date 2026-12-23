//! Project the three pairs of head measurements onto the launch's own
//! immersed sections. The two sides share an area. Their velocities differ.
use super::{KEEL, OFFSETS, shell};
use crate::floating::{Body, Hull};
use glam::DVec3;
use std::sync::LazyLock;
use thrum_water::foam;

static RINGS: LazyLock<[shell::Ring; 13]> = LazyLock::new(|| shell::rings(KEEL));
const N: usize = OFFSETS.len();

// Port and starboard share the same offsets. Average each pair at the
// bar that carried the load, then interpolate longitudinally to the ribs.
fn cut(head: [f64; 3], up: f64) -> [DVec3; N] {
    let arm = Hull::Craft.lever(4).x;
    std::array::from_fn(|i| {
        let at = |r: &shell::Ring| r[N - 1 - i].as_dvec3();
        let x = f64::from(OFFSETS[i].0);
        let end = if x >= 0. { head[2] } else { head[0] };
        let y = (head[1] + (end - head[1]) * (x.abs() / arm).min(1.)) / up;
        let mut a = at(&RINGS[0]);
        for row in &RINGS[1..] {
            let b = at(row);
            if b.y >= y {
                return a.lerp(b, ((y - a.y) / (b.y - a.y)).max(0.));
            }
            a = b;
        }
        a
    })
}

// Integrate the piecewise-linear waterline by exact trapezoids. Split
// the panel containing the midpoint to conserve area on each half.
fn areas(points: &[DVec3; N], midpoint: f64) -> [f64; 2] {
    let mut result = [0.; 2];
    for &[a, b] in points.array_windows::<2>() {
        if b.x <= a.x {
            continue;
        }
        let x = midpoint.clamp(a.x, b.x);
        let z = a.z + (b.z - a.z) * ((x - a.x) / (b.x - a.x));
        result[0] += (x - a.x) * (a.z + z);
        result[1] += (b.x - x) * (z + b.z);
    }
    result
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded hull dimensions and velocities use the foam record precision"
)]
pub(in crate::floating) fn contact(body: &Body) -> Option<foam::Contact> {
    // The hub can clear a crest while the bow still ploughs through it.
    if body.propulsion == DVec3::ZERO || body.drag_power <= 0. {
        return None;
    }
    let full_axis = body.rotation * DVec3::X;
    let flat = full_axis.with_y(0.);
    let up = (body.rotation * DVec3::Y).y;
    if up < 0.5 || flat.length_squared() < 0.25 {
        return None;
    }
    let forward = flat.normalize();
    let side = forward.cross(DVec3::Y);
    let points = cut(body.contact_heads, up);
    let aft = points[0].with_z(0.);
    let bow = points[N - 1].with_z(0.);
    let centre = 0.5 * (aft + bow);
    let offset = body.rotation * centre;
    let position = body.position + offset;
    let velocity = body.velocity + body.angular.cross(offset);
    let yaw = -body.angular.cross(full_axis).dot(side) / flat.length();
    let length = 0.5 * (body.rotation * (bow - aft)).dot(forward);
    let beam = points.iter().map(|p| p.z).fold(0., f64::max);
    let wide = (body.rotation * DVec3::Z).dot(side);
    let jacobian = wide * 2. * length / (bow.x - aft.x);
    if length <= 0. || wide <= 0. || beam <= 0. {
        return None;
    }
    let areas = areas(&points, centre.x).map(|a| (a * jacobian) as f32);
    let xz = |v: DVec3| [v.x as f32, v.z as f32];
    Some(foam::Contact {
        hull: foam::Hull {
            place: xz(position),
            forward: xz(forward),
            extent: [length as f32, (wide * beam) as f32],
            velocity: xz(velocity),
            drag_power: (body.hull.mass() * body.drag_power) as f32,
        },
        propeller: body.propeller,
        waterline: Some(foam::Waterline {
            transom: (wide * points[0].z) as f32,
            areas,
            yaw: yaw as f32,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loaded_waterline_follows_the_drawn_transom_and_the_turn() {
        let mut body = Body::new(1, Hull::Craft, [0.; 2], 0., 0.);
        body.propulsion = DVec3::X;
        body.drag_power = 40.;
        body.propeller = Some(foam::Propeller {
            thrust: [900., 0.],
            depth: 0.2,
        });
        body.angular = DVec3::Y * 0.47;
        let c = contact(&body).expect("immersed");
        let s = c.waterline.expect("measured");
        let [length, width] = c.hull.extent;
        assert!((c.hull.place[0] - length + 2.43).abs() < 0.001);
        assert!((c.hull.place[0] + length - 2.2995).abs() < 0.001);
        assert!((width - 0.8231).abs() < 0.001 && (s.transom - 0.599).abs() < 0.001);
        assert!((s.areas[0] + s.areas[1] - 6.612).abs() < 0.02);
        let stern_speed = c.hull.velocity[1] + length * s.yaw;
        assert!((stern_speed - 2.43 * 0.47).abs() < 1e-5);
        body.contact_heads[0] -= 0.12;
        let reduced = contact(&body).expect("reduced contact");
        let out_extent = reduced.hull.extent;
        let out = reduced.waterline.expect("new area");
        assert!(out.transom < s.transom && out.areas[0] < s.areas[0]);
        let same = |a: [f32; 2], b: [f32; 2]| a.map(f32::to_bits) == b.map(f32::to_bits);
        body.propeller = None;
        let dry = contact(&body).expect("a dry hub leaves the hull in the water");
        assert!(dry.propeller.is_none() && same(dry.hull.extent, out_extent));
        assert!(dry.waterline.is_some_and(|w| same(w.areas, out.areas)));
        body.drag_power = 0.;
        assert!(contact(&body).is_none(), "airborne");
        body.drag_power = 40.;
        body.propulsion = DVec3::ZERO;
        assert!(contact(&body).is_none(), "moored");
    }
}
