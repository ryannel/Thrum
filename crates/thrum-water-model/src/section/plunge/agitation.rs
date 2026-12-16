//! Transverse response to the unresolved motion of a hydraulic jump.
//! This is an energy-constrained closure, not a second water level.
//! The four modes average to zero at every cross-shore station and age.
use super::{BreakerRun, G, PANELS, TAU};

impl BreakerRun {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the horizontal sample is inside the prepared run"
    )]
    pub(super) fn agitation(&self, x: f64, l: f64, m: usize, b: f64) -> [f64; 2] {
        let s = x / self.step;
        if !(0.0..PANELS as f64).contains(&s) {
            return [0.; 2];
        }
        let j = s as usize;
        let f = s - j as f64;
        let field = std::array::from_fn(|c| {
            let at = |row: usize| {
                let i = row * (PANELS + 1) + j;
                self.roller[i][c] * (1.0 - f) + self.roller[i + 1][c] * f
            };
            at(m) * (1.0 - b) + at(m + 1) * b
        });
        modes(field, l, self.wave.amplitude)
    }
}

// Release position and elapsed life move as first moments of the same
// tracer as the energy. Resolve four approximately logarithmic bands,
// with no transverse DC term. Equal vertical velocity variance per band.
// Longitudinal and transverse wavenumbers are integer harmonics of
// the incident amplitude scale. The phase follows the release, never
// the current position of a panel, the camera or the render clock.
fn modes([k, _, source, age]: [f64; 4], l: f64, amplitude: f64) -> [f64; 2] {
    if k <= 1.0e-5 {
        return [0.; 2];
    }
    let scale = TAU / (8. * amplitude);
    let mut rise = 0.;
    let mut lift = 0.;
    let mut variance = 0.;
    for (a, b) in [(3.0_f64, 4.), (-4., 7.), (6., 11.), (-9., 17.)] {
        let w = (G * scale * a.hypot(b)).sqrt();
        let phase = scale * (a * source / k + b * l) - w * age / k;
        let (sin, cos) = phase.sin_cos();
        rise += cos / w;
        lift += sin;
        variance += 0.5 / (w * w);
    }
    // Normal Reynolds stress head for isotropic unresolved velocities.
    // Cap the oscillatory vertical velocity variance at one third of
    // the total. Energy remains in the tracer, these are its moments.
    let speed = (2. * k / (3. * G * variance.sqrt())).min((k / 3.).sqrt());
    [speed * rise, speed * lift]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fluctuations_preserve_the_mean_and_respect_the_pressure_and_velocity_budgets() {
        for k in [0.0, 0.07, 0.26, 1.3, 4.2] {
            let a = 2.1;
            let mut mean = [0.; 2];
            let mut ms = [0.; 2];
            for i in 0..256 {
                let v = modes(
                    [k, 0.5, 91.6 * k, 1.19 * k],
                    f64::from(i) * 8. * a / 256.,
                    a,
                );
                for j in 0..2 {
                    mean[j] += v[j] / 256.;
                    ms[j] += v[j] * v[j] / 256.;
                }
            }
            assert!(mean.iter().all(|v| v.abs() < 1e-12));
            assert!(ms[0].sqrt() <= 2. * k / (3. * G) + 1e-12);
            assert!(ms[1] <= 2. * k / 3. + 1e-12);
            if k > 0.0 {
                assert!(ms[0] > 0.0 && ms[1] > 0.0);
            }
        }
    }
}
