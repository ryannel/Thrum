//! Stationary gravity waves in a stable layer. The near-surface
//! streamlines follow a bell ridge. The upper disturbance retains
//! the first vertical mode of a trapped wave.
use super::{Front, Lift, Supply, smooth};
use crate::{Error, State};

/// A finite moist airstream crossing a ridge. Terrain and air distances
/// use the same world datum as a point query, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ridge {
    /// Centre of the ridge in XZ.
    pub summit: [f64; 2],
    /// Unit XZ vector perpendicular to the ridge.
    pub across: [f64; 2],
    /// Elevation at the foot.
    pub elevation: f64,
    /// Relief above the foot.
    pub height: f64,
    /// Half width across the crest at half height.
    pub width: f64,
    /// Along-ridge extent on either side of the summit.
    pub length: f64,
    /// Height above the foot of the elevated moist layer.
    pub level: f64,
    /// Distance to the dry air upstream at time zero. Humidity falls
    /// through the second half of this distance.
    pub supply: f64,
}

impl Front {
    /// Force a cap and lee wave with the same moist flow.
    ///
    /// # Errors
    /// Requires stratified air, a finite ridge in the active site,
    /// a unit normal and a moist layer below the sounding's upper cap.
    pub fn with_ridge(self, ridge: Ridge) -> Result<Self, Error> {
        let [nx, nz] = ridge.across;
        if !(0.999_999..=1.000_001).contains(&nx.hypot(nz))
            || !ridge.summit.iter().all(|v| v.abs() <= 8000.)
            || !(0.0..=5000.0).contains(&ridge.elevation)
            || !(100.0..=2500.0).contains(&ridge.height)
            || !(300.0..=5000.0).contains(&ridge.width)
            || !(800.0..=36000.0).contains(&ridge.length)
            || !(1.5 * ridge.height..=self.air.cap - ridge.elevation - 2.0 * ridge.height)
                .contains(&ridge.level)
            || !(1000.0..=1e6).contains(&ridge.supply)
        {
            return Err(Error::Invalid);
        }
        self.lift(Lift::Ridge(ridge))
    }
}

impl Ridge {
    pub(super) fn columns(
        self,
        source: &Supply,
        deck: &mut super::Deck,
        state: &State,
        air: super::super::Sounding,
    ) {
        let [nx, nz] = self.across;
        let [x0, z0] = self.summit;
        let wind = state.parameters().wind;
        let u = nx * wind[0] + nz * wind[1];
        // Nonrotating linear dispersion for a stationary disturbance.
        // The forcing spectrum of an Agnesi ridge falls as exp(-k a).
        let n2 = 9.81 * (0.0098 - 0.001 * air.lapse_rate).max(0.0) / (273.15 + air.temperature);
        let m = std::f64::consts::FRAC_PI_2 / self.level;
        let k = (n2 / (u * u).max(1.0e-6) - m * m).max(0.).sqrt();
        let ka = k * self.width;
        let amplitude = ka * (1. - ka).exp();
        let relief = self.height * u.abs() / u.hypot(n2.sqrt() * self.height).max(1e-6);
        let coverage = smooth(state.parameters().coverage);
        let dry = (nx * deck.travel[0] + nz * deck.travel[1]) * u.signum();
        let required = air.base();
        let scale = self.height;
        // A parabolic profile of saturation deficit in each moist
        // layer gives thinning margins where uplift approaches the
        // condensation height. Air crosses a stationary pressure field.
        for upper in [false, true] {
            source.sample(deck, |x, z, [lift, moisture], _| {
                let [a, b] = [x - x0, z - z0];
                let downstream = (nx * a + nz * b) * u.signum();
                let along = (-nz * a + nx * b) / self.length;
                let section = relief / (1. + along * along);
                let displacement = if upper {
                    let distance = downstream.max(0.);
                    let phase = k * distance;
                    -section * amplitude * phase.sin() * (-phase / 22.).exp()
                } else {
                    section / (1. + (downstream / self.width).powi(2))
                };
                let altitude = if upper { self.level } else { 0.6 * scale };
                let centre = self.elevation + altitude + displacement;
                let drying = smooth(2. * (dry - downstream) / self.supply - 1.);
                let need = (required + scale * (drying + 0.055 * moisture)).max(0.);
                let excess = (displacement * (1. + 0.035 * lift) - need).max(0.);
                let half = (0.44 * scale * excess).sqrt();
                let peak = 0.54 * coverage * smooth(excess / (0.30 * scale)).sqrt();
                [centre - half, centre + half, peak, 0.]
            });
        }
    }
}
