//! Surface exchange in a shallow, ventilated layer. Evolve total water
//! and liquid-water temperature. At constant pressure their linear
//! combinations give the water and moist enthalpy of a mixture.

use super::{Affinity, Fog, Ground, GroundState};
use crate::{Error, Sounding, front::moisture};

mod patch;
#[cfg(test)]
mod tests;
pub use patch::MistPatch;

const CP: f64 = 1005.;
const LATENT: f64 = 2_500_000.;
const K: f64 = LATENT / CP;
const G: f64 = 9.81;

/// Driver of heat and moisture exchange for a radiative ground row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MistSurface {
    /// A water surface at this temperature in °C. Both sensible
    /// and latent exchange are active.
    Water(f64),
    /// A radiatively cooling surface. Supply the temperature deficit
    /// in K at full cooling. There is no additional water source.
    Ground(f64),
}

/// Current near-surface air, after condensation or evaporation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MistSample {
    /// Air temperature in °C, including latent heating.
    pub temperature: f64,
    /// Mass of water vapour per kg dry air, kg/kg.
    pub vapour: f64,
    /// Suspended liquid mass per cubic metre of air, kg/m³.
    pub liquid_water: f64,
    /// Upward sensible heat flux in W/m². Negative on cooling.
    pub sensible_flux: f64,
    /// Horizontal offset of the upper air from the base, in world XZ metres.
    pub shear: [f64; 2],
    /// Fraction of mixing energy supplied by surface heating.
    pub convective: f64,
    /// Fraction of outside air needed to evaporate all the liquid.
    pub clearing_fraction: f64,
    /// Curvature of the liquid response to entrainment. See `retained`.
    pub dilution_curve: [f64; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Mix {
    // At fixed pressure enthalpy/cp is dry + K * total.
    dry: f64,
    total: f64,
}

impl Mix {
    fn new(t: f64, dew: f64) -> Self {
        Self {
            dry: t,
            total: moisture::saturated_ratio(dew),
        }
    }

    fn toward(self, other: Self, share: f64) -> Self {
        Self {
            dry: self.dry + (other.dry - self.dry) * share,
            total: self.total + (other.total - self.total) * share,
        }
    }

    fn adjust(self) -> MistSample {
        // Find liquid L with L + qsat(T_l + L_v L / cp) = q_total.
        // The left side is monotone. Keep temperature in the interval
        // spanned by valid inputs even when the air changes abruptly.
        let mut liquid = 0.;
        let excess = self.total - moisture::saturated_ratio(self.dry);
        if excess > 0. {
            let mut hi = excess.min((45. - self.dry) / K);
            for _ in 0..30 {
                let mid = f64::midpoint(liquid, hi);
                if mid + moisture::saturated_ratio(self.dry + K * mid) < self.total {
                    liquid = mid;
                } else {
                    hi = mid;
                }
            }
        }
        self.condensed(liquid)
    }

    fn condensed(self, liquid: f64) -> MistSample {
        let temperature = self.dry + K * liquid;
        let vapour = self.total - liquid;
        MistSample {
            temperature,
            vapour,
            liquid_water: liquid * moisture::dry_density(temperature, vapour),
            sensible_flux: 0.,
            shear: [0.; 2],
            convective: 0.,
            clearing_fraction: 1.,
            dilution_curve: [0.; 2],
        }
    }
}

impl MistSample {
    // At fixed pressure the two reservoirs mix linearly. Find the first
    // clear mixture, then fit a cubic through the original, two intermediate
    // and clear parcels. This keeps phase changes off the sampling path.
    fn entrainment(&mut self, local: Mix, air: Mix) {
        self.fit(
            local,
            air,
            |p| p.total > moisture::saturated_ratio(p.dry),
            |p| p.adjust().liquid_water,
        );
    }

    fn fit(
        &mut self,
        local: Mix,
        air: Mix,
        cloudy: impl Fn(Mix) -> bool,
        liquid: impl Fn(Mix) -> f64,
    ) {
        if self.liquid_water <= 0. {
            return;
        }
        let mut wet = 0.;
        let mut clear = 1.;
        for _ in 0..20 {
            let at = f64::midpoint(wet, clear);
            let parcel = local.toward(air, at);
            if cloudy(parcel) {
                wet = at;
            } else {
                clear = at;
            }
        }
        let curvature = |at: f64| {
            let wet = liquid(local.toward(air, at * clear));
            (wet / (self.liquid_water * (1. - at)) - 1.) / at
        };
        let lo = curvature(0.25);
        let hi = curvature(0.75);
        let b = 2. * (hi - lo);
        self.clearing_fraction = clear;
        self.dilution_curve = [lo - 0.25 * b, b];
    }

    /// Liquid retained after replacing part of a wet parcel with fresh air.
    /// The wake cannot exceed the undisturbed envelope.
    #[must_use]
    pub fn retained(self, outside: f64) -> f64 {
        let q = (outside / self.clearing_fraction).clamp(0., 1.);
        let [a, b] = self.dilution_curve;
        ((1. - q) * (1. + q * (a + b * q))).clamp(0., 1.)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Exchange {
    pub(super) index: usize,
    incoming: Mix,
    surface: MistSurface,
    fetch: f64,
    parcel: Mix,
    patch: Option<std::sync::Arc<MistPatch>>,
    sample: MistSample,
    pub(super) envelope: [f64; 2],
    rise: f64,
}

// Within a step ground cooling follows c(t) = target + (c0 - target)
// exp(-t / response). Retain that transient when the layer warms.
#[derive(Clone, Copy)]
struct Cooling {
    initial: f64,
    target: f64,
    response: f64,
}

impl Cooling {
    // Convolve c(t) with the first-order response of the near-surface air.
    // Includes the surface exchange rate, but excludes the deficit in K.
    fn transfer(self, t: f64, contact: f64, rate: f64) -> f64 {
        let decay = 1. / self.response;
        let fast = rate.max(decay);
        let slow = rate.min(decay);
        let diff = fast - slow;
        // The equal-rates limit is t exp(-rt). Use expm1 near the limit
        // and keep both exponents nonpositive even on a very long step.
        let time = if diff > 0. {
            -(-diff * t).exp_m1() / diff
        } else {
            t
        };
        let transient = (-slow * t).exp() * time;
        let steady = -(-rate * t).exp_m1() * (contact / rate);
        (self.target * steady + (self.initial - self.target) * (transient * contact))
            .clamp(0., steady)
    }
}

impl Exchange {
    fn advance(&mut self, row: Fog, seconds: f64, flow: [f64; 2], cooling: Cooling, end: f64) {
        if self.patch.is_some() {
            self.advance_patch(row, seconds, flow, cooling, end);
            return;
        }
        let wind = flow[0].hypot(flow[1]).min(200.);
        let air = self.incoming;
        let (source, deficit) = match self.surface {
            MistSurface::Water(t) => (Mix::new(t, t), 0.),
            MistSurface::Ground(deficit) => (air, deficit),
        };
        // Bulk transfer speed in m/s. Free convection stirs the surface
        // even in still air. The 0.3 m/s residual represents gusts below
        // the resolution of the wind. Use a single transfer coefficient
        // for heat and moisture and a well mixed lower quarter of the row.
        let theta = air.dry + moisture::KELVIN;
        let free = G * row.depth * (source.dry - air.dry).max(0.) / theta;
        let speed = (wind * wind + 0.3 * 0.3 + free).sqrt();
        let contact = 0.0013 * speed;
        let surface_rate = contact / (0.25 * row.depth);
        // Renew with air from upwind and entrain some overlying air
        // as the plumes turn over. Unresolved ventilation takes 30 min.
        let buoyant = (free * contact).cbrt();
        let ventilation = wind / self.fetch + 0.12 * buoyant / row.depth + 1. / 1800.;
        let rate = surface_rate + ventilation;
        let target = air.toward(source, surface_rate / rate);
        self.parcel = self.parcel.toward(target, -(-seconds * rate).exp_m1());
        if deficit > 0. {
            self.parcel.dry -= deficit * cooling.transfer(seconds, surface_rate, rate);
        }
        let mut sample = self.parcel.adjust();
        sample.entrainment(self.parcel, air);
        let density = moisture::dry_density(sample.temperature, sample.vapour);
        let surface = source.dry - deficit * end;
        sample.sensible_flux = CP * density * contact * (surface - sample.temperature);
        let speed = |t: f64, s: f64| {
            let flux = contact * (s - t).max(0.);
            (row.depth * G * flux / (t + moisture::KELVIN)).cbrt()
        };
        // Integrate the convective velocity through the step. Heat and
        // water above are analytic. This displacement is a quadrature.
        let start = speed(
            self.sample.temperature,
            source.dry - deficit * cooling.initial,
        );
        let finish = speed(sample.temperature, surface);
        let supply = (sample.liquid_water / row.liquid_water).min(1.);
        self.turn(row, seconds, flow, sample, [start, finish], supply);
    }

    fn turn(
        &mut self,
        row: Fog,
        seconds: f64,
        flow: [f64; 2],
        mut sample: MistSample,
        [start, finish]: [f64; 2],
        supply: f64,
    ) {
        self.rise = (self.rise + seconds * f64::midpoint(start, finish)).min(f64::MAX);
        let wind = flow[0].hypot(flow[1]).min(200.);
        // Differential advection. Carry the shear through changes of
        // wind, mixing it away over one local overturning time. Bound
        // the calm limit with the same unresolved gust speed.
        let shear = 0.14 * wind.hypot(0.3);
        let speed = shear.hypot(finish);
        let lifetime = row.depth / speed;
        let mix = -(-seconds / lifetime).exp_m1();
        let convection = (finish / speed).powi(2);
        sample.convective = self.sample.convective + (convection - self.sample.convective) * mix;
        sample.shear = std::array::from_fn(|i| {
            let stable = flow[i].clamp(-200., 200.) * 0.12 * lifetime;
            self.sample.shear[i] + (stable - self.sample.shear[i]) * mix
        });
        self.sample = sample;
        self.envelope = sample.envelope(supply);
    }
}

impl MistSample {
    pub(super) fn envelope(self, supply: f64) -> [f64; 2] {
        // In stable air share liquid between depth and peak equally.
        // Buoyant transport can reach the full mixing height, diluting
        // the updraft. Preserve depth times peak in either regime.
        if supply > 0. {
            let stable = supply.sqrt();
            let depth = stable + (1. - stable) * self.convective;
            [depth, supply / depth]
        } else {
            [0.; 2]
        }
    }
}

impl GroundState {
    /// Drive one rolling, radiative row from the air over a surface.
    /// `fetch` is the upwind distance in metres over that surface.
    /// The first call starts clear at the incoming temperature and dew
    /// point. Later changes retain the local heat and water reservoirs.
    /// Call [`crate::State::step_day`] with the same ground table to evolve
    /// all active rows under the true Sun, using the weather clock.
    ///
    /// # Errors
    /// Refuses a missing or incompatible row, an inactive radiative day,
    /// the authored mist preset, an invalid sounding,
    /// fetch outside 0.1..=200000 m, water temperature outside 0..=45 °C
    /// or full surface cooling outside 0..=20 K.
    pub fn set_surface_air(
        &mut self,
        ground: &Ground,
        row: usize,
        air: Sounding,
        surface: MistSurface,
        fetch: f64,
    ) -> Result<(), Error> {
        let fog = ground.rows().get(row).ok_or(Error::Invalid)?;
        let compatible = match surface {
            MistSurface::Water(t) => (0.0..=45.).contains(&t) && fog.affinity != Affinity::Land,
            MistSurface::Ground(d) => (0.0..=20.).contains(&d) && fog.affinity != Affinity::Water,
        };
        if !compatible
            || !air.valid()
            || !(0.1..=200_000.).contains(&fetch)
            || ground.heat_flux.is_none()
            || !fog.radiative
            || !(0.05..=250.).contains(&fog.depth)
            || fog.liquid_water <= 0.
        {
            return Err(Error::Invalid);
        }
        if self.authored_mist || !self.radiative_day {
            return Err(Error::Invalid);
        }
        let incoming = Mix::new(air.temperature, air.dew_point);
        if let Some(local) = self.exchanges.iter_mut().find(|f| f.index == row) {
            local.incoming = incoming;
            local.fetch = fetch;
            local.surface = surface;
        } else {
            self.exchanges.push(Exchange {
                index: row,
                incoming,
                surface,
                fetch,
                parcel: incoming,
                patch: None,
                sample: incoming.adjust(),
                envelope: [0.; 2],
                rise: 0.,
            });
        }
        Ok(())
    }

    /// The evolving parcel for this row, including liquid in excess
    /// of its authored maximum. Returns None for unforced rows or
    /// while the radiative response is disabled. Switching back retains
    /// the weather that evolved while prescribed amounts were shown.
    #[must_use]
    pub fn surface_air(&self, row: usize) -> Option<MistSample> {
        self.exchange(row).map(|p| p.sample)
    }

    pub(super) fn exchange(&self, row: usize) -> Option<&Exchange> {
        if !self.radiative_day || self.authored_mist {
            return None;
        }
        self.exchanges.iter().find(|f| f.index == row)
    }

    pub(super) fn rise(&self, row: usize) -> Option<f64> {
        self.exchange(row).map(|p| p.rise)
    }

    pub(super) fn advance_surface(
        &mut self,
        ground: &Ground,
        dt: f64,
        wind: [f64; 2],
        target: f64,
        response: f64,
    ) {
        if dt == 0. {
            return;
        }
        let cooling = Cooling {
            initial: self.cooling,
            target,
            response,
        };
        let end = self.cooling + (target - self.cooling) * (-(-dt / response).exp_m1());
        for layer in &mut self.exchanges {
            if let Some(row) = ground.rows().get(layer.index)
                && row.radiative
                && row.liquid_water > 0.
                && (0.05..=250.).contains(&row.depth)
                && ground.heat_flux.is_some()
            {
                layer.advance(*row, dt, wind, cooling, end);
            }
        }
        self.cooling = end;
    }
}
