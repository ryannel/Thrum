//! Wind chop on the existing SEA phase lattice. The long waves still
//! come from SEA or the explicit incident swell. For the shorter
//! wavelengths use the gravity and capillary curvature spectra from
//! Elfouhaily et al. (1997), equations 30-32, 34, 37, 40-44 and 57.
use std::f64::consts::{PI, TAU};
use thrum_sea_model::{Forcing, SeaError, Spectrum};

const G: f64 = 9.81;
const KM: f64 = 370.0;

// Neutral wind at ten metres, smooth-flow limit and the low-wind
// Charnock parameter of COARE 3.0. No thermal stratification model.
fn friction(speed: f64) -> f64 {
    let a = 0.011 + 0.007 * ((speed - 10.0) / 8.0).clamp(0.0, 1.0);
    let mut u = speed * 0.04;
    for _ in 0..8 {
        let roughness = a * u * u / G + 0.11 * 1.5e-5 / u;
        u = 0.4 * speed / (10.0 / roughness).ln();
    }
    u
}

struct Wind {
    peak: f64,
    age: f64,
    width: f64,
    enhancement: f64,
    drift: f64,
    gravity: f64,
    capillary: f64,
    peak_speed: f64,
    minimum: f64,
    fetch: f64,
}
impl Wind {
    fn new(speed: f64, fetch: f64) -> Self {
        let age = 0.84
            * (fetch * G / (22_000.0 * speed * speed))
                .powf(0.4)
                .tanh()
                .powf(-0.75);
        let peak_speed = speed / age;
        let minimum = (2.0 * G / KM).sqrt();
        let drift = friction(speed) / minimum;
        let small = if drift <= 1.0 { 1.0 } else { 3.0 };
        Self {
            peak: G / (peak_speed * peak_speed),
            age,
            width: 0.08 * (1.0 + 4.0 / age.powi(3)),
            enhancement: (1.7 + 6.0 * age.log10().max(0.0)).ln(),
            drift,
            gravity: 0.006 * age.sqrt() * peak_speed,
            capillary: 0.01 * (1.0 + small * drift.ln()).max(0.0) * minimum,
            peak_speed,
            minimum,
            fetch,
        }
    }

    // Plant input and bulk viscous loss are rates of change of variance,
    // per second. The developed spectrum already accounts for saturation.
    // Only propagate a net loss while the packet crosses this fetch.
    fn surviving(&self, k: f64, c: f64) -> f64 {
        // Reference clean water, near 20 °C. No surface film or thermal model.
        const VISCOSITY: f64 = 1.0e-6;
        let shear = self.drift * self.minimum;
        let input = 0.04 * shear * shear * k / c;
        let loss = 4.0 * VISCOSITY * k * k;
        if input >= loss {
            return 1.;
        }
        let capillary = (k / KM).powi(2);
        // d omega/dk with omega² = g k (1 + k² / km²).
        let group = 0.5 * c * (1.0 + 3.0 * capillary) / (1.0 + capillary);
        let decay = (loss - input) * (self.fetch / group);
        (-decay).exp()
    }

    // Omnidirectional slope variance per log wavenumber and the
    // directional second harmonic. The latter integrates to zero.
    fn spectrum(&self, k: f64) -> (f64, f64) {
        let c = (G / k * (1.0 + (k / KM).powi(2))).sqrt();
        let offset = (k / self.peak).sqrt() - 1.0;
        let gain = (-0.5 * (offset / self.width).powi(2)).exp();
        let gravity =
            self.gravity * (self.enhancement * gain - self.age / 10_f64.sqrt() * offset).exp();
        let capillary = self.capillary * (-0.25 * (k / KM - 1.0).powi(2)).exp();
        let power = f64::midpoint(gravity, capillary) * (-1.25 * (self.peak / k).powi(2)).exp() / c;
        let spread = (0.25 * std::f64::consts::LN_2
            + 4.0 * (c / self.peak_speed).powf(2.5)
            + 0.13 * self.drift * (self.minimum / c).powf(2.5))
        .tanh();
        (power * self.surviving(k, c), spread)
    }
}

/// Build wind chop over a body's fetch on the existing SEA phase lattice.
/// Keeps the long wind component, filters the three short-wave bands and
/// their slope tail together. Add incident swell separately.
///
/// # Errors
/// Returns the SEA validation error on invalid forcing. Returns
/// [`SeaError::InvalidInput`] for a forcing that includes swell.
pub fn wind_chop(forcing: &Forcing) -> Result<Spectrum, SeaError> {
    if !forcing.swells.is_empty() {
        return Err(SeaError::InvalidInput);
    }
    let basis = Spectrum::build(forcing)?;
    if forcing.wind_speed < 0.01 {
        return Ok(basis);
    }
    let wind = Wind::new(forcing.wind_speed, forcing.fetch);
    let (z, x) = forcing.wind_direction.sin_cos();
    let mut amplitudes: Vec<_> = basis.long.iter().map(|m| m.amplitude).collect();
    for band in &basis.cascades {
        let step = TAU / band.length();
        for mode in band.components() {
            let [kx, kz] = mode.wave_vector;
            let k2 = kx * kx + kz * kz;
            let (slope, spread) = wind.spectrum(k2.sqrt());
            let along = kx * x + kz * z;
            // Put each opposing pair's energy on the travelling half
            // of the lattice. Preserve the existing component identities.
            let paired = if along == 0.0 {
                1.0
            } else if along > 0.0 {
                2.0
            } else {
                0.0
            };
            let angular = paired * (1.0 + spread * (2.0 * along * along / k2 - 1.0)) / TAU;
            amplitudes.push(step * (2.0 * slope * angular).sqrt() / k2);
        }
    }
    // Leave power below the last resolved lattice interval available
    // to the microfacet filter down to SEA's one centimetre cutoff.
    let edge = 256.0 * PI / basis.cascades[2].length();
    let delta = (TAU / 0.01 / edge).ln() / 1024.0;
    let tail = (0..1024)
        .map(|i| wind.spectrum(edge * ((f64::from(i) + 0.5) * delta).exp()).0)
        .sum::<f64>()
        * delta;
    basis.with_amplitudes(&amplitudes, tail)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn forcing(speed: f64, fetch: f64) -> Forcing {
        Forcing {
            wind_speed: speed,
            wind_direction: 3.34,
            fetch,
            swells: vec![],
        }
    }

    #[test]
    fn short_waves_keep_the_phase_lattice_and_integrated_slope() {
        for (speed, reach) in [(1.116, 71.), (1.92, 71.), (3., 24.), (7.1, 28_000.)] {
            let forcing = forcing(speed, reach);
            let wave = wind_chop(&forcing).unwrap();
            let basis = Spectrum::build(&forcing).unwrap();
            let mut power = wave.tail_slope_variance;
            for (fixed, changed) in basis.cascades.iter().zip(&wave.cascades) {
                assert_eq!(fixed.components().len(), changed.components().len());
                for (a, b) in fixed.components().iter().zip(changed.components()) {
                    assert_eq!(
                        a.wave_vector.map(f64::to_bits),
                        b.wave_vector.map(f64::to_bits)
                    );
                    assert_eq!(a.phase.to_bits(), b.phase.to_bits());
                    let [x, z] = b.wave_vector;
                    power += 0.5 * b.amplitude.powi(2) * (x * x + z * z);
                }
            }
            // Independent radial quadrature (the angular harmonic has zero mean).
            let wind = Wind::new(forcing.wind_speed, forcing.fetch);
            let start = 0.1 * PI;
            let dt = (TAU / 0.01 / start).ln() / 32768.;
            let integral = (0..32768)
                .map(|i| wind.spectrum(start * (dt * f64::from(i)).exp()).0 * dt)
                .sum::<f64>();
            assert!(
                integral > 0. && (power / integral - 1.).abs() < 0.01,
                "{speed} over {reach}: {power} vs {integral}"
            );
        }
    }

    #[test]
    fn growth_competes_with_loss_over_the_group_travel_time() {
        let w = Wind::new(1.116, 71.);
        let k: f64 = 52.;
        let omega = |q: f64| (G * q * (1. + (q / KM).powi(2))).sqrt();
        let phase = omega(k) / k;
        let group = (omega(k + 1e-4) - omega(k - 1e-4)) / 2e-4;
        let net = 0.04 * (friction(1.116) / phase).powi(2) * omega(k) - 4.0e-6 * k * k;
        let mut energy = 1.0;
        let steps = 32_768;
        let dt = w.fetch / (group * f64::from(steps));
        for _ in 0..steps {
            energy += dt * net * energy;
        }
        let remaining = w.surviving(k, phase);
        assert!(remaining > 0. && remaining < 0.5);
        assert!((energy - remaining).abs() < 1e-5);
        assert_eq!(
            Wind::new(7.1, 28_000.).surviving(k, phase).to_bits(),
            1_f64.to_bits()
        );
    }

    #[test]
    fn survival_is_continuous_across_neutral_growth() {
        let w = Wind::new(1.116, 71.);
        let k: f64 = 52.;
        let critical = 4.0e-6 * k * k;
        let phase = 0.04 * (w.drift * w.minimum).powi(2) * k / critical;
        assert!((1. - w.surviving(k, phase)).abs() < 1e-12);
        assert!(w.surviving(k, phase * 1.00001) < 1.);
        assert!(w.surviving(k, phase * 1.00001) > 0.999);
        assert_eq!(w.surviving(k, phase * 0.99999).to_bits(), 1_f64.to_bits());
    }

    #[test]
    fn swell_cannot_be_silently_removed() {
        let mut wind = forcing(3., 90.);
        wind.swells.push(thrum_sea_model::Swell {
            significant_height: 1.0,
            wavelength: 50.,
            direction: 0.,
        });
        assert!(matches!(wind_chop(&wind), Err(SeaError::InvalidInput)));
    }
}
