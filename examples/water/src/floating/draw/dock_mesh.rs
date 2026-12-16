//! Static dock meshes and moving free surfaces. SI dimensions match the volume model.
mod ends;
use super::{Vertex, cap, strip};
use crate::floating::dock::{
    BARREL_RADIUS, BASE, FLOOR, HOLE_X, PORT_HEIGHT, PORT_WIDTH, SILL, Snapshot,
};
use glam::{Vec3, vec3};
use std::f32::consts::TAU;

const IRON: [f32; 3] = [0.048, 0.057, 0.061];
const BRASS: [f32; 3] = [0.42, 0.19, 0.048];
const PINE: [f32; 3] = [0.24, 0.118, 0.046];
const PAINT: [f32; 3] = [0.022, 0.103, 0.12];
const CREAM: [f32; 3] = [0.66, 0.54, 0.35];

pub(super) fn block(out: &mut Vec<Vertex>, p: Vec3, size: Vec3, colour: [f32; 3]) {
    let h = size * 0.5;
    let ring = |y| {
        [
            vec3(-h.x, y, -h.z),
            vec3(h.x, y, -h.z),
            vec3(h.x, y, h.z),
            vec3(-h.x, y, h.z),
        ]
        .map(|v| v + p)
    };
    let mut lower = ring(-h.y);
    let upper = ring(h.y);
    strip(out, lower, upper, colour);
    lower.reverse();
    cap(out, lower, colour);
    cap(out, upper, colour);
}

fn ring<const N: usize>(origin: Vec3, axis: Vec3, radius: f32) -> [Vec3; N] {
    let u = axis.any_orthonormal_vector();
    let v = u.cross(axis);
    std::array::from_fn(|i| {
        let (s, c) = (TAU * i as f32 / N as f32).sin_cos();
        origin + radius * (c * u + s * v)
    })
}

pub(super) fn tube(out: &mut Vec<Vertex>, a: Vec3, b: Vec3, r: f32, colour: [f32; 3]) {
    let dir = (b - a).normalize();
    let bottom = ring::<16>(a, dir, r);
    let top = ring(b, dir, r);
    strip(out, bottom, top, colour);
    cap(out, top, colour);
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded local presentation geometry"
)]
pub(super) fn pier(out: &mut Vec<Vertex>, boat: bool) {
    for i in -35..=35 {
        let x = i as f32 * 0.204;
        let grain = 0.83 + 0.14 * (x * 29.0).sin();
        block(
            out,
            vec3(x, 0.47, -2.16),
            vec3(0.198, 0.12, 2.4),
            PINE.map(|v| v * grain),
        );
    }
    for i in -4..=4 {
        let x = i as f32 * 1.65;
        for z in [-3.25, -1.12] {
            tube(out, vec3(x, -2.5, z), vec3(x, 0.84, z), 0.115, PINE);
            for y in [0.62, 0.76] {
                tube(out, vec3(x, y, z), vec3(x, y + 0.035, z), 0.124, IRON);
            }
            if i < 4 && z < -2.0 {
                tube(out, vec3(x, 0.7, z), vec3(x + 1.65, 0.7, z), 0.021, CREAM);
            }
        }
    }
    if boat {
        return;
    }
    for i in -3..=3 {
        block(
            out,
            vec3(i as f32 * 0.155, 0.49, -0.305),
            vec3(0.151, 0.12, 1.53),
            PINE,
        );
    }
    for x in [-0.38, 0.38] {
        block(out, vec3(x, 0.355, -0.35), vec3(0.115, 0.15, 1.58), IRON);
    }
    let base = BASE as f32;
    let r = BARREL_RADIUS as f32;
    let point = |angle: f32, radius: f32, y: f32| {
        vec3(angle.sin() * radius, y + base, angle.cos() * radius)
    };
    for i in 0..28 {
        let a = TAU * (i as f32 - 0.496) / 28.0;
        let b = TAU * (i as f32 + 0.496) / 28.0;
        let rim = |y: f32, rad: f32| {
            [
                point(a, r, y),
                point(b, r, y),
                point(b, rad, y),
                point(a, rad, y),
            ]
        };
        let wood = PINE.map(|v| v * (0.9 + 0.18 * (a * 43.0).sin()));
        strip(out, rim(0.0, r + 0.026), rim(0.44, r + 0.06), wood);
        strip(out, rim(0.44, r + 0.06), rim(0.94, r + 0.026), wood);
        cap(out, rim(0.94, r + 0.026), CREAM);
    }
    for y in [0.04, 0.18, 0.68, 0.87] {
        let radius = r + 0.035 + 0.034 * (1.0 - (y - 0.45_f32).abs() / 0.5);
        strip(
            out,
            ring::<56>(Vec3::Y * (base + y), Vec3::Y, radius),
            ring(Vec3::Y * (base + y + 0.041), Vec3::Y, radius),
            IRON,
        );
        for i in 0..12 {
            let a = i as f32 * TAU / 12.0;
            tube(
                out,
                point(a, radius, y + 0.02),
                point(a, radius + 0.005, y + 0.02),
                0.009,
                BRASS,
            );
        }
    }
    cap(out, ring::<56>(Vec3::Y * base, Vec3::Y, r), PINE);
    // A dip strip with a witness every tenth of a metre.
    block(
        out,
        vec3(0.155, base + 0.445, -0.284),
        vec3(0.044, 0.89, 0.008),
        BRASS,
    );
    for k in 1..=8 {
        block(
            out,
            vec3(0.155, base + 0.1 * k as f32, -0.279),
            vec3(0.032, 0.006, 0.003),
            IRON,
        );
    }
    let elbow = vec3(-0.15, 1.82, -0.59);
    tube(out, elbow.with_y(0.5), elbow, 0.073, BRASS);
    tube(out, elbow, elbow.with_z(0.0), 0.073, BRASS);
    tube(out, elbow.with_z(0.0), vec3(-0.15, 1.74, 0.0), 0.078, IRON);
    for z in [-0.55, -0.06] {
        tube(out, elbow.with_z(z), elbow.with_z(z + 0.035), 0.081, IRON);
    }
}

// A plate runs all the way through the side, in local hull space.
// Openings remove solid faces in the main, mirror and shadow draws.
fn plate(out: &mut Vec<Vertex>, l: f32, r: f32, b: f32, t: f32) {
    let centre = vec3(l.midpoint(r), b.midpoint(t), -0.75);
    block(out, centre, vec3(r - l, t - b, 0.10), PAINT);
}

#[expect(clippy::cast_possible_truncation, reason = "local hull metres")]
fn port_rect(i: usize) -> [f32; 4] {
    let l = (HOLE_X[i] - 0.5 * PORT_WIDTH) as f32;
    let r = (HOLE_X[i] + 0.5 * PORT_WIDTH) as f32;
    let b = (FLOOR + SILL[i]) as f32;
    [l, r, b, b + PORT_HEIGHT as f32]
}

fn pierced_side(out: &mut Vec<Vertex>) {
    let mut left = -1.60;
    for i in [0, 2, 1] {
        let [l, r, b, t] = port_rect(i);
        plate(out, left, l, 0.085, 0.815);
        plate(out, l, r, 0.085, b);
        plate(out, l, r, t, 0.815);
        left = r;
    }
    plate(out, left, 1.60, 0.085, 0.815);
}

pub(super) fn hull(out: &mut Vec<Vertex>) {
    block(out, vec3(0.0, 0.045, 0.0), vec3(3.2, 0.09, 1.6), PAINT);
    for i in -4..=4 {
        block(
            out,
            vec3(0.0, 0.09, i as f32 * 0.154),
            vec3(3.0, 0.008, 0.148),
            PINE,
        );
    }
    for sign in [-1.0, 1.0] {
        ends::bow(out, sign);
        if sign < 0.0 {
            pierced_side(out);
        } else {
            block(
                out,
                vec3(0.0, 0.45, sign * 0.75),
                vec3(3.2, 0.73, 0.1),
                PAINT,
            );
        }
        block(
            out,
            vec3(sign * 1.55, 0.45, 0.0),
            vec3(0.1, 0.73, 1.4),
            PAINT,
        );
        for (height, thickness, colour) in [
            (0.8, 0.04, PINE),
            (0.696, 0.032, CREAM),
            (0.429, 0.024, IRON),
        ] {
            block(
                out,
                vec3(0.0, height, sign * 0.75),
                vec3(3.22, thickness, 0.127),
                colour,
            );
            block(
                out,
                vec3(sign * 1.55, height, 0.0),
                vec3(0.127, thickness, 1.41),
                colour,
            );
        }
        for i in -3..=3 {
            block(
                out,
                vec3(i as f32 * 0.475, 0.435, sign * 0.68),
                vec3(0.046, 0.69, 0.044),
                PINE,
            );
        }
        for i in -7..=7 {
            let x = i as f32 * 0.21;
            tube(
                out,
                vec3(x, 0.75, sign * 0.8),
                vec3(x, 0.75, sign * 0.809),
                0.012,
                BRASS,
            );
        }
        block(
            out,
            vec3(sign * 1.175, 0.647, 0.0),
            vec3(0.335, 0.047, 1.4),
            PINE,
        );
        block(
            out,
            vec3(sign * 1.175, 0.34, 0.0),
            vec3(0.08, 0.64, 0.105),
            PINE,
        );
        for z in [-0.75, 0.75] {
            let p = vec3(sign * 1.4, 0.82, z);
            tube(out, p, p + Vec3::Y * 0.07, 0.026, IRON);
            tube(
                out,
                p + vec3(-0.077, 0.07, 0.0),
                p + vec3(0.077, 0.07, 0.0),
                0.018,
                IRON,
            );
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded local presentation geometry"
)]
pub(super) fn ports(out: &mut Vec<Vertex>, boat: bool, s: Snapshot) {
    let metal = [0.13, 0.082, 0.033];
    let shadow = [0.001, 0.003, 0.004];
    if boat {
        for i in 0..HOLE_X.len() {
            let [l, r, b, t] = port_rect(i);
            if i >= s.holes {
                plate(out, l, r, b, t);
                continue;
            }
            // Broken fibres and exposed core around both lips. The
            // cut has no opaque backing across the open area.
            for face in [-1.0, 1.0] {
                let centre = vec3(l.midpoint(r), b.midpoint(t), -0.75 + 0.0504 * face);
                let half = vec3((r - l) * 0.5, (t - b) * 0.5, 0.0);
                let edge: [Vec3; 24] = std::array::from_fn(|j| {
                    let (x, y) = (TAU * j as f32 / 24.0).sin_cos();
                    vec3(x, y, 0.0) * half / x.abs().max(y.abs())
                });
                let rim = std::array::from_fn(|j| {
                    let fibre = (j as f32 * 32.7 + i as f32 * 7.0 + face).sin();
                    centre + edge[j] * (1.06 + 0.051 * fibre) + Vec3::Z * face * 0.001
                });
                let lip = std::array::from_fn(|j| {
                    let fibre = (j as f32 * 47.73 + i as f32 * 2.7 + face).sin();
                    centre
                        + edge[j] * (0.955 + 0.052 * fibre)
                        + Vec3::Z * face * (0.012 + 0.011 * fibre)
                });
                strip::<24>(out, rim, lip, PINE);
                strip(
                    out,
                    lip,
                    edge.map(|q| centre + q - Vec3::Z * 0.035 * face),
                    [0.104, 0.048, 0.018],
                );
            }
        }
    } else if s.holes > 0 {
        let origin = vec3(0.0, (BASE + s.sill) as f32, 0.34);
        tube(out, origin, origin + Vec3::Z * 0.066, 0.070, metal);
        tube(out, origin, origin + Vec3::Z * 0.068, 0.062, shadow);
    }
}
