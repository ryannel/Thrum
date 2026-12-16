//! Project momentum onto the velocity field of the finite-depth modes.
//! The kinetic energy per unit density and plan area of each normalized
//! mode is D phi²/2, where D = k tanh(kh). The inclination and the
//! displaced water are accounted for separately by the free-surface step.
use super::{MODES, Mode, SurfaceTransfer, basis};

impl SurfaceTransfer {
    pub(super) fn inject(&self, next: &mut [[Mode; MODES]; MODES], extent: [f64; 2], h: f64) {
        let [a, b] = std::array::from_fn(|i| basis(self.position[i] / extent[i] + 0.5));
        self.project(next, extent[0] * extent[1], h, |i, j| {
            let [u, du] = a[i];
            let [v, dv] = b[j];
            [u * v, du * v / extent[0], dv * u / extent[1]]
        });
    }

    pub(super) fn project<const M: usize, const N: usize>(
        &self,
        next: &mut [[Mode; N]; M],
        area: f64,
        h: f64,
        shape: impl Fn(usize, usize) -> [f64; 3],
    ) {
        let volume = self.volume_m3 / area;
        let [vx, vz] = self.planar_mps;
        let y = self.immersion_m.min(h);
        let mut delta = [[0.; N]; M];
        let mut linear = 0.;
        let mut square = 0.;
        for (i, (row, impulse)) in next.iter_mut().zip(&mut delta).enumerate() {
            for (j, (mode, target)) in row.iter_mut().zip(impulse).enumerate() {
                let [value, dx, dz] = shape(i, j);
                let k = mode.k;
                if k == 0. {
                    continue;
                }
                let footprint = volume * (-0.5 * (k * self.radius_m).powi(2)).exp();
                mode.height += footprint * value;
                let d = k * (k * h).tanh();
                let along = vx * dx + vz * dz;
                // The vertical potential shape is cosh(k(h-y))/cosh(kh).
                // Use decaying exponentials to avoid overflow in deep tanks.
                let [planar, down] = if y == 0. {
                    [1., 1.]
                } else {
                    let top = (-k * y).exp();
                    let mirror = (-k * (2. * h - y)).exp();
                    let base = -(-2. * k * h).exp_m1();
                    [(top + mirror) / (2. - base), (top - mirror) / base]
                };
                let change = footprint * (planar * along / d - down * value * self.downward_mps);
                *target = change;
                linear += d * change * mode.potential;
                square += d * change * change;
            }
        }
        // A concentrated source, especially at first wetting, can ask
        // for more energy than enters. Keep the impulse direction and
        // solve the quadratic budget including the prior velocity.
        let budget = volume.abs() * (vx * vx + vz * vz + self.downward_mps.powi(2));
        let scale = if square + 2. * linear <= budget {
            1.
        } else {
            let root = linear.hypot((square * budget).sqrt());
            if linear >= 0. {
                budget / (root + linear)
            } else {
                (root - linear) / square
            }
        };
        for (row, impulse) in next.iter_mut().zip(delta) {
            for (mode, change) in row.iter_mut().zip(impulse) {
                mode.potential += scale * change;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Compartment, RectangularSlosh};

    #[test]
    fn directed_impulses_reverse_and_attenuate_without_exceeding_the_incoming_energy() {
        let shape = [3., 1.4];
        let tank = Compartment::new(4.2, 0.73, 2.1).unwrap();
        let launch = |speed, depth| {
            let mut field = RectangularSlosh::new(shape).unwrap();
            let pulse = SurfaceTransfer {
                planar_mps: [0., speed],
                volume_m3: 0.003,
                immersion_m: depth,
                radius_m: 0.1,
                ..SurfaceTransfer::default()
            };
            field.advance(1. / 60., &tank, &[pulse]).unwrap();
            field
        };
        let a = launch(2., 0.);
        let b = launch(-2., 0.);
        let immersed = launch(2., 0.43);
        let centre = |field: &RectangularSlosh| field.velocity::<17, 9>()[8][4][1];
        assert!(centre(&a) > centre(&immersed) && centre(&immersed) > 0.);
        assert!((centre(&a) + centre(&b)).abs() < 1e-12);
        let first = |field: &RectangularSlosh| field.first_moment_m4()[1];
        assert!(first(&a) > 0. && (first(&a) + first(&b)).abs() < 1e-12);
        let mut m = a.modes;
        let h = 0.0001;
        let twice_energy = |m: &[[Mode; MODES]; MODES]| {
            m.iter()
                .flatten()
                .map(|w| w.k * (w.k * h).tanh() * w.potential.powi(2))
                .sum::<f64>()
                * shape[0]
                * shape[1]
        };
        for speed in [3., 3., 1., -0.1, 0., -2.] {
            let p = SurfaceTransfer {
                planar_mps: [speed, 0.],
                volume_m3: 0.001,
                ..SurfaceTransfer::default()
            };
            let initial = twice_energy(&m);
            p.inject(&mut m, shape, h);
            assert!(twice_energy(&m) <= initial + p.volume_m3 * speed * speed + 1e-12);
            assert_eq!(m[0][0].height, 0.);
        }
    }
}
