//! Reversible water uptake in unsaturated air. Condensate already has
//! its own mass and extinction in the weather field.
use super::{Sounding, moisture};
use crate::Error;

impl Sounding {
    /// Wet radius divided by dry radius for a representative particle in
    /// the inflow. Loading, spectrum and the choice to grow particles are
    /// the caller's. Local mist does not change the whole air column.
    ///
    /// # Errors
    /// Rejects invalid soundings, dry radii outside 10 nm to 1 µm and
    /// hygroscopicity κ outside zero (insoluble) to 1.4 (salt).
    pub fn aerosol_growth(self, radius_m: f64, kappa: f64) -> Result<f64, Error> {
        if !self.valid() || !(1e-8..=1e-6).contains(&radius_m) || !(0.0..=1.4).contains(&kappa) {
            return Err(Error::Invalid);
        }
        if kappa == 0.0 {
            return Ok(1.0);
        }

        // κ-Köhler equilibrium (Petters and Kreidenweis, 2007, eq. 6)
        // in radii. Use the same saturation curve as the parcel.
        let t = self.temperature + moisture::KELVIN;
        let rh = moisture::vapour(self.dew_point + moisture::KELVIN) / moisture::vapour(t);
        let kelvin = 2.0 * 0.072 * 0.018_015_28 / (8.314_462_6 * t * 1000.0 * radius_m);
        // Keep curvature near saturation. Omitting it makes the radius
        // diverge. At the upper bound κ/(g³−1) <= kelvin/g, so equilibrium
        // vapour pressure is at least saturation. Find the lower root.
        let mut low = 1.0;
        let mut high = 1.0 + (kappa / kelvin).sqrt();
        for _ in 0..28 {
            let g = f64::midpoint(low, high);
            let liquid = g * g * g - 1.0;
            let saturation = liquid / (liquid + kappa) * (kelvin / g).exp();
            if saturation < rh {
                low = g;
            } else {
                high = g;
            }
        }
        Ok(f64::midpoint(low, high))
    }
}

#[cfg(test)]
mod tests {
    use super::{Error, Sounding};

    #[test]
    fn growth_is_bounded_at_saturation_and_changes_with_the_inflow() {
        let air = |dew_point| Sounding {
            temperature: 3.,
            dew_point,
            lapse_rate: 6.,
            cap: 1000.,
            shear: [0.; 2],
        };
        for (r, k) in [(0., 0.3), (2e-6, 0.3), (1e-7, -0.01), (1e-7, f64::NAN)] {
            assert_eq!(air(3.).aerosol_growth(r, k), Err(Error::Invalid));
        }
        assert_eq!(air(3.).aerosol_growth(1e-7, 0.), Ok(1.));
        assert_eq!(air(4.).aerosol_growth(1e-7, 0.3), Err(Error::Invalid));
        let mut previous = 1.;
        for (dew, reference) in [(2.88, 2.93), (3., 5.17)] {
            let ratio = air(dew).aerosol_growth(1e-7, 0.3).unwrap();
            assert!(ratio > previous && (ratio - reference).abs() < 0.01);
            previous = ratio;
        }
        for r in [1e-8, 1e-7, 1e-6] {
            for k in [0.01, 0.3, 1.4] {
                let mut last = 1.;
                for dew in -60..=3 {
                    let g = air(f64::from(dew)).aerosol_growth(r, k).unwrap();
                    assert!(g >= last && g < 40.);
                    last = g;
                }
            }
        }
    }
}
