//! Field carried by water below a breaking lip. The volumetric stocks
//! live on a horizontal grid. Their carrier is the first free surface
//! seen from the bed, even when the lip is moving in the other direction.
use thrum_water_model::BreakerRun;

/// Motion, exit interface, packed carrier, and the optional roller.
pub(super) fn layout(run: Option<&BreakerRun>) -> ([usize; 2], usize) {
    run.map_or(([0, 0], 0), |r| {
        let n = r.rows().len();
        let columns = r.rows().next().map_or(0, <[[_; 4]]>::len);
        ([columns, n], 2 * n + n.div_ceil(2) + r.roller().len())
    })
}

pub(super) fn append(table: &mut Vec<[f32; 4]>, run: &BreakerRun, width: usize) {
    let (entry, dx) = run.grid();
    let guard = 9.81 / run.incident().0.frequency().powi(2);
    let fade = |s: f64| {
        let q = s.clamp(0., 1.);
        q * q * (3. - 2. * q)
    };
    let count = run
        .rows()
        .next()
        .expect("a solved section includes both endpoint rows")
        .len();
    let span = dx * (count - 1) as f64;
    let weights: Vec<_> = (0..count)
        .map(|i| {
            let s = i as f64 * dx;
            fade((s - entry) / guard) * fade(2. * (span - s) / guard)
        })
        .collect();
    let mut buffer = vec![[0.; 2]; count];
    let start = table.len();
    let stride = 2;
    table.resize(start + width * run.rows().len().div_ceil(stride), [0.; 4]);
    for (j, row) in run.rows().enumerate() {
        transport(row, &weights, dx, &mut buffer);
        let at = start + (j / stride) * width;
        let channel = 2 * (j % stride);
        // Store the vertical correction relative to a material lookup
        // at the same abscissa. Keep all other displacements untouched.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "section texture components are f32"
        )]
        for (i, &[height, speed]) in buffer.iter().enumerate() {
            table[at + i][channel] = (height - row[i][1]) as f32;
            table[at + i][channel + 1] = speed as f32;
        }
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "section texture components are f32"
    )]
    for field in run.roller() {
        table.extend(field.iter().map(|q| q.map(|x| x as f32)));
        table.resize(table.len() + width - field.len(), [0.; 4]);
    }
}

fn transport(row: &[[f64; 4]], weights: &[f64], dx: f64, columns: &mut [[f64; 2]]) {
    columns.fill([f64::INFINITY, 0.]);
    let x = |i: usize| i as f64 + row[i][0] * weights[i] / dx;
    for (i, p) in row.windows(2).enumerate() {
        let (a, b) = (x(i), x(i + 1));
        // A reversed edge has gas below it. Only a left-to-right
        // edge can bound the water connected to the bed.
        if a >= b {
            continue;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "span clipped to the sampled interval"
        )]
        let start = a.ceil().max(0.) as usize;
        for (j, value) in columns.iter_mut().enumerate().skip(start) {
            if j as f64 > b {
                break;
            }
            let f = (j as f64 - a) / (b - a);
            let interpolate = |k: usize| p[0][k] + f * (p[1][k] - p[0][k]);
            let level = interpolate(1);
            if level < value[0] {
                *value = [level, interpolate(2)];
            }
        }
    }
    debug_assert!(columns.iter().all(|v| v[0].is_finite()));
}

#[cfg(test)]
mod tests {
    use super::transport;
    #[test]
    fn bubbles_follow_the_trough_until_the_falling_jet_joins_it() {
        // At x=2 the two lower and upper surfaces move in opposite directions.
        let mut row = [
            [0., 0., 0., 0.],
            [2., 3., 5., 0.],
            [-1., 1., 1., 0.],
            [0., -1., -2., 0.],
            [0., 0., 0., 0.],
        ];
        let mut columns = [[0.; 2]; 5];
        transport(&row, &[1.; 5], 1., &mut columns);
        assert_eq!(columns[2], [0., -0.5]);
        row[1] = [0., 3., 5., 0.];
        row[2] = [0., 1., 2., 0.];
        transport(&row, &[1.; 5], 1., &mut columns);
        assert_eq!(columns[2], [1., 2.]);
    }
}
