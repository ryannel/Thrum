//! Local plane on the far side of an overturning free boundary.
//! The viewing direction enters only in shading. Prepare the far plane,
//! the two horizons and the material coordinate from the solved motion.

mod aperture;
pub(super) mod labels;

use glam::{DVec2, DVec3};

type Station = [f64; 4];

/// The exit planes follow the motion table in the same texture. This
/// allows the field cache to share its phase and all existing bindings.
pub(super) fn append_run(
    table: &mut Vec<[f32; 4]>,
    run: &thrum_water_model::BreakerRun,
    width: usize,
) {
    let (_, axis) = run.transect();
    let (wave, _) = run.incident();
    let (_, spacing) = run.grid();
    let delay = wave.wave_vector.map(|k| k / wave.frequency());
    let rows: Vec<_> = run.rows().collect();
    let drift = labels::offsets(&rows, spacing, std::f64::consts::TAU / wave.frequency());
    for ((row, vent), labels) in rows
        .iter()
        .copied()
        .zip(run.venting())
        .zip(drift.chunks_exact(rows[0].len()))
    {
        let start = table.len();
        append(table, row, spacing, axis, delay);
        for (p, offset) in table[start..].iter_mut().zip(labels) {
            *p = pack(*p, *offset);
        }
        // Fixed horizontal release coordinates. The upper interface
        // above the gas need not be at the corresponding panel index.
        // Store a seven-point stencil beside the exit data only where
        // the cavity actually loses air.
        if vent[0] > 0.0 {
            let at = |n: i32| roof(row, spacing, vent[1] + f64::from(n) * vent[2]);
            for i in [-3, -1, 1, 3] {
                let [a, b] = at(i);
                let [c, d] = at((i + 1).min(3));
                table.push([a, b, c, d]);
            }
        }
        let count = if vent[0] > 0.0 { 4 } else { 0 };
        table.resize(table.len() + width - row.len() - count, [0.0; 4]);
    }
}

// Octahedral normal coordinates leave the third float for material travel.
// The sentinel is outside the octahedron's square. Decode before interpolation.
fn pack([x, y, z, opening]: [f32; 4], offset: f32) -> [f32; 4] {
    let l = x.abs() + y.abs() + z.abs();
    if l <= 0.0 {
        return [2., 2., offset, opening];
    }
    let mut xy = [x / l, y / l];
    if z < 0.0 {
        xy = [
            (1. - xy[1].abs()) * x.signum(),
            (1. - xy[0].abs()) * y.signum(),
        ];
    }
    [xy[0], xy[1], offset, opening]
}

/// Outermost point where an advancing face turns over. Interpolate
/// through three consecutive arclength nodes to avoid jumping a whole
/// panel in height each time the material slides round the nose.
#[expect(
    clippy::cast_possible_truncation,
    reason = "section texture uses single precision"
)]
pub(super) fn rim(row: &[Station], spacing: f64) -> ([f32; 4], f32) {
    let mut rest = 0.0;
    let mut rim = [0.0; 4];
    for (i, p) in row.windows(3).enumerate() {
        let a = p[0][0] - spacing - p[1][0];
        let b = p[2][0] + spacing - p[1][0];
        if a >= 0.0 || b > 0.0 || p[0][1] <= p[2][1] {
            continue;
        }
        let u = 0.5 * (a - b) / (a + b);
        let sample = |j: usize| {
            p[1][j] + 0.5 * u * (p[2][j] - p[0][j] + u * (p[2][j] + p[0][j] - 2.0 * p[1][j]))
        };
        let speed = sample(2);
        if speed > rim[2] {
            rest = ((i + 1) as f64 + u) * spacing;
            rim = [
                (i + 1) as f64 * spacing + sample(0) + u * spacing,
                sample(1),
                speed,
                sample(3),
            ];
        }
    }
    (rim.map(|v| v as f32), rest as f32)
}

/// Height and along-section velocity of the first surface seen from above.
#[expect(
    clippy::cast_possible_truncation,
    reason = "section texture uses single precision"
)]
fn roof(row: &[Station], spacing: f64, x: f64) -> [f32; 2] {
    let mut surface = [f64::NEG_INFINITY, 0.0];
    for (j, p) in row.windows(2).enumerate() {
        let a = j as f64 * spacing + p[0][0];
        let b = (j + 1) as f64 * spacing + p[1][0];
        if x < a || x > b || b <= a {
            continue;
        }
        let u = (x - a) / (b - a);
        let sample = |i: usize| p[0][i] + u * (p[1][i] - p[0][i]);
        let h = sample(1);
        if h > surface[0] {
            surface = [h, sample(2)];
        }
    }
    if !surface[0].is_finite() {
        return [0.0; 2];
    }
    surface.map(|v| v as f32)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "RGBA32Float section texture"
)]
fn append(
    table: &mut Vec<[f32; 4]>,
    row: &[Station],
    spacing: f64,
    axis: [f64; 2],
    delay: [f64; 2],
) {
    let cross = DVec2::from(axis);
    let along = cross.perp();
    let retardation = DVec2::from(delay).dot(along);
    let point = |(i, q): (usize, &Station)| DVec2::new(i as f64 * spacing + q[0], q[1]);
    let points: Vec<_> = row.iter().enumerate().map(point).collect();
    for i in 0..row.len() {
        let local = (points[(i + 1).min(row.len() - 1)] - points[i.saturating_sub(1)])
            .perp()
            .normalize_or_zero();
        let mut plane = [0.0; 4];
        // An ordinary upward-facing patch has water beneath it. For a
        // steep or reversed patch enter the fluid halfway between gravity's
        // upward vertical and the inward normal. Seek the first exit.
        if local.y < 0.5 {
            let ray = (DVec2::Y - local).normalize_or_zero();
            if let Some((j, fraction, travel)) = exit(&points, i, ray) {
                let edge = points[j + 1] - points[j];
                let normal = edge.perp().normalize_or_zero();
                let velocity = |k: usize| DVec2::new(row[k][2], row[k][3]);
                let speed = normal.dot(velocity(j).lerp(velocity(j + 1), fraction));
                // The plane follows the retarded phase along the crest.
                // Its normal is orthogonal to the alongshore tangent
                // (unit alongshore minus delay times the water velocity).
                let xz = cross * normal.x + along * (retardation * speed);
                let world = DVec3::new(xz.x, normal.y, xz.y);
                let distance = travel * normal.dot(ray) / world.length();
                plane = world
                    .normalize()
                    .extend(distance)
                    .to_array()
                    .map(|x| x as f32);
            }
        }
        plane[3] = aperture::pack(&points, i, local, plane[3]);
        table.push(plane);
    }
}

fn exit(points: &[DVec2], i: usize, ray: DVec2) -> Option<(usize, f64, f64)> {
    let mut best = None;
    let mut farthest = f64::INFINITY;
    for (j, pair) in points.windows(2).enumerate() {
        if i == j || i == j + 1 {
            continue;
        }
        let offset = points[i] - pair[0];
        let edge = pair[1] - pair[0];
        let out = edge.perp_dot(ray);
        if out <= 1e-10 {
            continue;
        }
        let fraction = offset.perp_dot(ray) / out;
        if !(0.0..=1.0).contains(&fraction) {
            continue;
        }
        let travel = offset.perp_dot(edge) / out;
        if travel > 0.0 && travel < farthest {
            best = Some((j, fraction, travel));
            farthest = travel;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ejecta_follow_the_turning_point_and_velocity_including_descent() {
        let arc = |offset: f64| {
            let row: Vec<_> = (-4..=4)
                .enumerate()
                .map(|(i, j)| {
                    let u = f64::from(j) + offset;
                    [
                        7.0 - 0.1 * u * u - i as f64,
                        1.0 - u,
                        8.0 - u * 0.1,
                        -3.0 + 0.3 * u,
                    ]
                })
                .collect();
            rim(&row, 1.0)
        };
        for offset in [-0.8, -0.5, -0.42, 0.0, 0.17, 0.69] {
            let (edge, rest) = arc(offset);
            assert_eq!(edge, [7.0, 1.0, 8.0, -3.0]);
            assert!((f64::from(rest) - (4.0 - offset)).abs() < 1e-6);
        }
        assert_eq!(rim(&[[0.0; 4]; 12], 1.0), ([0.0; 4], 0.0));
    }
    #[test]
    fn a_fold_sees_the_first_exit_and_the_flat_sea_has_none() {
        // Upper, lower and again upward at x=0, thickness 30 cm.
        let mut table = vec![];
        let row: Vec<_> = [
            (-1., 1.),
            (1., 1.),
            (1., 0.7),
            (0., 0.7),
            (-1., 0.7),
            (-1., 0.),
            (1., 0.),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (x, y))| [x - i as f64, y, 0., 0.])
        .collect();
        append(&mut table, &row, 1., [1., 0.], [0., 0.]);
        assert_eq!(table[3][..3], [0., 1., 0.]);
        assert!((table[3][3] % 256. - 33.).abs() < 1e-6);
        assert_eq!(table[6][..3], [0.; 3]);
        assert!((table[6][3] % 256.).abs() < 1e-6);
        assert_eq!(roof(&row, 1.0, 0.0), [1.0, 0.0]);
        table.clear();
        append(&mut table, &[[0.; 4]; 9], 1., [1., 0.], [0., 0.]);
        assert_eq!(table, [[0.; 4]; 9]);
    }
    #[test]
    fn a_travelling_roof_has_the_oblique_normal_and_shorter_normal_depth() {
        let mut table = vec![];
        let row: Vec<_> = [(-2., 1.), (2., 1.), (1., 0.), (0., 0.), (-1., 0.)]
            .into_iter()
            .enumerate()
            .map(|(i, (x, y))| [x - i as f64, y, 0., 2.])
            .collect();
        append(&mut table, &row, 1., [0., 1.], [-0.5, 0.]);
        assert_eq!(roof(&row, 1.0, 0.5), [1., 0.]);
        let d = std::f32::consts::FRAC_1_SQRT_2;
        assert_eq!(table[3][..3], [-d, d, 0.]);
        assert!((table[3][3] % 256. - 255. * d / (d + 2.)).abs() <= 0.5);
    }
}
