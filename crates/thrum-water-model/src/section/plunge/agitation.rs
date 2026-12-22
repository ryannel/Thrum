//! Transverse motion of an exposed crest and the ensuing hydraulic jump.
//! Both responses have zero mean at fixed cross-shore station and age.
use super::{BreakerRun, G, PANELS, TAU};

// Four short gravity waves travelling across the exposed sheet. Integral
// harmonics close with the incident train. Alternate their directions and
// stagger the phases so they do not all peak at the survey origin.
// Match crest_ripple in surf.wgsl, including the speed and slope bounds.
pub(super) fn crest(
    along: f64,
    phase: f64,
    clear: f64,
    forward: f64,
    wave: super::Component,
) -> [f64; 2] {
    if clear <= 0. || forward <= 0. {
        return [0.; 2];
    }
    let frequency = wave.frequency();
    let mut rise = 0.;
    let mut lift = 0.;
    let mut peak = 0.;
    let mut slope = 0.;
    for (n, direction, offset) in [
        (8., 1., 0.),
        (13., -1., 0.25),
        (17., 1., 0.5),
        (21., -1., 0.75),
    ] {
        let w = n * frequency;
        let k = w * w / G;
        let (sin, cos) = (direction * k * along + TAU * (offset - n * phase)).sin_cos();
        rise += cos / w;
        lift += sin;
        peak += w.recip();
        slope += k / w;
    }
    // Still air gives a scale for the energy available to the sheet.
    // Four equal-speed modes have twice one mode's squared speed as
    // their total velocity variance. Bound a coherent peak separately.
    let spread = (1.225_f64 / (2. * 1000.)).sqrt() * forward;
    let t = (clear / wave.amplitude).min(1.);
    let speed =
        t * t * (3. - 2. * t) * spread.min(slope.recip()).min(0.125 * wave.amplitude / peak);
    [speed * rise, speed * lift]
}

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

// The swash grid carries the turnover power P = k^(3/2). Reconstruct
// the same pressure and vertical-velocity limited response over fixed
// columns, using the nearest harmonics of the inflow period for a
// continuous wrap. Limit even a fully coherent peak to half the depth.
pub(super) fn runup(
    depth: f64,
    power: f64,
    s: f64,
    l: f64,
    phase: f64,
    wave: super::Component,
) -> f64 {
    if power <= 0.0 || depth <= 0.0 {
        return 0.;
    }
    let k = power.powf(2. / 3.);
    let scale = TAU / (8. * wave.amplitude);
    let omega = wave.frequency();
    let mut rise = 0.;
    let mut peak = 0.;
    let mut gradient = 0.;
    let mut variance = 0.;
    for (a, b) in [(3.0_f64, 4.), (-4., 7.), (6., 11.), (-9., 17.)] {
        let n = ((G * scale * a.hypot(b)).sqrt() / omega).round().max(1.);
        let inv = 1. / (omega * n);
        rise += (scale * (a * s + b * l) - n * TAU * phase).cos() * inv;
        variance += 0.5 * inv * inv;
        peak += inv;
        gradient += scale * a.hypot(b) * inv;
    }
    let speed = (2. * k / (3. * G * variance.sqrt())).min((k / 3.).sqrt());
    // Bound the combined slope even if all four modes align.
    // These are unresolved ripples on top of the bore.
    speed.min(0.5 * depth / peak).min(gradient.recip()) * rise
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runup_relief_is_periodic_zero_mean_and_leaves_water_on_the_bed() {
        let wave = thrum_sea_model::Component {
            wave_vector: [-0.08, 0.02],
            amplitude: 1.9,
            phase: 0.5,
        };
        for h in [-0.03, 0., 0.0001, 0.2, 1.7] {
            for power in [0., 0.001, 12.] {
                let rise = |t| runup(h, power, 0.4, -2.91, t, wave);
                let mut mean = 0.;
                let mut motion = 0.;
                for i in 0..256 {
                    let t = f64::from(i) / 256.;
                    let x = rise(t);
                    assert!(x.abs() <= 0.5 * h.max(0.));
                    assert!((x - rise(t + 1.)).abs() < 1e-12);
                    mean += x / 256.;
                    motion += x.abs();
                }
                assert!(mean.abs() < 1e-12);
                assert_eq!(motion > 0., h > 0. && power > 0.);
            }
        }
    }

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
