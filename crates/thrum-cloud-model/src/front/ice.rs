//! Continuous ice detrainment at a stable cap.
use super::Parcel;

/// The axis and change in area of a single anvil. The centre of the
/// supplied parcel is halfway along the axis. The radii bound the widest
/// cross section. Age zero is the youngest surviving ice in this plume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IceSpread {
    /// Local X/Z displacement from youngest to oldest, metres.
    pub travel: [f64; 2],
    /// Youngest horizontal area divided by the oldest, in (0,1].
    pub area_ratio: f64,
    /// Fraction lost from the concentration along the axis, in [0,1].
    pub dilution: f64,
}

impl IceSpread {
    /// The area grows linearly between the release and the oldest ice.
    /// Find the age with the smallest normalised horizontal distance.
    /// For D = (C - 2Bt + At²)/(s + gt), the derivative has the sign
    /// of At(2s+gt) - (2Bs+gC). Use the conjugate of the positive root
    /// and clamp its right side before solving for the finite interval.
    pub(super) fn profile(self, parcel: &Parcel, point: [f64; 3]) -> f64 {
        let [rx, ry, rz] = parcel.radii;
        let [cx, cy, cz] = parcel.centre;
        let y = (point[1] - cy) / ry;
        if y.abs() >= 1.0 {
            return 0.0;
        }
        let u = self.travel[0] / rx;
        let v = self.travel[1] / rz;
        let x = (point[0] - cx) / rx + 0.5 * u;
        let z = (point[2] - cz) / rz + 0.5 * v;
        let s = self.area_ratio;
        let g = 1.0 - s;
        let a = u * u + v * v;
        let b = x * u + z * v;
        let c = x * x + z * z;
        let t = if a > 1e-12 {
            let k = ((2.0 * b * s + g * c) / a).clamp(0.0, 1.0 + s);
            k / (s + (s * s + g * k).sqrt())
        } else {
            1.0
        };
        let d2 = ((x - t * u).powi(2) + (z - t * v).powi(2)) / (s + g * t);
        (1.0 - y * y - d2).max(0.0) * (1.0 - self.dilution * t)
    }
}

#[cfg(test)]
mod tests {
    use super::{IceSpread, Parcel};
    use crate::Condensate;

    #[test]
    fn the_analytic_anvil_matches_a_search_over_release_age() {
        let parcel = Parcel {
            phase: Condensate::Ice,
            centre: [0.0, 1000.0, 0.0],
            radii: [3.0, 1.0, 2.0],
            floor: 0.0,
            descent: [0.0; 3],
            incline: [0.0; 2],
            spread: None,
            concentration: 1.0,
        };
        // Include no wind, a long oblique plume and a sheet already
        // at its maximum width. Search the convex distance numerically,
        // without using the derivative or packed shader expression.
        for travel in [[0.0, 0.0], [3.0, -12.0], [-60.0, 36.0], [0.001, 0.0]] {
            for area_ratio in [0.038, 0.62, 1.0] {
                let ice = IceSpread {
                    travel,
                    area_ratio,
                    dilution: 0.0,
                };
                for i in -1..=13 {
                    for j in -5..=5 {
                        let shift = f64::from(i) / 12.0 - 0.5;
                        let x = travel[0] * shift + 0.53 * f64::from(j);
                        let z = travel[1] * shift - 0.19 * f64::from(j);
                        let d = |t: f64| {
                            let u = (x - travel[0] * (t - 0.5)) / 3.0;
                            let v = (z - travel[1] * (t - 0.5)) / 2.0;
                            (u * u + v * v) / ((1.0 - t) * area_ratio + t)
                        };
                        let (mut lo, mut hi) = (0.0, 1.0);
                        for _ in 0..76 {
                            let dt = (hi - lo) / 3.0;
                            if d(lo + dt) < d(hi - dt) {
                                hi -= dt;
                            } else {
                                lo += dt;
                            }
                        }
                        let expected = (1.0 - 0.25_f64.powi(2) - d(f64::midpoint(lo, hi))).max(0.0);
                        let got = ice.profile(&parcel, [x, 1000.25, z]);
                        assert!(
                            (got - expected).abs() < 1e-8,
                            "{ice:?} {x} {z} {expected} {got}"
                        );
                    }
                }
            }
        }
    }
}
