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
) -> f64 {
    let v = (point[1] - surface) / depth;
    if matches!(fidelity, Density::Coarse) {
        return smooth(0.5 + 0.55 * amount - v);
    }
    let at = [air[0], point[1], air[1]];
    let mut shift = [0.; 3];
    for wake in state.air_wakes() {
        let d = wake.displacement(at, surface);
        shift = std::array::from_fn(|i| shift[i] + d[i]);
    }
    let y = (v - shift[1] / depth).max(0.);
    let (shear, thermal) = match parcel {
        Some(local) => (local.shear, local.convective),
        None => ([0.; 2], 0.),
    };
    let x = (air[0] - shift[0] - shear[0] * (y - 0.25)) / scales[0];
    let z = (air[1] - shift[2] - shear[1] * (y - 0.25)) / scales[1];
    let n = |x, y, z| field.noise([x, y, z], 70) - 0.5;
    let supply = n(0.51 * x, 0.11 * turns + 12., 0.51 * z);
    // Warm rising columns are coherent through more of the layer.
    // The local turnover stretches the fine filaments inside a roll.
    let up = y * (1. - 0.78 * thermal);
    let s = x + 0.91 * n(1.7 * up - turns, 0.18 * turns, z);
    let t = z + 0.84 * n(s, 1.72 * up - turns, -0.21 * turns + 5.);
    let h = y - 0.92 * n(s * 1.41, 0.46 * turns - 19., t * 1.41);
    let lift = h * (1. - 0.7 * thermal);
    let u = s + 0.39 * n(t * 2.7, lift * 3.4 - turns, 0.58 * turns);
    let a = n(u * 2.6, lift * 3.1 - turns, t * 2.6);
    let b = n(
        (u + 0.12 * a) * 6.7,
        lift * 7.1 - 2.4 * turns,
        (t - 0.18 * a) * 6.7,
    );
    let excess = 0.55 * amount - h + 1.52 * supply + 0.84 * a + 0.34 * b;
    if parcel.is_none() {
        return smooth(0.5 + excess / 0.55);
    }
    let moisture = excess - 0.19 - 0.36 * thermal + 0.84 * supply + 0.12 * a + 0.13 * b;
    smooth(0.5 + moisture / 0.29)
}
