//! A small round-bilge motor launch for the hydrostatics and wake scenes.
//! The sheer, waterline, keel and cabin all move with the queried rigid body.
use super::{
    Vertex, cap,
    dock_mesh::{block, tube},
    strip,
};
use glam::{Vec3, vec3};
use std::f32::consts::TAU;

const BRIGHT: [f32; 3] = [0.69, 0.64, 0.51];
const COAMING: [f32; 3] = [0.21, 0.074, 0.028];
const STRAKE: [f32; 3] = [0.009, 0.074, 0.092];
const WOOD: [f32; 3] = [0.35, 0.168, 0.055];
const INK: [f32; 3] = [0.017, 0.026, 0.031];
const DECK: f32 = 1.28;
// Negative red denotes polished fittings, negative blue denotes glass.
const METAL: [f32; 3] = [-0.46, 0.45, 0.42];
const GLASS: [f32; 3] = [0.016, 0.039, -0.05];
const BRASS: [f32; 3] = [-0.52, 0.31, 0.097];

// Longitudinal stations from the transom to the stem at deck level.
const OFFSETS: [(f32, f32); 14] = [
    (-2.43, 0.68),
    (-2.39, 0.74),
    (-2.22, 0.78),
    (-1.75, 0.84),
    (-1.20, 0.88),
    (-0.45, 0.91),
    (0.16, 0.90),
    (0.68, 0.87),
    (1.14, 0.81),
    (1.54, 0.72),
    (1.94, 0.58),
    (2.32, 0.40),
    (2.62, 0.21),
    (2.90, 0.0),
];
const COUNT: usize = OFFSETS.len() * 2 - 1;
fn sheer(x: f32) -> f32 {
    0.018 * (x + 0.75).powi(2)
}
fn station(i: usize) -> (f32, f32) {
    let (x, w) = OFFSETS[if i < OFFSETS.len() {
        OFFSETS.len() - 1 - i
    } else {
        i - OFFSETS.len()
    }];
    (x, if i < OFFSETS.len() { w } else { -w })
}
fn level(y: f32, width: f32, rake: f32) -> [Vec3; COUNT] {
    std::array::from_fn(|i| {
        let (x, w) = station(i);
        vec3(
            x - rake * (x / 2.9).max(0.0).powi(3),
            y + sheer(x),
            w * width,
        )
    })
}
pub(super) fn craft(out: &mut Vec<Vertex>, draft: f32) {
    let mut lower = level(-draft, 0.21, 1.3);
    let mut underside = lower;
    underside.reverse();
    cap(out, underside, INK);
    for (y, width, rake, c) in [
        (-draft * 0.55, 0.51, 0.98, INK),
        (0.18, 0.81, 0.56, [0.14, 0.038, 0.021]),
        (0.45, 0.94, 0.34, [0.18, 0.048, 0.024]),
        (0.5, 0.953, 0.315, BRIGHT),
        (0.72, 0.995, 0.22, STRAKE),
        (0.76, 1.005, 0.21, [0.013, 0.112, 0.135]),
        (1.103, 1.018, 0.06, STRAKE),
        (1.135, 1.018, 0.054, [0.72, 0.51, 0.21]),
        (1.15, 1.018, 0.054, STRAKE),
        (1.20, 1.04, 0.03, INK),
        (DECK - 0.045, 1.04, 0.0, COAMING),
        (DECK, 1.01, 0.0, WOOD),
    ] {
        let upper = level(y, width, rake);
        strip(out, lower, upper, c);
        lower = upper;
    }
    cap(out, lower, WOOD);
    cabin(out);
    fittings(out);
}

fn cabin(out: &mut Vec<Vertex>) {
    let house = |h, front: f32, back: f32, w: f32| {
        let y = DECK + h;
        [
            vec3(front, y, w - 0.09),
            vec3(front - 0.09, y, w),
            vec3(back + 0.09, y, w),
            vec3(back, y, w - 0.09),
            vec3(back, y, 0.09 - w),
            vec3(back + 0.09, y, -w),
            vec3(front - 0.09, y, -w),
            vec3(front, y, 0.09 - w),
        ]
    };
    let mut base = house(-0.04, 1.19, -1.03, 0.71);
    for (y, front, back, w, c) in [
        (0.29, 1.10, -1.03, 0.68, BRIGHT),
        (0.36, 1.07, -1.03, 0.69, COAMING),
        (0.38, 1.05, -1.03, 0.66, INK),
        (0.93, 0.80, -1.02, 0.61, GLASS),
        (0.98, 0.79, -1.02, 0.61, INK),
        (1.01, 0.96, -1.16, 0.72, COAMING),
        (1.08, 0.93, -1.14, 0.706, BRIGHT),
        (1.105, 0.87, -1.08, 0.64, BRIGHT),
    ] {
        let upper = house(y, front, back, w);
        strip(out, base, upper, c);
        base = upper;
    }
    cap(out, base, BRIGHT);
    for side in [-1.0, 1.0] {
        for (x, top) in [
            (-0.975, -0.968),
            (-0.39, -0.40),
            (0.37, 0.29),
            (0.984, 0.741),
        ] {
            tube(
                out,
                vec3(x, DECK + 0.37, side * 0.657),
                vec3(top, DECK + 0.96, side * 0.601),
                0.041,
                BRIGHT,
            );
        }
        let a = vec3(1.055, DECK + 0.37, side * 0.548);
        let b = vec3(0.793, DECK + 0.965, side * 0.493);
        tube(out, a, b, 0.038, BRIGHT);
        tube(
            out,
            a.lerp(b, 0.13),
            b + vec3(0.03, -0.12, -0.41 * side),
            0.009,
            INK,
        );
        for x in [-0.79, 0.53] {
            tube(
                out,
                vec3(x, 2.38, side * 0.48),
                vec3(x, 2.458, side * 0.48),
                0.013,
                METAL,
            );
        }
        tube(
            out,
            vec3(-0.79, 2.458, side * 0.48),
            vec3(0.53, 2.458, side * 0.48),
            0.016,
            METAL,
        );
    }
    tube(
        out,
        vec3(1.056, DECK + 0.37, 0.),
        vec3(0.791, DECK + 0.96, 0.),
        0.03,
        BRIGHT,
    );
    block(out, vec3(-1.037, 1.62, 0.0), vec3(0.04, 0.7, 0.6), COAMING);
    block(out, vec3(-1.064, 1.80, 0.0), vec3(0.02, 0.28, 0.47), GLASS);
    block(out, vec3(0.07, 2.406, 0.), vec3(0.32, 0.054, 0.45), STRAKE);
    block(out, vec3(0.07, 2.444, 0.), vec3(0.28, 0.036, 0.4), GLASS);
    tube(
        out,
        vec3(-0.68, 2.355, 0.),
        vec3(-0.78, 2.87, 0.),
        0.035,
        METAL,
    );
    tube(
        out,
        vec3(-0.78, 2.87, 0.),
        vec3(-0.78, 2.96, 0.),
        0.056,
        BRIGHT,
    );
    tube(
        out,
        vec3(-0.71, 2.56, 0.),
        vec3(-0.71, 2.56, 0.25),
        0.018,
        BRASS,
    );
}

fn fittings(out: &mut Vec<Vertex>) {
    let post = |i: usize, side: f32| {
        let (x, w) = OFFSETS[i];
        vec3(x, DECK + sheer(x), w * side * 0.98)
    };
    for side in [-1.0, 1.0] {
        let cap_rail = |i| post(i, side) + vec3(0.0, 0.27, 0.0);
        for i in [8, 10, 12, 13] {
            if i != 13 || side > 0.0 {
                tube(out, post(i, side), cap_rail(i), 0.015, METAL);
            }
        }
        for i in 8..13 {
            tube(out, cap_rail(i), cap_rail(i + 1), 0.016, METAL);
        }
        tube(out, post(7, side), cap_rail(8), 0.016, METAL);
        for i in [1, 3] {
            tube(out, post(i, side), cap_rail(i), 0.016, METAL);
        }
        tube(out, cap_rail(1), cap_rail(3), 0.019, METAL);
        tube(out, cap_rail(3), post(4, side), 0.019, METAL);
        let edge = vec3(-2.01, DECK + 0.12, side * 0.668);
        block(out, edge, vec3(0.28, 0.062, 0.066), BRASS);
        block(out, edge - vec3(0., 0.04, 0.), vec3(0.14, 0.07, 0.058), INK);
        for x in [-1.91, -1.69] {
            let f = vec3(x, 1.21, side * 0.947);
            tube(out, cap_rail(3), f, 0.013, COAMING);
            tube(out, f, f - vec3(0., 0.39, 0.), 0.083, BRIGHT);
            tube(
                out,
                f + vec3(0., 0.026, 0.),
                f - vec3(0., 0.035, 0.),
                0.087,
                STRAKE,
            );
        }
    }
    block(out, vec3(-1.88, 1.46, 0.0), vec3(0.98, 0.26, 1.115), BRIGHT);
    block(
        out,
        vec3(-1.88, 1.607, 0.0),
        vec3(1.015, 0.048, 1.132),
        WOOD,
    );
    block(out, vec3(1.68, 1.441, 0.0), vec3(0.4, 0.13, 0.62), COAMING);
    block(out, vec3(1.68, 1.512, 0.0), vec3(0.33, 0.047, 0.51), GLASS);
    tube(
        out,
        vec3(-2.47, 1.24, 0.),
        vec3(-2.47, 1.93, 0.),
        0.019,
        METAL,
    );
    let lifering = |i: u8| {
        let (s, c) = (f32::from(i) * TAU / 24.).sin_cos();
        vec3(-2.51, 1.511 + 0.264 * c, 0.264 * s)
    };
    for i in 0..24 {
        let colour = if i % 6 < 2 {
            BRIGHT
        } else {
            [0.87, 0.069, 0.012]
        };
        tube(out, lifering(i), lifering(i + 1), 0.072, colour);
    }
}
pub(super) fn eye(out: &mut Vec<Vertex>) {
    let arc = |index: u8| {
        let (s, c) = (f32::from(index) * TAU / 12.).sin_cos();
        vec3(0.071 * c, 0.917 + 0.071 * s, 0.)
    };
    for i in 0..12 {
        tube(out, arc(i), arc(i + 1), 0.018, METAL);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn launch_mesh_follows_the_draft_with_finite_normals() {
        for depth in [0.19, 0.46] {
            let mut out = Vec::new();
            super::craft(&mut out, depth);
            assert!(out.len() < 3 * 6000);
            let low = out.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
            assert!((low + depth).abs() < 0.01);
            for v in out {
                let n = glam::Vec3::from_array(v.normal);
                assert!((n.length_squared() - 1.0).abs() < 0.001, "{:?}", v.position);
            }
        }
    }
}
