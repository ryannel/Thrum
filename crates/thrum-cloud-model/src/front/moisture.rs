//! Bulk water in a rising parcel and the air it mixes with.
//! This feeds the cloudy margin and the lofted part of the shower.

use super::{FREEZING_RANGE, Sounding};
const GAS: f64 = 287.05;
const SEA_LEVEL: f64 = 101_325.;
pub(crate) const KELVIN: f64 = 273.15;

// Murphy and Koop (2005), equations 7 and 10. Pressure in Pa,
// temperature in K. Use the same mixed phase as the rising water.
// At the coldest legal cap use the lower end of the ice fit.
pub(crate) fn vapour(t: f64) -> f64 {
    let t = t.max(110.);
    let ln = t.ln();
    let ice = || (9.550_426 - 5723.265 / t + 3.530_68 * ln - 0.007_283_32 * t).exp();
    if t <= KELVIN - FREEZING_RANGE {
        return ice();
    }
    let water = (54.842_763 - 6763.22 / t - 4.21 * ln
        + 0.000_367 * t
        + (0.0415 * (t - 218.8)).tanh() * (53.878 - 1331.22 / t - 9.445_23 * ln + 0.014_025 * t))
        .exp();
    if t >= KELVIN {
        return water;
    }
    let f = crate::smooth((KELVIN - t) / FREEZING_RANGE);
    water + f * (ice() - water)
}

fn mixing_ratio(e: f64, p: f64) -> f64 {
    0.622 * e / (p - e)
}

// The shallow surface layer and the warm side of the front
// use the same saturation curve and sea-level reference pressure.
pub(crate) fn saturated_ratio(temperature: f64) -> f64 {
    mixing_ratio(vapour(temperature + KELVIN), SEA_LEVEL)
}

pub(crate) fn dry_density(temperature: f64, vapour: f64) -> f64 {
    let dry_pressure = SEA_LEVEL * 0.622 / (0.622 + vapour);
    dry_pressure / (GAS * (temperature + KELVIN))
}

/// Estimate conversion from cloud water to airborne drops in kg/m³.
pub(super) fn converted(cloud: f64, seconds: f64) -> f64 {
    (cloud - 0.001).max(0.) * (-(-seconds / 1000.).exp_m1())
}

pub(super) struct Supply {
    pressure: f64,
    humidity: f64,
    total: f64,
}

impl Supply {
    pub(super) fn new(air: Sounding) -> Self {
        let saturated = vapour(KELVIN + air.temperature);
        Self {
            pressure: SEA_LEVEL,
            humidity: vapour(KELVIN + air.dew_point) / saturated,
            total: mixing_ratio(saturated, SEA_LEVEL),
        }
    }

    /// Advance the hydrostatic column. At cloud base initialize with
    /// saturated air. Above it exchange total water with the environment,
    /// then relax condensate above 1 g/m³ on the Kessler time scale.
    /// Return suspended mass and evaporation capacity in kg/m³.
    pub(super) fn rise(
        &mut self,
        env: f64,
        anomaly: f64,
        lapse: f64,
        travel: [f64; 2],
        exchange: Option<f64>,
    ) -> [f64; 2] {
        let [dz, dt] = travel;
        let mid = env + 0.5 * dz * lapse;
        self.pressure *= (-9.81 * dz / (GAS * mid)).exp();
        let p = self.pressure;
        let warm = env + anomaly;
        let saturation = mixing_ratio(vapour(warm), p);
        let Some(mixed) = exchange else {
            self.total = saturation;
            return [0.; 2];
        };
        // Assume the surface relative humidity through the ambient layer.
        let e = vapour(env);
        let ambient = mixing_ratio(e * self.humidity, p);
        self.total += (ambient - self.total) * mixed;
        let density = p / (GAS * warm);
        let cloud = (self.total - saturation).max(0.);
        let loss = converted(cloud * density, dt) / density;
        self.total -= loss;
        // Evaporating water cools the mixture. Linearize the saturation
        // change from latent heat about the environment temperature.
        let gradient =
            (mixing_ratio(vapour(env + 0.05), p) - mixing_ratio(vapour(env - 0.05), p)) * 10.;
        let deficit = (mixing_ratio(e, p) - ambient) / (1. + 2.5e6 / 1005. * gradient);
        [(cloud - loss) * density, deficit * density]
    }
}

#[cfg(test)]
mod tests {
    use super::{GAS, KELVIN, SEA_LEVEL, Sounding, Supply, mixing_ratio, vapour};

    #[test]
    fn saturation_spans_water_and_ice() {
        for (celsius, pa) in [(25., 3169.9), (0., 611.2), (-40., 12.84)] {
            assert!((vapour(KELVIN + celsius) / pa - 1.).abs() < 0.001);
        }
        let mut last = 0.;
        for c in -160..=45 {
            let pressure = vapour(KELVIN + f64::from(c));
            assert!(pressure > last);
            last = pressure;
        }
    }

    fn air(dew_point: f64) -> Sounding {
        Sounding {
            temperature: 20.,
            dew_point,
            lapse_rate: 7.,
            cap: 10_000.,
            shear: [0.; 2],
        }
    }

    #[test]
    fn only_excess_condensate_falls_out_and_saturated_air_cannot_evaporate_more() {
        let t = KELVIN + 20.;
        let density = SEA_LEVEL / (GAS * t);
        for amount in [0.0005, 0.003] {
            let mut water = Supply::new(air(20.));
            water.total += amount / density;
            let [cloud, capacity] = water.rise(t, 0., 0., [0., 1000.], Some(0.));
            let expected = amount.min(0.001) + (amount - 0.001).max(0.) / std::f64::consts::E;
            assert!((cloud - expected).abs() < 1e-14);
            assert!(capacity.abs() < 1e-14);
            let held = (water.total - mixing_ratio(vapour(t), SEA_LEVEL)) * density;
            assert!((cloud - held).abs() < 1e-14);
        }
        let mut water = Supply::new(air(11.));
        let [cloud, capacity] = water.rise(t, 0., 0., [0., 10.], Some(1.));
        assert!(cloud.abs() < 1e-14 && capacity > 0.);
        let deficit = (mixing_ratio(vapour(t), SEA_LEVEL) - water.total) * density;
        assert!(capacity < deficit);
    }
}
