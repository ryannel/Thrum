//! Periodic continuation of the open-boundary forcing. Each station
//! follows the incoming characteristic. Overlap consecutive responses in
//! their troughs. Opposite raised-cosine weights sum to one. In particular
//! one new offshore crest never resets a breaking crest farther inshore.

use std::f64::consts::PI;

pub(super) struct Travel {
    arrivals: Vec<f64>,
    dt: f64,
    dx: f64,
    entry: f64,
}

impl Travel {
    pub(super) fn new(floors: &[f64], dx: f64, entry: f64, omega: f64, dt: f64) -> Self {
        let mut time = 0.0;
        let mut arrivals = Vec::with_capacity(floors.len() + 1);
        arrivals.push(0.);
        for (i, &z) in floors.iter().enumerate() {
            let end = (i + 1) as f64 * dx;
            let ds = (end - entry).clamp(0., dx);
            time += ds * super::step::wavenumber(omega, -z) / omega;
            arrivals.push(time);
        }
        Self {
            arrivals,
            dt,
            dx,
            entry,
        }
    }
    pub(super) fn match_strike(&mut self, at: f64, x: f64) {
        let mut strike = 0.;
        for (j, pair) in self.arrivals.windows(2).enumerate() {
            strike += (pair[1] - pair[0]) * (x / self.dx - j as f64).clamp(0., 1.);
        }
        if strike > 0. {
            for t in &mut self.arrivals {
                *t = (*t - strike).max(0.) + at * (*t / strike).min(1.);
            }
        }
    }
    pub(super) fn covered(&self, t: f64, period: f64) -> bool {
        t >= self.arrivals.last().copied().unwrap_or_default() + 0.75 * period
    }
    pub(super) fn period<const N: usize>(
        &self,
        raw: &[[f64; N]],
        steps: usize,
        before: impl Fn(f64, f64) -> [f64; N],
    ) -> Vec<[f64; N]> {
        let n = self.arrivals.len();
        let period = self.dt * steps as f64;
        let mut rows = Vec::with_capacity((steps + 1) * n);
        for i in 0..steps {
            let t = i as f64 * self.dt;
            for (j, &arrival) in self.arrivals.iter().enumerate() {
                let mut next = i;
                while (next as f64) * self.dt < arrival {
                    next += steps;
                }
                let apart = (next as f64 * self.dt - arrival) / period;
                let blend = (apart - 0.25) * 2.;
                if blend <= 0. {
                    rows.push(raw[next * n + j]);
                    continue;
                }
                let earlier = if next < steps {
                    let s = self.dx * j as f64 - self.entry;
                    before(s, t - period)
                } else {
                    raw[(next - steps) * n + j]
                };
                if blend >= 1. {
                    rows.push(earlier);
                    continue;
                }
                let later = raw[next * n + j];
                let w = 0.5 - 0.5 * (blend * PI).cos();
                rows.push(std::array::from_fn(|m| {
                    later[m] + w * (earlier[m] - later[m])
                }));
            }
        }
        rows.extend_from_within(..n);
        rows
    }
}
