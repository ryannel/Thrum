//! A small round-bilge motor launch for the hydrostatics and wake scenes.
//! The sheer, waterline, keel and cabin all move with the queried rigid body.
mod pilot;
mod rails;
use super::{Vertex, cap, dock_mesh::block, strip, triangle};
use glam::{Vec3, vec3};
pub(super) use pilot::panes;
use rails::tube;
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
// Average the port and starboard runs separately. The transom corners,
// stem and changes of section around the chine retain hard normals.
fn topsides(out: &mut Vec<Vertex>, bottom: &[Vec3; COUNT], top: &[Vec3; COUNT], colour: [f32; 3]) {
    let start = out.len();
    strip(out, *bottom, *top, colour);
    let face = |i: usize| {
        let j = (i + 1) % COUNT;
        let across = bottom[j] + top[j] - bottom[i] - top[i];
        let rise = top[i] + top[j] - bottom[i] - bottom[j];
        rise.cross(across).normalize()
    };
    for (i, panel) in out[start..].as_chunks_mut::<6>().0.iter_mut().enumerate() {
        let n = face(i);
        let join = |v: Vec3| {
            if n.dot(v) > 0.78 {
                (n + v).normalize()
            } else {
                n
            }
        };
        let a = join(face((i + COUNT - 1) % COUNT));
        let b = join(face((i + 1) % COUNT));
        for (v, smooth) in panel.iter_mut().zip([a, b, b, a, a, b]) {
            v.normal = smooth.to_array();
        }
    }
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
        topsides(out, &lower, &upper, c);
        lower = upper;
    }
    deck(out, &lower);
    pilot::cabin(out);
    handrails(out);
    fittings(out);
}

fn deck(out: &mut Vec<Vertex>, edge: &[Vec3; COUNT]) {
    // Follow the sheer across the boat. A fan from the stem leaves the
    // middle of a curved deck at the wrong height.
    let board = |i: usize| if i == 0 { edge[0] } else { edge[COUNT - i] };
    for i in 1..OFFSETS.len() {
        triangle(out, [edge[i - 1], board(i), edge[i]], WOOD);
        if i > 1 {
            triangle(out, [edge[i - 1], board(i - 1), board(i)], WOOD);
        }
    }
}

fn handrails(out: &mut Vec<Vertex>) {
    for side in [-1.0, 1.0] {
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
        let edge = vec3(-2.01, DECK + sheer(-2.01) + 0.066, side * 0.668);
        block(out, edge, vec3(0.28, 0.062, 0.066), BRASS);
        block(out, edge - vec3(0., 0.04, 0.), vec3(0.14, 0.07, 0.058), INK);
        for x in [-1.91, -1.69] {
            let f = vec3(x, 1.21, side * 0.947);
            rails::fender(out, f, cap_rail(3));
        }
    }
    block(
        out,
        vec3(-1.88, 1.438, 0.0),
        vec3(0.98, 0.308, 1.115),
        BRIGHT,
    );
    block(
        out,
        vec3(-1.88, 1.607, 0.0),
        vec3(1.015, 0.048, 1.132),
        WOOD,
    );
    block(out, vec3(1.68, 1.41, 0.0), vec3(0.4, 0.166, 0.62), COAMING);
    block(out, vec3(1.68, 1.512, 0.0), vec3(0.33, 0.047, 0.51), GLASS);
    tube(
        out,
        vec3(-2.47, 1.24, 0.),
        vec3(-2.47, 1.93, 0.),
        0.019,
        METAL,
    );
    rails::ring(out);
    for side in [-1., 1.] {
        // Stainless ventilator and two hatch hinges.
        block(
            out,
            vec3(-1.88, 1.462, 0.562 * side),
            vec3(0.37, 0.131, 0.02),
            INK,
        );
        for y in [1.425, 1.46, 1.495] {
            block(
                out,
                vec3(-1.88, y, 0.576 * side),
                vec3(0.35, 0.017, 0.025),
                METAL,
            );
        }
        let hinge = vec3(-2.33, 1.627, 0.356 * side);
        block(out, hinge, vec3(0.108, 0.018, 0.077), BRASS);
        let a = hinge + vec3(-0.04, 0.012, -0.05);
        tube(out, a, a + Vec3::Z * 0.1, 0.011, METAL);
        // Keep the grab ring off the transom.
        block(
            out,
            vec3(-2.47, 1.51, 0.259 * side),
            vec3(0.102, 0.123, 0.047),
            METAL,
        );
    }
    let cleat = vec3(2.275, DECK + sheer(2.275) + 0.04, 0.);
    block(out, cleat, vec3(0.13, 0.089, 0.08), BRASS);
    block(
        out,
        cleat + Vec3::Y * 0.048,
        vec3(0.273, 0.027, 0.087),
        METAL,
    );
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
    // A transverse ray must see the interior on either side of the helmsman's seat.
    // The solid draw also feeds shadows and the ray scene.
    fn crossings(mesh: &[super::Vertex], x: f32, y: f32) -> usize {
        let at = glam::vec2(x, y);
        mesh.as_chunks::<3>()
            .0
            .iter()
            .filter(|tri| {
                let [a, b, c] =
                    [0, 1, 2].map(|i| glam::Vec3::from_array(tri[i].position).truncate());
                let side = |(u, v): (glam::Vec2, glam::Vec2)| (v - u).perp_dot(at - u);
                let d = [(a, b), (b, c), (c, a)].map(side);
                d.iter().all(|&s| s > 0.) || d.iter().all(|&s| s < 0.)
            })
            .count()
    }

    #[test]
    fn windows_pass_the_sun_between_the_sill_and_rail() {
        let mut opaque = Vec::new();
        super::craft(&mut opaque, 0.46);
        let mut glass = Vec::new();
        super::panes(&mut glass);
        for x in [-0.619, 0.074, 0.529] {
            assert_eq!(crossings(&opaque, x, 1.991), 0);
            assert_eq!(crossings(&glass[..glass.len() / 2], x, 1.991), 2);
            assert_eq!(crossings(&glass[glass.len() / 2..], x, 1.991), 2);
            assert!(crossings(&opaque, x, 1.438) >= 2);
            assert_eq!(crossings(&glass, x, 1.438), 0);
        }
        assert!(crossings(&opaque, -0.386, 1.989) >= 2);
    }

    #[test]
    fn launch_mesh_follows_the_draft_with_finite_normals() {
        for depth in [0.19, 0.46] {
            let mut out = Vec::new();
            super::craft(&mut out, depth);
            let opaque = out.len();
            super::panes(&mut out);
            assert_eq!(out.len() - opaque, 2 * 4 * 2 * 3);
            assert!(out.len() < 3 * 6000, "{} triangles", out.len() / 3);
            assert!(out[..opaque].as_chunks::<3>().0.iter().all(|tri| {
                let [a, b, c] = [0, 1, 2].map(|i| glam::Vec3::from_array(tri[i].position));
                let face = (b - a).cross(c - a);
                face.length_squared() > 1e-16
                    && tri
                        .iter()
                        .all(|v| face.dot(glam::Vec3::from_array(v.normal)) > 0.)
            }));
            let low = out.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
            assert!((low + depth).abs() < 0.01);
            for v in out {
                let n = glam::Vec3::from_array(v.normal);
                assert!((n.length_squared() - 1.0).abs() < 0.001, "{:?}", v.position);
            }
        }
    }
}
