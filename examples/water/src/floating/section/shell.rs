//! One closed shell for rendering and displacement. The water mesh
//! and camera never take part in preparing the hull.
use super::{DECK, OFFSETS, STRIPE_RAKE, rake_at, sheer};
use glam::{Vec3, vec3};

pub(in crate::floating) const COUNT: usize = OFFSETS.len() * 2 - 1;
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
        vec3(rake_at(x, rake), y + sheer(x), w * width)
    })
}

pub(in crate::floating) type Ring = [Vec3; COUNT];

pub(in crate::floating) fn rings(keel: f32) -> [Ring; 13] {
    [
        (-keel, 0.21, 1.3),
        (-keel * 0.55, 0.51, 0.98),
        (0.18, 0.81, 0.56),
        (0.45, 0.94, 0.34),
        (0.5, 0.953, STRIPE_RAKE),
        (0.72, 0.995, 0.22),
        (0.76, 1.005, 0.21),
        (1.103, 1.018, 0.06),
        (1.135, 1.018, 0.054),
        (1.15, 1.018, 0.054),
        (1.20, 1.04, 0.03),
        (DECK - 0.045, 1.04, 0.0),
        (DECK, 1.01, 0.0),
    ]
    .map(|(y, w, r)| level(y, w, r))
}

pub(in crate::floating) fn bottom(ring: &Ring, mut emit: impl FnMut([Vec3; 3])) {
    let v = |i: usize| ring[COUNT - 1 - i];
    for i in 1..COUNT - 1 {
        emit([v(0), v(i + 1), v(i)]);
    }
}

pub(in crate::floating) fn side([lower, upper]: &[Ring; 2], mut emit: impl FnMut([Vec3; 3])) {
    for i in 0..COUNT {
        let j = (i + 1) % COUNT;
        emit([lower[i], upper[j], lower[j]]);
        emit([lower[i], upper[i], upper[j]]);
    }
}

pub(in crate::floating) fn deck(edge: &Ring, mut emit: impl FnMut([Vec3; 3])) {
    // Follow the sheer across the boat. A fan from the stem leaves the
    // middle of a curved deck at the wrong height.
    let board = |i: usize| if i == 0 { edge[0] } else { edge[COUNT - i] };
    for i in 1..OFFSETS.len() {
        emit([edge[i - 1], board(i), edge[i]]);
        if i > 1 {
            emit([edge[i - 1], board(i - 1), board(i)]);
        }
    }
}

pub(in crate::floating) fn geometry(keel: f32) -> Vec<[[f64; 3]; 3]> {
    let rows = rings(keel);
    let mut faces = Vec::with_capacity(2 * (COUNT * rows.len() - 2));
    let mut add = |face: [Vec3; 3]| faces.push(face.map(|p| p.as_dvec3().to_array()));
    bottom(&rows[0], &mut add);
    for pair in rows.array_windows() {
        side(pair, &mut add);
    }
    deck(&rows[rows.len() - 1], add);
    faces
}
