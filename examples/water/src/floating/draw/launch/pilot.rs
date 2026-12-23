//! The cabin has a solid sill, posts, window reveals and an open volume.
//! Only the four long faces carry thin panes. Splitting them from the solid
//! mesh also opens the light paths into the wheelhouse.
use super::{
    BRASS, BRIGHT, COAMING, DECK, INK, METAL, TAU, Vec3, Vertex, WOOD, block, cap, strip, triangle,
    tube, vec3,
};

fn house(h: f32, front: f32, back: f32, w: f32) -> [Vec3; 8] {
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
}

fn sill() -> [Vec3; 8] {
    house(0.38, 1.05, -1.03, 0.66)
}
fn lintel() -> [Vec3; 8] {
    house(0.93, 0.80, -1.02, 0.61)
}

pub(in crate::floating::draw) fn panes(out: &mut Vec<Vertex>) {
    let (a, b) = (sill(), lintel());
    // Order inner faces before outer faces on this convex shell. Opposite
    // faces on either side cannot both face the observer on the same ray.
    for sign in [-1., 1.] {
        for i in [1, 3, 5, 7] {
            let j = (i + 1) % a.len();
            triangle(out, [a[i], b[j], a[j]], [sign, 0., 0.]);
            triangle(out, [a[i], b[i], b[j]], [sign, 0., 0.]);
        }
    }
}

type Course = ([Vec3; 8], [f32; 3]);

fn footing() -> [Vec3; 8] {
    house(-0.04, 1.19, -1.03, 0.71)
}

fn bulkhead() -> [Course; 5] {
    [
        (house(0.26, 1.11, -1.03, 0.68), BRIGHT),
        (house(0.29, 1.10, -1.03, 0.68), BRIGHT),
        (house(0.31, 1.09, -1.04, 0.70), BRASS),
        (house(0.36, 1.07, -1.04, 0.70), COAMING),
        (sill(), INK),
    ]
}

fn cap_rail() -> [Course; 5] {
    [
        (0.98, 0.79, -1.02, 0.61, INK),
        (1.01, 0.96, -1.16, 0.72, COAMING),
        (1.025, 0.97, -1.17, 0.725, BRASS),
        (1.08, 0.93, -1.14, 0.706, BRIGHT),
        (1.105, 0.87, -1.08, 0.64, BRIGHT),
    ]
    .map(|(h, front, aft, w, c)| (house(h, front, aft, w), c))
}

// Wind and rain see the same closed outer shell, including each glazed
// face. The decorative tubes inside the reveals do not add more layers.
pub(in crate::floating) fn rain_shell() -> Vec<[[f64; 3]; 3]> {
    let mut vertices = Vec::new();
    let mut base = footing();
    for (upper, colour) in bulkhead()
        .into_iter()
        .chain([(lintel(), COAMING)])
        .chain(cap_rail())
    {
        strip(&mut vertices, base, upper, colour);
        base = upper;
    }
    cap(&mut vertices, base, BRIGHT);
    vertices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| tri.map(|v| v.position.map(f64::from)))
        .collect()
}

pub(super) fn cabin(out: &mut Vec<Vertex>) {
    let mut base = footing();
    for upper in bulkhead() {
        strip(out, base, upper.0, upper.1);
        base = upper.0;
    }
    let top = lintel();
    for i in 0..8 {
        let j = (i + 1) % 8;
        if i % 2 == 0 {
            triangle(out, [base[i], top[j], base[j]], COAMING);
            triangle(out, [base[i], top[i], top[j]], COAMING);
        } else {
            tube(out, base[i], base[j], 0.027, COAMING);
            tube(out, top[i], top[j], 0.018, INK);
        }
        tube(out, base[i], top[i], 0.033, BRIGHT);
    }
    let mut ceiling = top;
    ceiling.reverse();
    cap(out, ceiling, WOOD);
    let mut roof = top;
    for (upper, c) in cap_rail() {
        strip(out, roof, upper, c);
        roof = upper;
    }
    cap(out, roof, BRIGHT);
    for side in [-1.0, 1.0] {
        // Aft door jambs, windscreen wipers and sliding side lights.
        for (x, y) in [(-0.385, -0.389), (0.37, 0.291)] {
            let a = vec3(x, DECK + 0.37, side * 0.659);
            let b = vec3(y, DECK + 0.96, side * 0.607);
            tube(out, a, b, 0.033, COAMING);
            tube(
                out,
                a + Vec3::Z * side * 0.027,
                b + Vec3::Z * side * 0.027,
                0.013,
                METAL,
            );
        }
        tube(
            out,
            vec3(-1.037, 1.62, side * 0.29),
            vec3(-1.028, 2.24, side * 0.29),
            0.032,
            COAMING,
        );
        let a = vec3(1.055, DECK + 0.37, side * 0.548);
        let b = vec3(0.793, DECK + 0.965, side * 0.493);
        tube(
            out,
            a.lerp(b, 0.13),
            b + vec3(0.03, -0.12, -0.41 * side),
            0.009,
            INK,
        );
        let grip = vec3(-1.086, 1.61, side * 0.24);
        block(out, grip, vec3(0.028, 0.116, 0.032), BRASS);
    }
    tube(
        out,
        vec3(1.056, DECK + 0.37, 0.),
        vec3(0.791, DECK + 0.96, 0.),
        0.03,
        BRIGHT,
    );
    block(out, vec3(-1.047, 1.47, 0.), vec3(0.046, 0.4, 0.61), COAMING);
    controls(out);
}

fn controls(out: &mut Vec<Vertex>) {
    // Padded bench backs, dash, steering column, rim and spokes.
    for side in [-1.0, 1.0] {
        block(
            out,
            vec3(-0.24, 1.54, side * 0.317),
            vec3(0.109, 0.51, 0.477),
            INK,
        );
        block(
            out,
            vec3(-0.24, 1.804, side * 0.317),
            vec3(0.12, 0.031, 0.456),
            COAMING,
        );
    }
    block(out, vec3(0.802, 1.595, 0.), vec3(0.352, 0.16, 1.11), WOOD);
    block(out, vec3(0.729, 1.70, 0.287), vec3(0.194, 0.091, 0.43), INK);
    let centre = vec3(0.478, 1.69, 0.28);
    tube(out, vec3(0.683, 1.592, 0.28), centre, 0.028, METAL);
    let point = |i: u8| {
        let (s, c) = (TAU * f32::from(i) / 12.).sin_cos();
        centre + vec3(0.06 * c, 0.13 * c, 0.145 * s)
    };
    for i in 0..12 {
        if i % 4 == 0 {
            tube(out, centre, point(i), 0.009, BRASS);
        }
        tube(out, point(i), point(i + 1), 0.014, COAMING);
    }
}
