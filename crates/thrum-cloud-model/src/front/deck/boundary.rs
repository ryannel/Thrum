//! Surface heating, growth of the mixed layer and the height where
//! rising parcels can condense. Heat is prescribed per unit area.
use super::{Front, Lift, Supply, smooth};
use crate::{Error, State};

/// A cool moist sheet under a morning inversion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inversion {
    /// Depth of the initial cool air in metres.
    pub depth: f64,
    /// Overnight temperature depression, kelvin.
    pub cooling: f64,
    /// Weather seconds from the start to the first direct heating.
    pub sunrise: f64,
    /// Peak net sensible heat flux at solar noon, W/m².
    pub heat: f64,
}

/// A capped marine layer encountering warmer land. Positive distances
/// along the shore normal are inland.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marine {
    /// Depth to the inversion in metres.
    pub depth: f64,
    /// Unit XZ shore normal pointing inland.
    pub inland: [f64; 2],
    /// Location along that normal in metres.
    pub coast: f64,
    /// Background sensible heating, W/m².
    pub heat: f64,
    /// Additional heat over land, W/m².
    pub contrast: f64,
    /// Magnitude of the wind difference over the depth of the layer, m/s.
    pub shear: f64,
}

impl Front {
    /// Form fog or low stratus as surface cooling gives way to heating.
    /// The daytime heat supply follows a half-sine over twelve hours.
    ///
    /// # Errors
    /// Requires stratified air, a 15..250 m depth under the cap, at
    /// most 6 K cooling, a finite sunrise within a day of time zero
    /// and a peak flux between 0 and 450 W/m².
    pub fn with_inversion(self, layer: Inversion) -> Result<Self, Error> {
        if !(15.0..=250.0).contains(&layer.depth)
            || layer.depth * 2.0 > self.air.cap
            || !(0.0..=6.0).contains(&layer.cooling)
            || !(-86400.0..=86400.0).contains(&layer.sunrise)
            || !(0.0..=450.0).contains(&layer.heat)
        {
            return Err(Error::Invalid);
        }
        self.lift(Lift::Inversion(layer))
    }

    /// Form a boundary deck and organised convective rolls across a coast.
    /// Wind transport comes from the current weather state.
    ///
    /// # Errors
    /// Requires stratified air, a depth of 300..3000 m below the cap,
    /// a unit normal and finite, supported heat and wind difference.
    pub fn with_marine_layer(self, layer: Marine) -> Result<Self, Error> {
        let [nx, nz] = layer.inland;
        if !(300.0..=3000.0).contains(&layer.depth)
            || layer.depth * 1.6 > self.air.cap
            || !(0.999_999..=1.000_001).contains(&nx.hypot(nz))
            || !(-1e6..=1e6).contains(&layer.coast)
            || !(0.0..=450.0).contains(&layer.heat)
            || !(0.0..=450.0).contains(&layer.contrast)
            || !(0.0..=40.0).contains(&layer.shear)
        {
            return Err(Error::Invalid);
        }
        self.lift(Lift::Marine(layer))
    }
}

// Volumetric heat capacity of the air at the ground, J/(m³ K).
const CAPACITY: f64 = 1.2 * 1005.0;
const LCL: f64 = super::super::ascent::METRES_PER_K;

impl Inversion {
    pub(super) fn columns(self, source: &Supply, deck: &mut super::Deck, state: &State, base: f64) {
        let w = std::f64::consts::TAU / 86400.0;
        let phase = w * (state.time() - self.sunrise).clamp(0., 43200.);
        let energy = self.heat * (1.0 - phase.cos()) / w;
        let heat = energy / (CAPACITY * self.depth);
        let entrained = (heat / (0.6 + self.cooling)).min(1.0);
        let coverage = smooth(state.parameters().coverage);
        let mixed = self.depth * (1.0 + 0.52 * entrained);
        let warming = energy / (CAPACITY * mixed);
        // Under a surface inversion the initial condensation level can
        // lie below the datum. Holes open where mixing raises it above
        // the inversion. No density changes directly with the clock.
        source.sample(deck, |_, _, [lift, moisture], _| {
            let local = warming * (1.0 + 0.38 * lift);
            let floor = base + LCL * (local - self.cooling) - self.depth * 0.52 * moisture;
            let ceiling = mixed + self.depth * (0.14 * moisture + 0.21 * lift);
            let depth = (ceiling - floor).max(0.0);
            let peak = 0.56 * coverage * smooth(depth / (0.86 * self.depth)).sqrt();
            [floor, ceiling, peak, 0.]
        });
    }
}

// Fractions of the inversion depth. These limits also bound the
// column grid before advance, independently of the current coverage.
const RISE: f64 = 0.59;
const MOISTURE: f64 = 0.145;

impl Marine {
    pub(super) fn bounds(self, base: f64) -> [f64; 2] {
        // Surface warming only raises the condensation level. Include
        // the strongest moisture anomaly and a filtering margin. Keep
        // a positive span even in air too dry to reach the inversion.
        let lower = base.min(1.3 * self.depth) - 0.25 * self.depth;
        [lower, 1.67 * self.depth]
    }

    pub(super) fn velocity(self, flux: f64) -> f64 {
        (9.81 * flux * self.depth / (288. * CAPACITY)).cbrt()
    }

    pub(super) fn columns(
        self,
        source: &Supply,
        deck: &mut super::Deck,
        state: &State,
        base: f64,
        seed: u32,
    ) {
        let [u, v] = state.parameters().wind;
        let [nx, nz] = self.inland;
        let depth = self.depth;
        let speed = u.hypot(v);
        let [ox, oz] = state.travel();
        let along = ox * nx + oz * nz;
        let coverage = smooth(state.parameters().coverage);
        let capacity = CAPACITY * depth;
        let alignment = smooth(speed / 3.);
        let age = state.time().max(0.);
        // A parcel samples air from both sides of the coast over a
        // lateral mixing distance comparable to the boundary depth.
        // Integrate this smooth step over its steady crossing.
        let reach = 1.4 * depth;
        let integral = |d: f64| f64::midpoint(d, d.hypot(reach));
        let land = |d: f64| {
            if along.abs() < 0.01 {
                0.5 + 0.5 * d / d.hypot(reach)
            } else {
                ((integral(d) - integral(d - along)) / along).clamp(0., 1.)
            }
        };
        let heat = |x: f64, z: f64| self.heat + self.contrast * land(x * nx + z * nz - self.coast);
        let deposit = |xz: &[f64], columns: &mut [[f32; 4]]| {
            if self.heat + self.contrast == 0. {
                return;
            }
            let orientation = (self.shear * alignment > 0.).then(|| [-v / speed, u / speed]);
            let turnovers = |x, z| self.velocity(heat(x, z)) * (age / depth);
            super::rolls::circulation(seed, depth, orientation, [ox, oz], turnovers, xz, columns);
        };
        source.sample_with_lift(
            deck,
            deposit,
            |x, z, [lift, moisture], resolution, [long, short]| {
                let flux = heat(x, z);
                let warming = flux * (age / capacity);
                let w = self.velocity(flux);
                let thermal = smooth(w / 1.1);
                // Share the variance between aligned rolls and short cells.
                // Stronger heating shifts the balance away from the rolls.
                let roll = self.shear / (self.shear + 2.3 * w + 0.01) * alignment;
                let activity = roll.sqrt() * long + (1. - roll).sqrt() * short;
                let h = 0.47 * resolution * activity + 0.155 * lift;
                let rise = thermal * h / (1. + (h / RISE).powi(2)).sqrt();
                let floor = base + LCL * warming - depth * thermal * MOISTURE * moisture;
                let top = depth * (1. + rise);
                let peak = 0.57 * coverage * smooth((top - floor) / (0.32 * depth)).sqrt();
                [floor, top, peak, 0.]
            },
        );
    }
}
