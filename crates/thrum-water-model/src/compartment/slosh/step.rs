//! Common normal modes, in the coordinates of the container.
use super::{Compartment, GRAVITY, Mode, SurfaceTransfer, WaterError};

impl SurfaceTransfer {
    pub(super) fn valid(&self) -> bool {
        self.volume_m3.is_finite()
            && self.downward_mps.is_finite()
            && self
                .position
                .into_iter()
                .chain(self.planar_mps)
                .all(f64::is_finite)
            && [self.radius_m, self.immersion_m]
                .into_iter()
                .all(|v| v.is_finite() && v >= 0.)
    }
}

pub(super) struct Step {
    depth: f64,
    limit: f64,
    seconds: f64,
    wetted_per_volume: f64,
    exchanged: f64,
}

impl Step {
    pub(super) fn new(
        seconds: f64,
        liquid: &Compartment,
        through: f64,
        perimeter_per_area: f64,
    ) -> Self {
        let h = liquid.depth_m();
        Self {
            depth: h,
            seconds,
            limit: h.min((liquid.capacity - liquid.volume) / liquid.area),
            wetted_per_volume: if h > 0. {
                1. / h + perimeter_per_area
            } else {
                0.
            },
            exchanged: if h > 0. { through / liquid.volume } else { 0. },
        }
    }

    pub(super) fn evolve<const M: usize, const N: usize>(
        &self,
        previous: &[[Mode; N]; M],
        next: &mut [[Mode; N]; M],
        shape: impl Fn(usize, usize) -> (f64, f64),
    ) -> Result<(), WaterError> {
        let mut bound = 0.;
        for (i, row) in next.iter_mut().enumerate() {
            for (j, mode) in row.iter_mut().enumerate() {
                mode.last = previous[i][j].height;
                if self.limit <= 0. || mode.k == 0. {
                    mode.height = 0.;
                    mode.potential = 0.;
                    continue;
                }
                // Rotate surface height and velocity potential exactly at the
                // new depth. Linear wall losses act on the two together.
                let d = mode.k * (mode.k * self.depth).tanh();
                let omega = (GRAVITY * d).sqrt();
                let (s, c) = (omega * self.seconds).sin_cos();
                let sinc = s / omega;
                let (equilibrium, peak) = shape(i, j);
                let [eta, phi] = [mode.height - equilibrium, mode.potential];
                let loss = (2e-6 * omega).sqrt() * self.wetted_per_volume + 2e-6 * mode.k * mode.k;
                let decay = (-self.seconds * loss - self.exchanged).exp();
                mode.height = equilibrium + (c * eta + d * sinc * phi) * decay;
                mode.potential = (c * phi - GRAVITY * sinc * eta) * decay;
                if !mode.potential.is_finite() || !mode.height.is_finite() {
                    return Err(WaterError::new("slosh", "unrepresentable surface transfer"));
                }
                bound += mode.height.abs() * peak;
            }
        }
        // Limit the whole perturbation and keep the volume mode untouched.
        if bound > self.limit {
            let ratio = self.limit / bound;
            for mode in next.iter_mut().flatten() {
                mode.height *= ratio;
                mode.potential *= ratio;
            }
        }
        Ok(())
    }
}
