//! Backtrace through the combined impulse. Solenoidal kernels alone don't
//! prevent the map p - v(p) from folding at the core of a fast wake.
use super::State;

fn upstream(at: [f64; 3], shift: [f64; 4], step: f64, surface: f64) -> [f64; 3] {
    let mut p = std::array::from_fn(|i| at[i] - step * shift[i]);
    p[1] = p[1].max(surface);
    p
}

impl State {
    fn impulse(&self, at: [f64; 3], surface: f64) -> [f64; 4] {
        let mut sum = [0.; 4];
        for (_, wake) in &self.air.samples {
            let (shift, renewal) = wake.disturb(at, surface);
            for i in 0..3 {
                sum[i] += shift[i];
            }
            sum[3] += renewal;
        }
        sum
    }

    /// The wake carries a finite displacement over one normalized interval.
    /// Two half steps of the classical fourth-order Runge-Kutta method follow
    /// the rotation and accumulate renewal on that same trajectory.
    pub(crate) fn mist_shift(&self, at: [f64; 3], surface: f64) -> [f64; 4] {
        let mut sum = [0.; 4];
        for _ in 0..2 {
            let start = upstream(at, sum, 1., surface);
            let a = self.impulse(start, surface);
            if a.iter().all(|&v| v == 0.) {
                break;
            }
            let b = self.impulse(upstream(start, a, 0.25, surface), surface);
            let c = self.impulse(upstream(start, b, 0.25, surface), surface);
            let d = self.impulse(upstream(start, c, 0.5, surface), surface);
            for i in 0..4 {
                sum[i] += (a[i] + 2. * (b[i] + c[i]) + d[i]) / 12.;
            }
        }
        sum
    }
}
