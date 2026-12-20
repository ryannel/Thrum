//! A material coordinate for the capillary ripples on the jet.
//!
//! The boundary solver redistributes its panels by arc length. Thus
//! motion of a panel is not motion of the water. Subtract the grid
//! velocity, project the remainder onto the local tangent and trace
//! material paths through the periodic table. The mean panel coordinate
//! over one incoming period removes secular drift without a phase seam.
//! These labels carry only the high-frequency slope variance. They cannot
//! displace the surface or change a water query.

use super::Station;
use glam::DVec2;

#[derive(Clone, Copy, Default)]
struct Trace {
    from: f64,
    mean: f64,
}

fn sample<T: Copy>(row: &[T], x: f64) -> (T, T, f64) {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "coordinate bounded by the fixed end panels"
    )]
    let i = (x as usize).min(row.len() - 2);
    (row[i], row[i + 1], x - i as f64)
}

fn drift(row: &[Station], past: &[Station], next: &[Station], step: f64, dt: f64) -> Vec<f64> {
    let mut velocity = vec![0.0; row.len()];
    let displacement = |v: Station| DVec2::new(v[0], v[1]);
    for j in 1..row.len() - 1 {
        let chord =
            DVec2::new(step, 0.) + 0.5 * (displacement(row[j + 1]) - displacement(row[j - 1]));
        let fluid = DVec2::new(row[j][2], row[j][3]) * dt;
        let grid = 0.5 * (displacement(next[j]) - displacement(past[j]));
        if chord.length_squared() > 1.0e-12 {
            velocity[j] = (fluid - grid).dot(chord) / chord.length_squared();
        }
    }
    velocity
}

/// Keep the maps increasing, including across rapid compression at
/// impact. Each substep keeps the change of relative travel between
/// adjacent nodes below half their spacing.
fn backward(out: &mut [Trace], now: &[f64], past: &[f64]) {
    let strain = |r: &[f64]| r.windows(2).map(|p| (p[1] - p[0]).abs()).fold(0., f64::max);
    let fastest = strain(now).max(strain(past));
    let end = (now.len() - 1) as f64;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positive grid-limited substeps"
    )]
    let steps = (2.0 * fastest).ceil().clamp(1.0, 2.0 * end) as usize;
    let h = 1.0 / steps as f64;
    let rate = |r: &[f64], p| {
        let (a, b, f) = sample(r, p);
        a + (b - a) * f
    };
    for (i, p) in out.iter_mut().enumerate() {
        let mut x = i as f64;
        for m in 0..steps {
            let u = (m as f64 + 0.5) * h;
            let v = rate(now, x) * (1.0 - u) + rate(past, x) * u;
            x = (x - h * v).clamp(0.0, end);
        }
        *p = Trace {
            from: x,
            mean: f64::midpoint(x, i as f64),
        };
    }
}

/// Compose pairs of equal time intervals, reading the earlier map
/// where the later one ends. The 256 steps require eight such sweeps.
fn double(out: &mut [Trace], paths: &[Trace], width: usize, ticks: usize) {
    let period = paths.len() / width;
    for (t, row) in out.chunks_exact_mut(width).enumerate() {
        let first = ((t + period - ticks) % period) * width;
        let earlier = &paths[first..first + width];
        let later = &paths[t * width..(t + 1) * width];
        for (next, p) in row.iter_mut().zip(later) {
            let (a, b, f) = sample(earlier, p.from);
            next.from = a.from + (b.from - a.from) * f;
            next.mean = f64::midpoint(p.mean, a.mean + (b.mean - a.mean) * f);
        }
    }
}

pub(super) fn offsets(rows: &[&[Station]], step: f64, period: f64) -> Vec<f32> {
    let count = rows.len() - 1;
    let width = rows[0].len();
    debug_assert_eq!(rows[0], rows[count]);
    assert!(count.is_power_of_two());
    let dt = period / count as f64;
    let rates: Vec<_> = (0..count)
        .map(|t| {
            drift(
                rows[t],
                rows[(t + count - 1) % count],
                rows[t + 1],
                step,
                dt,
            )
        })
        .collect();
    let mut out = periodic(&rates, step);
    out.extend_from_within(..width);
    out
}

// Integrate cross-shore transport on the fixed centres. Pack the
// material label beside the free surface offset above that centre.
// Alongshore drift stays in the stocks.
pub(in super::super) fn append_shore(
    table: &mut Vec<[f32; 4]>,
    strip: &thrum_water_model::Runup,
    period: f64,
) {
    let [nx, ny, count] = strip.size();
    let step = strip.grid()[2];
    let dt = period / count as f64;
    let base = table.len();
    let n = strip.samples().len();
    table.resize(base + n.div_ceil(2), [0.; 4]);
    let mut rates = vec![vec![0.; nx]; count];
    for j in 0..ny {
        for (t, row) in rates.iter_mut().enumerate() {
            let at = (t * ny + j) * nx;
            for (p, sample) in row.iter_mut().zip(&strip.samples()[at..at + nx]) {
                *p = f64::from(sample[1]) * dt / step;
            }
        }
        let shifts = periodic(&rates, step);
        for (t, row) in shifts.chunks_exact(nx).enumerate() {
            let first = (t * ny + j) * nx;
            for (i, &v) in row.iter().enumerate() {
                let index = first + i;
                let pair = &mut table[base + index / 2];
                let lane = 2 * (index % 2);
                pair[lane] = v;
                pair[lane + 1] = strip.surface_offsets()[index];
            }
        }
    }
}

fn periodic(rates: &[Vec<f64>], step: f64) -> Vec<f32> {
    let count = rates.len();
    let width = rates[0].len();
    debug_assert!(count.is_power_of_two());
    let mut paths = vec![Trace::default(); width * count];
    for (t, row) in paths.chunks_exact_mut(width).enumerate() {
        backward(row, &rates[t], &rates[(t + count - 1) % count]);
    }
    let mut scratch = vec![Trace::default(); paths.len()];
    let mut span = 1;
    while span < count {
        double(&mut scratch, &paths, width, span);
        std::mem::swap(&mut paths, &mut scratch);
        span *= 2;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "GPU material coordinates in metres"
    )]
    let out: Vec<f32> = paths
        .iter()
        .enumerate()
        .map(|(i, p)| ((p.mean - (i % width) as f64) * step) as f32)
        .collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn capillaries_follow_material_motion_and_ignore_panel_relabelling() {
        const N: usize = 256;
        let step = 0.25;
        let period = 8.;
        let mut rows: Vec<_> = (0..N)
            .map(|i| {
                let phase = TAU * i as f64 / N as f64;
                vec![[0., 0., TAU / period * phase.cos(), 0.]; 65]
            })
            .collect();
        rows.push(rows[0].clone());
        let solve = |r: &[Vec<Station>]| {
            offsets(
                &r.iter().map(Vec::as_slice).collect::<Vec<_>>(),
                step,
                period,
            )
        };
        let labels = solve(&rows);
        assert_eq!(&labels[..65], &labels[N * 65..]);
        for (i, row) in labels.as_chunks::<65>().0.iter().enumerate() {
            let displacement = (TAU * i as f64 / N as f64).sin();
            assert!((f64::from(row[32]) + displacement).abs() < 0.0001);
            assert!(row.windows(2).all(|p| f64::from(p[1] - p[0]) >= -step));
        }
        // Move nodes with this current. The fluid velocity in the new
        // grid is zero to the central-difference error.
        for (i, row) in rows.iter_mut().enumerate() {
            for p in row {
                p[0] = (TAU * (i % N) as f64 / N as f64).sin();
            }
        }
        assert!(solve(&rows).into_iter().all(|v| v.abs() < 0.00011));
    }
}
