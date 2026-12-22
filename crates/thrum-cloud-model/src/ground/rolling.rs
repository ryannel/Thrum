//! Mixing in the layer directly above a cold pool or a warm surface.
//! Mean wind, turbulent turnover and a wake act on the same parcels.
//! The bed and the shore stay fixed in the world.

use super::{Density, Field, Ground, State, smooth};
use crate::Error;

impl Ground {
    /// Resolve turbulent transport inside the ground rows. The game supplies
    /// upward sensible heat flux in W/m². Wind shear drives mixing even when
    /// the flux is zero. The row's noise share controls the fraction stirred.
    /// The ordinary moisture, cooling and shore controls still set its bounds.
    ///
    /// # Errors
    /// Rejects flux outside 0..=450 W/m² and zero-depth rows.
    pub fn with_rolling_mist(mut self, heat_flux: f64) -> Result<Self, Error> {
        if !(0.0..=450.).contains(&heat_flux) || self.rows.iter().any(|r| r.depth <= 0.) {
            return Err(Error::Invalid);
        }
        self.heat_flux = Some(heat_flux);
        Ok(self)
    }

    pub(crate) fn near_density(&self) -> Density {
        if self.heat_flux.is_some() {
            Density::Full
        } else {
            Density::Coarse
        }
    }

    /// Distance turned through the row, in layer depths. The local lifting
    /// speed uses the convective velocity scale (surface buoyancy flux times
    /// depth, to the one-third power). The mechanical contribution uses
    /// cumulative wind run so a turn never resets the pattern.
    /// Returns None for the ordinary profile or a missing row.
    #[must_use]
    pub fn turnover(&self, row: usize, state: &State) -> Option<f64> {
        let flux = self.heat_flux?;
        let layer = self.rows.get(row)?;
        let h = layer.depth;
        let buoyancy = 9.81 * flux / (288. * 1.2 * 1005.);
        let w = (buoyancy * h).cbrt();
        let [seconds, run] = state.mixing_history();
        let rise = state.ground().rise(row).unwrap_or(w * seconds);
        Some((rise + 0.14 * run) / h)
    }
}

// A Taylor-Green roll in the vertical plane. In diagonal coordinates
// the two components of the incompressible flow are independent shears.
// A symmetric split preserves area even at a finite displacement.
// Phase depends only on the cross coordinate and the turnover clock.
fn roll(x: f64, y: f64, phase: f64, strength: f64) -> (f64, f64) {
    use std::f64::consts::PI;
    // Uneven steps limit the vertical error at the two walls where
    // the shears must cancel. Use consecutive cosine differences at
    // iπ/7, i = 0..7. The odd and even steps each sum to one.
    const OUTER: f64 = 0.099_031_132_097_580_85;
    const SECOND: f64 = 0.277_479_066_043_685_55;
    let mut a = x + y + phase;
    let mut b = x - y + phase;
    let shear = |q: f64| strength * (PI * q).sin();
    a += OUTER * shear(b);
    b += SECOND * shear(a);
    a += (0.5 - OUTER) * shear(b);
    b += (1. - 2. * SECOND) * shear(a);
    a += (0.5 - OUTER) * shear(b);
    b += SECOND * shear(a);
    a += OUTER * shear(b);
    (f64::midpoint(a, b) - phase, f64::midpoint(a, -b))
}

/// Fraction of an erodible row still condensed. The full field folds
/// parcels through a series of shears. Each moves a coordinate by a
/// function of the other two, preserving volume. The water supply
/// varies more slowly than the overturning of individual plumes.
pub(super) fn condensed(
    field: &Field,
    state: &State,
    point: [f64; 3],
    surface: f64,
    air: [f64; 2],
    depth: f64,
    scales: [f64; 2],
    amount: f64,
    turns: f64,
    parcel: Option<super::MistSample>,
    fidelity: Density,
    row: &super::Fog,
) -> f64 {
    let v = (point[1] - surface) / depth;
    if matches!(fidelity, Density::Coarse) || row.noise == 0. {
        return if parcel.is_some() {
            1. - v.cbrt()
        } else {
            1. - row.noise + row.noise * smooth(0.5 + 0.55 * amount - v)
        };
    }
    let at = [air[0], point[1], air[1]];
    let shift = state.mist_shift(at, surface);
    let renewal = shift[3];
    let y = (v - shift[1] / depth).max(0.);
    let (shear, thermal) = match parcel {
        Some(local) => (local.shear, local.convective),
        None => ([0.; 2], 0.),
    };
    let x = (air[0] - shift[0] - shear[0] * (y - 0.25)) / scales[0];
    let z = (air[1] - shift[2] - shear[1] * (y - 0.25)) / scales[1];
    let n = |x, y, z| field.noise([x, y, z], 70) - 0.5;
    let (s, t, level) = if parcel.is_some() {
        let w = thermal.sqrt();
        let [dx, dz] = shear.map(|d| (w + d / row.depth) * std::f64::consts::FRAC_1_PI);
        let (s, q) = roll(x, y, 2. * n(0.65 * z, 0.19 * turns, 3.8), dx);
        let (t, level) = roll(z, q, 2. * n(3.1, -0.23 * turns, 0.7 * s), dz);
        (s, t, level)
    } else {
        let s = x + 0.91 * n(1.7 * y - turns, 0.18 * turns, z);
        let t = z + 0.84 * n(s, 1.72 * y - turns, -0.21 * turns + 5.);
        (s, t, y)
    };
    let warp = if parcel.is_some() { 0.62 } else { 0.92 };
    let h = level - warp * n(s * 1.41, 0.46 * turns - 19., t * 1.41);
    let lift = h * (1. - 0.7 * thermal);
    let u = s + 0.39 * n(t * 2.7, lift * 3.4 - turns, 0.58 * turns);
    let a = n(u * 2.6, lift * 3.1 - turns, t * 2.6);
    let b = n(
        (u + 0.12 * a) * 6.7,
        lift * 7.1 - 2.4 * turns,
        (t - 0.18 * a) * 6.7,
    );
    if parcel.is_none() {
        let supply = n(0.51 * x, 0.11 * turns + 12., 0.51 * z);
        let excess = 0.55 * amount - h + 1.52 * supply + 0.84 * a + 0.34 * b;
        return 1. - row.noise + row.noise * smooth(0.5 + excess / 0.55);
    }
    // Approximate a percentile of the three scales. The rms of the sum
    // of smooth lattice signals is about 1/4. Cubing a uniform quantile
    // gives a mean fill of 1/4, the reservoir's contact depth. At a given
    // height v the mean surviving fraction is 1 - cbrt(v).
    let broad = n(0.6 * u - 0.45 * t, 0.18 * turns + 12., 0.45 * u + 0.6 * t);
    let rank = smooth(0.5 + broad + std::f64::consts::FRAC_1_SQRT_2 * a + 0.5 * b);
    let wet = smooth(0.5 + 4. * (rank.powi(3) - level));
    // The local clear fraction outside a plume follows the same
    // height law as its mean fill. Estimate it midway between the
    // release and arrival heights. Sinking air draws from above, while
    // the shoulders lift wetter air off the surface.
    let retained = if renewal > 0. {
        let source = f64::midpoint(v, y).min(1.);
        parcel.map_or(1., |p| p.retained(-(-renewal).exp_m1() * source.cbrt()))
    } else {
        1.
    };
    if row.noise >= 1. {
        wet * retained
    } else {
        (1. - row.noise) * (1. - v.cbrt()) + row.noise * wet * retained
    }
}

#[cfg(test)]
mod tests {
    use super::roll;
    use std::f64::consts::PI;

    // Integrate the unsplit velocity in horizontal and vertical
    // coordinates. The stream function is proportional to sin(πx)sin(πy).
    fn reference(mut x: f64, mut y: f64, step: f64) -> (f64, f64) {
        let v = |x: f64, y: f64| {
            let (s, c) = (PI * x).sin_cos();
            let (t, d) = (PI * y).sin_cos();
            (s * d, -c * t)
        };
        let dt = step / 64.;
        for _ in 0..64 {
            let (u, w) = v(x, y);
            let (a, b) = v(x + 0.5 * dt * u, y + 0.5 * dt * w);
            x += dt * a;
            y += dt * b;
        }
        (x, y)
    }

    #[test]
    fn rolls_respect_the_surface_and_match_the_unsplit_flow() {
        // Normalised shear and buoyant speed combine to at most
        // hypot(1, 0.12/0.14). Include opposed shear and both walls.
        for amount in [-0.86, 0.6, 1., 1.32] {
            let strength = amount / PI;
            let phase = -0.37;
            for i in 0..80 {
                let x = f64::from(i) / 40.;
                for j in 0..=24 {
                    let y = f64::from(j) / 24.;
                    let (u, v) = roll(x, y, phase, strength);
                    if j == 0 || j == 24 {
                        assert!((v - y).abs() < 0.0002, "wall at {x} {y} is now {v}");
                    }
                    let (s, t) = reference(x + phase, y, strength);
                    let error = (u + phase - s).hypot(v - t);
                    assert!(error < 0.0033, "roll misses by {error} at {x} {y}");
                }
            }
        }
    }
}
