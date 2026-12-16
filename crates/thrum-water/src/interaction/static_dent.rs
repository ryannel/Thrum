//! The static part of a body's own pressure, used only by its query.

use super::{BodyPressure, CELL_METRES, DENSITY, FAR, FINE, GRAVITY, GRID_WIDTH, NEAR};
use std::f64::consts::TAU;

pub(super) const DIVIDER_METRES: f64 = 12.0;
pub(super) const FINE_DIVIDER_METRES: f64 = 1.0;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the maximum Fourier bin is the integer part of the positive coarse-band edge"
)]
const MAX_BIN: usize =
    (GRID_WIDTH as f64 * CELL_METRES[NEAR] as f64 * 1.2 / FINE_DIVIDER_METRES) as usize;
const NEAR_BIT: u32 = 1 << NEAR;
const FAR_BIT: u32 = 1 << FAR;
const FINE_BIT: u32 = 1 << FINE;

#[expect(
    clippy::cast_possible_truncation,
    reason = "the query uploads height and slope in the GPU float format"
)]
pub(super) fn at(
    source: BodyPressure,
    admitted: u32,
    point: [f64; 2],
    origins: [[i32; 2]; 3],
    fine: bool,
    previous: Option<(BodyPressure, f64)>,
) -> [f32; 4] {
    if admitted == 0 || source.force == 0.0 {
        return [0.0; 4];
    }
    let dent = if fine {
        split_dent(source, admitted, point, origins)
    } else {
        legacy_dent(source, admitted, point, origins)
    };
    // Transport the asking body's hydrostatic correction with its hull.
    // The footprint and load are held at this endpoint. For a rigidly
    // advected patch, h_t = -u.grad(h). Without this term a station moving
    // with its own patch sees a fictitious encounter rate at both ends.
    let rate = previous.map_or(0.0, |(old, step)| {
        let turn = source.heading - old.heading;
        let omega = turn.sin().atan2(turn.cos()) / step;
        let vx = (source.place[0] - old.place[0]) / step - omega * (point[1] - source.place[1]);
        let vz = (source.place[1] - old.place[1]) / step + omega * (point[0] - source.place[0]);
        -(vx * dent[1] + vz * dent[2])
    });
    [dent[0] as f32, dent[1] as f32, dent[2] as f32, rate as f32]
}

fn legacy_dent(
    source: BodyPressure,
    admitted: u32,
    point: [f64; 2],
    origins: [[i32; 2]; 3],
) -> [f64; 3] {
    match admitted {
        NEAR_BIT => {
            let Some(long) = long_band(source, point, origins[NEAR], NEAR, DIVIDER_METRES, true)
            else {
                return [0.0; 3];
            };
            // The short band is the Gaussian less its long-band complement
            // on the fine grid, including the DC component the step omits.
            let full = gaussian(source, point);
            std::array::from_fn(|i| full[i] - long[i])
        }
        FAR_BIT => {
            long_band(source, point, origins[FAR], FAR, DIVIDER_METRES, false).unwrap_or([0.0; 3])
        }
        _ => gaussian(source, point),
    }
}

fn split_dent(
    source: BodyPressure,
    admitted: u32,
    point: [f64; 2],
    origins: [[i32; 2]; 3],
) -> [f64; 3] {
    // When all bands cover this point, their shares have the same sum as the original source.
    let covers = |level: usize| {
        let metres = f64::from(CELL_METRES[level]);
        (0..2).all(|i| {
            let cell = point[i] / metres - f64::from(origins[level][i]);
            (0.0..f64::from(GRID_WIDTH - 1)).contains(&cell)
        })
    };
    if admitted == (NEAR_BIT | FAR_BIT | FINE_BIT) && (0..3).all(covers) {
        return gaussian(source, point);
    }
    let low = |level: usize, divider, dc| {
        long_band(source, point, origins[level], level, divider, dc).unwrap_or([0.0; 3])
    };
    let mut dent = [0.0; 3];
    let mut add = |positive: [f64; 3], negative: [f64; 3]| {
        for i in 0..3 {
            dent[i] += positive[i] - negative[i];
        }
    };
    if admitted & FAR_BIT != 0 && covers(FAR) {
        add(low(FAR, DIVIDER_METRES, false), [0.0; 3]);
    }
    if admitted & NEAR_BIT != 0 && covers(NEAR) {
        add(
            low(NEAR, FINE_DIVIDER_METRES, false),
            low(NEAR, DIVIDER_METRES, false),
        );
    }
    if admitted & FINE_BIT != 0 && covers(FINE) {
        add(
            gaussian(source, point),
            low(FINE, FINE_DIVIDER_METRES, true),
        );
    }
    dent
}

fn gaussian(source: BodyPressure, point: [f64; 2]) -> [f64; 3] {
    let [x, z] = std::array::from_fn(|i| point[i] - source.place[i]);
    let (sin, cos) = source.heading.sin_cos();
    let [along, across] = source.footprint;
    let u = (cos * x + sin * z) / along;
    let v = (-sin * x + cos * z) / across;
    let h = source.force * (-0.5 * u.mul_add(u, v * v)).exp()
        / (TAU * along * across * f64::from(DENSITY * GRAVITY));
    [
        h,
        -h * (u * cos / along - v * sin / across),
        -h * (u * sin / along + v * cos / across),
    ]
}

// Invert just the long band of the static pressure spectrum. Conjugate modes
// are paired, and the phasors and derivative multipliers depend on only one
// axis. This runs only for a query by a partly admitted source.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the band edge is positive and bounds the fixed phasor table"
)]
fn long_band(
    source: BodyPressure,
    point: [f64; 2],
    origin: [i32; 2],
    level: usize,
    divider: f64,
    dc: bool,
) -> Option<[f64; 3]> {
    let metres = f64::from(CELL_METRES[level]);
    let side = f64::from(GRID_WIDTH);
    let span = side * metres;
    let grid = std::array::from_fn::<_, 2, _>(|i| point[i] / metres - f64::from(origin[i]));
    if grid.iter().any(|&p| !(0.0..side - 1.0).contains(&p)) {
        return None;
    }
    let band_start = 0.8 / divider;
    let band_end = 1.2 / divider;
    let edge = span * band_end;
    let edge_squared = edge * edge;
    let limit = edge as u32;
    let mut phase = [[[0.0; 3]; MAX_BIN + 1]; 2];
    for (axis, phases) in phase.iter_mut().enumerate() {
        let cell = grid[axis].floor();
        let weight = grid[axis] - cell;
        let offset = cell + f64::from(origin[axis]) - source.place[axis] / metres;
        for bin in 0..=limit {
            let k = TAU * f64::from(bin) / side;
            let (lo_sin, lo_cos) = (k * offset).sin_cos();
            let (hi_sin, hi_cos) = (k * (offset + 1.0)).sin_cos();
            phases[bin as usize] = [
                (1.0 - weight) * lo_cos + weight * hi_cos,
                (1.0 - weight) * lo_sin + weight * hi_sin,
                k.sin() / metres,
            ];
        }
    }
    let (sin, cos) = source.heading.sin_cos();
    let [along, across] = source.footprint;
    let limit = i32::try_from(limit).expect("band lies within the grid");
    let mut sum = [if dc { 1.0 } else { 0.0 }, 0.0, 0.0];
    for x in 0..=limit {
        let [cx, sx, dx] = phase[0][x as usize];
        for z in if x == 0 { 1 } else { -limit }..=limit {
            let radius_squared = f64::from(x * x + z * z);
            if radius_squared >= edge_squared {
                continue;
            }
            let cycles_per_metre = radius_squared.sqrt() / span;
            let t = ((cycles_per_metre - band_start) / (band_end - band_start)).clamp(0.0, 1.0);
            let band = 1.0 - t * t * (3.0 - 2.0 * t);
            let kx = TAU * f64::from(x) / span;
            let kz = TAU * f64::from(z) / span;
            let u = (cos * kx + sin * kz) * along;
            let v = (-sin * kx + cos * kz) * across;
            let amplitude = 2.0 * band * (-0.5 * u.mul_add(u, v * v)).exp();
            let [cz, mut sz, mut dz] = phase[1][z.unsigned_abs() as usize];
            if z < 0 {
                sz = -sz;
                dz = -dz;
            }
            let sine = sx * cz + cx * sz;
            sum[0] += amplitude * (cx * cz - sx * sz);
            sum[1] -= amplitude * sine * dx;
            sum[2] -= amplitude * sine * dz;
        }
    }
    let scale = source.force / (f64::from(DENSITY * GRAVITY) * span * span);
    Some(sum.map(|v| v * scale))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn travelling_dent_has_zero_encounter_rate_on_its_own_hull() {
        let dt = 1.0 / 60.0;
        let centre = [18.3, -20.1];
        let axis = 0.36_f64;
        let body = BodyPressure {
            id: 8,
            place: centre,
            heading: axis,
            footprint: [1.45, 0.58],
            force: 3600.0 * 9.80665,
        };
        let [vx, vz] = [10.0, -0.5];
        let omega = 0.61;
        let old = BodyPressure {
            place: [centre[0] - vx * dt, centre[1] - vz * dt],
            heading: axis - omega * dt + TAU,
            ..body
        };
        for x in [-2.0, 0.0, 2.0] {
            for z in [-0.5, 0.5] {
                let p = [centre[0] + x, centre[1] + z];
                let speed = [vx - omega * z, vz + omega * x];
                let levels = NEAR_BIT | FAR_BIT;
                let [_, sx, sz, rate] = at(body, levels, p, [[0; 2]; 3], false, Some((old, dt)));
                let encounter =
                    f64::from(rate) + speed[0] * f64::from(sx) + speed[1] * f64::from(sz);
                assert!(
                    encounter.abs() < 1e-6,
                    "station {p:?}, encounter {encounter}"
                );
                let h = |t: f64| {
                    gaussian(
                        BodyPressure {
                            place: [centre[0] + t * vx, centre[1] + t * vz],
                            heading: axis + t * omega,
                            ..body
                        },
                        p,
                    )[0]
                };
                assert!(((h(1e-6) - h(-1e-6)) * 5e5 - f64::from(rate)).abs() < 1e-6);
                assert_eq!(at(body, levels, p, [[0; 2]; 3], false, None)[3], 0.0);
            }
        }
    }
}
