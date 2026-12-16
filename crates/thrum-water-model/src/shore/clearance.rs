//! A conservative skip map for the half-cell exposure walk.
use crate::Bed;

pub(super) struct Clearance {
    steps: Vec<u16>,
}

impl Clearance {
    /// Distance in the eight-neighbour grid to an edge or a node which could
    /// be dry at any allowed stage. One map serves all sectors and stages.
    pub(super) fn new(bed: &Bed, lowest: f64) -> Self {
        // Skipping repeated additions is exact for a binary power-of-two
        // spacing. Keep at least a cell of slack for world subtraction and
        // conversion to grid coordinates, even far from the world origin.
        let simple = bed.spacing.is_normal()
            && bed.spacing.to_bits() & ((1_u64 << 52) - 1) == 0
            && bed
                .origin
                .iter()
                .all(|p| (p / bed.spacing).abs() < 2.0_f64.powi(43))
            && bed.size.iter().all(|&n| (n as f64) < 2.0_f64.powi(43))
            && bed.spacing < f64::MAX / 2.0_f64.powi(46);
        if !simple {
            return Self { steps: Vec::new() };
        }
        let scale = bed
            .heights
            .iter()
            .fold(lowest.abs().max(1.0), |a, v| a.max(v.abs()));
        let threshold = lowest - 16.0 * f64::EPSILON * scale;
        let [nx, nz] = bed.size;
        let mut steps: Vec<_> = bed
            .heights
            .iter()
            .enumerate()
            .map(|(i, &h)| {
                if h >= threshold || bed.edge(i) {
                    0
                } else {
                    u16::MAX / 2
                }
            })
            .collect();
        for z in 1..nz - 1 {
            for x in 1..nx - 1 {
                let i = z * nx + x;
                let a = steps[i - 1]
                    .min(steps[i - nx - 1])
                    .min(steps[i - nx])
                    .min(steps[i - nx + 1]);
                steps[i] = steps[i].min(a + 1);
            }
        }
        for z in (1..nz - 1).rev() {
            for x in (1..nx - 1).rev() {
                let i = z * nx + x;
                let a = steps[i + 1]
                    .min(steps[i + nx - 1])
                    .min(steps[i + nx])
                    .min(steps[i + nx + 1]);
                steps[i] = steps[i].min(a + 1);
            }
        }
        // From the low corner of this cell, include its upper corners, the
        // interpolation footprint at the last skipped point and roundoff.
        // Leave the first unproven point to the ordinary bilinear test.
        for n in &mut steps {
            *n = 2 * n.saturating_sub(2);
        }
        Self { steps }
    }

    pub(super) fn ray(
        &self,
        bed: &Bed,
        point: [f64; 2],
        angle: f64,
        level: f64,
        limit: f64,
    ) -> (f64, bool) {
        if self.steps.is_empty() {
            return super::ray(bed, point, angle, level, limit);
        }
        let step = bed.spacing * 0.5;
        let (sin, cos) = angle.sin_cos();
        let mut t = step;
        while t <= limit {
            let Some(w) = bed.weights([point[0] - t * cos, point[1] - t * sin]) else {
                return (t, true);
            };
            let skip = self.steps[w[0].0];
            if skip == 0 {
                if w.iter().map(|&(i, a)| bed.heights[i] * a).sum::<f64>() >= level {
                    return ((t - step).max(0.0), false);
                }
                t += step;
            } else {
                t += f64::from(skip) * step;
            }
        }
        (limit, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shore::ray;

    #[test]
    fn skipping_deep_cells_preserves_every_half_cell_result() {
        for (h, origin) in [
            (0.5, [-15.31, 7.85]),
            (2.0, [1.0e12, -1.0e12]),
            (0.3, [0.0, 0.0]),
        ] {
            let heights = (0..51 * 37)
                .map(|i| {
                    let x = f64::from(i % 51);
                    let z = f64::from(i / 51);
                    if (x - 21.).hypot(z - 8.) < 2.1 {
                        1.0
                    } else if i % 223 == 0 {
                        (-0.3_f64).next_down()
                    } else {
                        (x * 0.1).cos() + 0.042 * z - 2.37
                    }
                })
                .collect();
            let bed = Bed::new(origin, h, [51, 37], heights).unwrap();
            let map = Clearance::new(&bed, -0.3);
            assert_eq!(map.steps.is_empty(), h.to_bits() == 0.3_f64.to_bits());
            for level in [-0.3, 0.1, 0.61] {
                for i in (0..bed.heights.len()).step_by(17) {
                    let p = bed.point(i);
                    for sector in 0..128 {
                        let angle = f64::from(sector) * std::f64::consts::TAU / 128.;
                        let length = if sector % 3 == 0 { 7.86 * h } else { 67.0 * h };
                        let (a, open) = map.ray(&bed, p, angle, level, length);
                        let (b, clear) = ray(&bed, p, angle, level, length);
                        assert_eq!((a.to_bits(), open), (b.to_bits(), clear));
                    }
                }
            }
        }
    }
}
