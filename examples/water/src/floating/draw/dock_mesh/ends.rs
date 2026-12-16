//! Raked ends, seams and deck hardware of the dock tender.
use super::{BRASS, CREAM, IRON, PAINT, PINE, Vertex, block, cap, tube};
use crate::floating::dock::ends::section;
use glam::{Vec3, vec3};
use std::f32::consts::TAU;

fn quad(out: &mut Vec<Vertex>, mut p: [Vec3; 4], toward: Vec3, colour: [f32; 3]) {
    // cap uses reverse winding.
    if (p[2] - p[0]).cross(p[1] - p[0]).dot(toward) < 0.0 {
        p.reverse();
    }
    cap(out, p, colour);
}

#[derive(Clone, Copy)]
struct Station {
    x: f32,
    beam: f32,
    chine: f32,
    deck: f32,
}
impl Station {
    #[expect(clippy::cast_possible_truncation, reason = "draw in local f32 metres")]
    fn at(sign: f32, s: f32) -> Self {
        let [x, beam, chine, deck] = section(f64::from(s)).map(|d| d as f32);
        Self {
            x: x * sign,
            beam,
            chine,
            deck,
        }
    }
    fn plate(self, f: f32, z: f32) -> Vec3 {
        vec3(
            self.x,
            self.chine + f * (self.deck - self.chine),
            z * self.beam,
        )
    }
    fn planking(self, z: f32) -> Vec3 {
        vec3(self.x, self.deck + 0.006, z * self.beam)
    }
}

pub(super) fn bow(out: &mut Vec<Vertex>, sign: f32) {
    let mut a = Station::at(sign, 0.);
    for i in 1..=16 {
        let b = Station::at(sign, i as f32 / 16.);
        quad(
            out,
            [
                a.plate(0., -1.),
                a.plate(0., 1.),
                b.plate(0., 1.),
                b.plate(0., -1.),
            ],
            -Vec3::Y,
            PAINT,
        );
        quad(
            out,
            [
                a.plate(1., -1.),
                a.plate(1., 1.),
                b.plate(1., 1.),
                b.plate(1., -1.),
            ],
            Vec3::Y,
            IRON,
        );
        for n in -5..5 {
            let z = n as f32 * 0.2;
            let left = z + 0.007;
            let right = z + 0.193;
            let tint = 0.9 + 0.1 * (n as f32 * 2.7).cos();
            quad(
                out,
                [
                    a.planking(left),
                    a.planking(right),
                    b.planking(right),
                    b.planking(left),
                ],
                Vec3::Y,
                PINE.map(|x| x * tint),
            );
        }
        for z in [-1., 1.] {
            for (lo, hi, paint) in [
                (0., 0.603, PAINT),
                (0.603, 0.704, CREAM),
                (0.704, 1., PAINT),
            ] {
                quad(
                    out,
                    [
                        a.plate(lo, z),
                        a.plate(hi, z),
                        b.plate(hi, z),
                        b.plate(lo, z),
                    ],
                    Vec3::Z * z,
                    paint,
                );
            }
            tube(out, a.plate(1., z), b.plate(1., z), 0.027, PINE);
            if i % 3 == 0 {
                let p = b.plate(0.82, z);
                tube(out, p, p + Vec3::Z * z * 0.008, 0.011, BRASS);
            }
        }
        a = b;
    }
    quad(
        out,
        [
            a.plate(0., -1.),
            a.plate(0., 1.),
            a.plate(1., 1.),
            a.plate(1., -1.),
        ],
        Vec3::X * sign,
        IRON,
    );
    let stem = vec3(a.x, a.deck, 0.);
    tube(
        out,
        stem - Vec3::Y * 0.11,
        stem + Vec3::Y * 0.08,
        0.031,
        IRON,
    );
    let mid = Station::at(sign, 0.59);
    let centre = mid.planking(0.);
    block(out, centre + Vec3::Y * 0.011, vec3(0.16, 0.042, 0.3), IRON);
    for side in [-1., 1.] {
        let p = centre + Vec3::Z * (side * 0.07);
        tube(out, p, p + Vec3::Y * 0.088, 0.024, BRASS);
    }
    let top = centre + Vec3::Y * 0.088;
    tube(out, top - Vec3::Z * 0.19, top + Vec3::Z * 0.19, 0.023, IRON);
    if sign > 0. {
        coil(out);
    }
}

fn coil(out: &mut Vec<Vertex>) {
    let rope = [0.35, 0.226, 0.11];
    let place = |s: f32| {
        let (sin, cos) = (TAU * s).sin_cos();
        let r = 0.19 - 0.017 * s;
        vec3(
            1.9 + r * cos,
            0.841 + 0.053 * (r * cos) + 0.006 * s,
            0.205 + 1.23 * r * sin,
        )
    };
    let mut a = place(0.);
    for i in 1..=80 {
        let b = place(i as f32 / 20.);
        // The small overlap closes the outer side of the bend.
        tube(out, a, b + (b - a) * 0.035, 0.009, rope);
        a = b;
    }
}
