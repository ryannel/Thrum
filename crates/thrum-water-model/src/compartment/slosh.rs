//! Small-amplitude gravity waves in a rectangular tank near upright.
//! The existing compartment owns all volume. Only nonconstant modes are
//! evolved here, so adding a pulse cannot deposit a second copy of it.
use super::{Compartment, GRAVITY, WaterError};
use std::f64::consts::PI;

// Resolve both dimensions. The zero mode belongs to the inventory.
const MODES: usize = 6;

/// One accepted transfer. Position is relative to the centre of the plan.
#[derive(Clone, Copy, Debug, Default)]
pub struct SurfaceTransfer {
    /// Local x,z in metres.
    pub position: [f64; 2],
    /// Inward volume in m³. Negative means draining.
    pub volume_m3: f64,
    /// Downward velocity on arrival, in m/s.
    pub downward_mps: f64,
    /// Standard deviation of the initial footprint, in metres.
    pub radius_m: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Mode {
    k: f64,
    last: f64,
    height: f64,
    potential: f64,
}

/// Free-surface motion of a rectangular compartment under gravity. The
/// walls and floor are rigid. The solve and grid evaluation allocate nothing.
#[derive(Clone, Debug)]
pub struct RectangularSlosh {
    extent: [f64; 2],
    modes: [[Mode; MODES]; MODES],
}

impl RectangularSlosh {
    /// Create a resting surface spanning the given x and z lengths, in m.
    /// # Errors
    /// The domain must have a finite positive area and wave numbers.
    pub fn new(extent: [f64; 2]) -> Result<Self, WaterError> {
        let [x, z] = extent;
        if !(x * z).is_normal()
            || extent
                .iter()
                .any(|e| *e <= 0.0 || !(PI * MODES as f64 / e).is_normal())
        {
            return Err(WaterError::new("slosh", "invalid tank dimensions"));
        }
        let modes = std::array::from_fn(|m| {
            std::array::from_fn(|n| {
                let k = (m as f64 * PI / x).hypot(n as f64 * PI / z);
                Mode {
                    k,
                    ..Mode::default()
                }
            })
        });
        Ok(Self { extent, modes })
    }
    /// Advance one fixed step using the new mean depth and transfers accepted
    /// on that step. Lateral momentum, appurtenances and air are unresolved.
    /// # Errors
    /// Reject mismatched geometry, invalid time or unrepresentable pulses
    /// without changing the state.
    pub fn advance(
        &mut self,
        seconds: f64,
        liquid: &Compartment,
        pulses: &[SurfaceTransfer],
    ) -> Result<(), WaterError> {
        self.advance_inclined(seconds, liquid, pulses, [0.0; 2])
    }

    /// As [Self::advance], with the instantaneous small-angle rise of
    /// the tank floor along its local x,z axes in metres per metre.
    /// Gravity now restores towards a horizontal surface in world space.
    /// # Errors
    /// Returns an error for nonfinite slope or invalid step inputs.
    pub fn advance_inclined(
        &mut self,
        seconds: f64,
        liquid: &Compartment,
        pulses: &[SurfaceTransfer],
        slope: [f64; 2],
    ) -> Result<(), WaterError> {
        let [x, z] = self.extent;
        if !slope.into_iter().all(f64::is_finite)
            || !seconds.is_finite()
            || seconds <= 0.0
            || (x * z - liquid.area).abs() > 1e-10 * liquid.area
            || pulses.iter().any(|p| {
                !p.volume_m3.is_finite()
                    || !p.downward_mps.is_finite()
                    || !p.radius_m.is_finite()
                    || p.radius_m < 0.0
                    || p.position
                        .iter()
                        .zip(self.extent)
                        .any(|(v, e)| !v.is_finite() || v.abs() > 0.5 * e)
            })
        {
            return Err(WaterError::new(
                "slosh",
                "invalid tank, interval or transfer",
            ));
        }
        let h = liquid.depth_m();
        let limit = h.min((liquid.capacity - liquid.volume) / liquid.area);
        let mut next = self.modes;
        let mut through = 0.0;
        for pulse in pulses {
            if pulse.volume_m3 == 0.0 {
                continue;
            }
            through += pulse.volume_m3.abs();
            // The product cosine basis satisfies no normal flow at all
            // four walls. The footprint is a reflected Gaussian.
            let [a, b] = std::array::from_fn(|i| basis(pulse.position[i] / self.extent[i] + 0.5));
            let displacement = pulse.volume_m3 / liquid.area;
            for (row, [u, _]) in next.iter_mut().zip(a) {
                for (mode, [v, _]) in row.iter_mut().zip(b) {
                    if mode.k == 0.0 {
                        continue;
                    }
                    let dv =
                        displacement * u * v * (-0.5 * (mode.k * pulse.radius_m).powi(2)).exp();
                    mode.height += dv;
                    mode.potential -= dv * pulse.downward_mps;
                }
            }
        }
        let mut bound = 0.0;
        for (i, (mode, old)) in next
            .iter_mut()
            .flatten()
            .zip(self.modes.iter().flatten())
            .enumerate()
            .skip(1)
        {
            mode.last = old.height;
            if limit <= 0.0 {
                mode.height = 0.0;
                mode.potential = 0.0;
                continue;
            }
            // Exact rotation of (surface height, surface potential) with
            // frozen depth. The potential is minus the pressure impulse
            // divided by density. Its derivative is -g times elevation.
            let d = mode.k * (mode.k * h).tanh();
            let omega = (GRAVITY * d).sqrt();
            let (s, c) = (omega * seconds).sin_cos();
            let sinc = s / omega;
            let equilibrium = -arm(i, self.extent)
                .into_iter()
                .zip(slope)
                .map(|(r, rise)| r * rise)
                .sum::<f64>();
            let [eta, phi] = [mode.height - equilibrium, mode.potential];
            let wetted_per_volume = 1.0 / h + 2.0 / x + 2.0 / z;
            let loss = (2e-6 * omega).sqrt() * wetted_per_volume + 2e-6 * mode.k * mode.k;
            let decay = (-seconds * loss - through / liquid.volume).exp();
            mode.height = equilibrium + (c * eta + d * sinc * phi) * decay;
            mode.potential = (c * phi - GRAVITY * sinc * eta) * decay;
            if !mode.potential.is_finite() || !mode.height.is_finite() {
                return Err(WaterError::new("slosh", "unrepresentable surface transfer"));
            }
            bound += mode.height.abs() * norm(i / MODES) * norm(i % MODES);
        }
        // Limit the whole perturbation, never individual crests or troughs.
        // This preserves zero mean even at the last wet tick.
        if bound > limit {
            let ratio = limit / bound;
            for mode in next.iter_mut().flatten() {
                mode.height *= ratio;
                mode.potential *= ratio;
            }
        }
        self.modes = next;
        Ok(())
    }
    /// First moments of the liquid volume about the centre, ∫(x,z) dV,
    /// in m⁴. Multiplying by density gives the off-centre mass moments.
    /// This includes the free surface response to inclination. A separate
    /// free surface correction would count it twice.
    #[must_use]
    pub fn first_moment_m4(&self) -> [f64; 2] {
        let area = self.extent[0] * self.extent[1];
        let mut moment = [0.0; 2];
        for (i, mode) in self.modes.iter().flatten().enumerate() {
            let r = arm(i, self.extent);
            for j in 0..2 {
                moment[j] += area * r[j] * mode.height;
            }
        }
        moment
    }

    /// Height above the inventory mean at one local x,z point, in metres.
    /// Returns no elevation beyond the tank.
    #[must_use]
    pub fn elevation_m(&self, point: [f64; 2]) -> Option<f64> {
        let [x, z] = std::array::from_fn(|i| point[i] / self.extent[i] + 0.5);
        if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&z) {
            return None;
        }
        let mut eta = 0.0;
        let z_basis = basis(z);
        for ([a, _], modes) in basis(x).into_iter().zip(&self.modes) {
            for ([b, _], mode) in z_basis.into_iter().zip(modes) {
                eta += a * b * mode.height;
            }
        }
        Some(eta)
    }

    /// Evaluate [x slope, height offset in m, z slope] at the vertices
    /// of an equally spaced x,z grid including its four walls. Alpha
    /// interpolates the last two steps. The mesh remains volume neutral.
    /// # Panics
    /// Each axis needs enough intervals to represent the shortest mode.
    pub fn field<const X: usize, const Z: usize>(&self, alpha: f64) -> [[[f64; 3]; Z]; X] {
        let t = alpha.clamp(0.0, 1.0);
        self.grid(|mode| (mode.height - mode.last).mul_add(t, mode.last))
    }

    /// Horizontal velocity in m/s at the same nodes as [Self::field].
    /// The gradient of the velocity potential has zero normal component
    /// at the tank walls. This includes only the resolved slosh modes.
    /// # Panics
    /// Each axis needs enough intervals to represent the shortest mode.
    pub fn velocity<const X: usize, const Z: usize>(&self) -> [[[f64; 2]; Z]; X] {
        self.grid::<X, Z>(|mode| mode.potential)
            .map(|row| row.map(|[u, _, w]| [u, w]))
    }

    fn grid<const X: usize, const Z: usize>(
        &self,
        coefficient: impl Fn(&Mode) -> f64,
    ) -> [[[f64; 3]; Z]; X] {
        assert!(X >= MODES && Z >= MODES);
        let z_basis: [_; Z] = std::array::from_fn(|j| basis(j as f64 / (Z - 1) as f64));
        std::array::from_fn(|i| {
            let x_basis = basis(i as f64 / (X - 1) as f64);
            let mut rows = [[0.0; 2]; MODES];
            for ([w, d], modes) in x_basis.into_iter().zip(&self.modes) {
                for (line, mode) in rows.iter_mut().zip(modes) {
                    let h = coefficient(mode);
                    line[0] += h * w;
                    line[1] += h * d;
                }
            }
            std::array::from_fn(|j| {
                let mut out = [0.0; 3];
                for ([h, sx], [w, d]) in rows.into_iter().zip(z_basis[j]) {
                    out[0] += sx * w;
                    out[1] += h * w;
                    out[2] += h * d;
                }
                out[0] /= self.extent[0];
                out[2] /= self.extent[1];
                out
            })
        })
    }
}

// Integral of position times one normalized basis function, divided
// by plan area. Only odd axial modes have a nonzero first moment.
fn arm(i: usize, extent: [f64; 2]) -> [f64; 2] {
    let coordinate = |n: usize, side: f64| {
        if n.is_multiple_of(2) {
            0.0
        } else {
            -2.0 * norm(n) * side / (n as f64 * PI).powi(2)
        }
    };
    match (i / MODES, i % MODES) {
        (m, 0) => [coordinate(m, extent[0]), 0.0],
        (0, n) => [0.0, coordinate(n, extent[1])],
        _ => [0.0; 2],
    }
}

fn norm(m: usize) -> f64 {
    if m == 0 {
        1.0
    } else {
        std::f64::consts::SQRT_2
    }
}

fn basis(x: f64) -> [[f64; 2]; MODES] {
    std::array::from_fn(|m| {
        let k = m as f64 * PI;
        let (s, c) = (k * x).sin_cos();
        [c * norm(m), -s * norm(m) * k]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn front_reaches_the_opposite_wall_after_half_a_period() {
        let mut waves = RectangularSlosh::new([2.0, 1.0]).expect("valid tank");
        let liquid = Compartment::new(2.0, 1.0, 0.8).expect("valid tank");
        let k = PI / 2.0;
        let period = 2.0 * PI / (GRAVITY * k * (k * 0.4).tanh()).sqrt();
        waves.modes[1][0].height = 0.01;
        waves
            .advance(period / 2.0, &liquid, &[])
            .expect("valid tank");
        let field = waves.field::<17, 9>(1.0);
        assert!(field[0][0][1] < -0.013 && field[16][8][1] > 0.013);
        assert!(waves.modes[1][0].potential.abs() < 1e-10);
        assert!(waves.field::<17, 9>(0.5)[0][0][1].abs() < 0.0005);
        waves
            .advance(period / 4.0, &liquid, &[])
            .expect("valid tank");
        let flow = waves.velocity::<17, 9>();
        for row in flow {
            assert!(row.iter().all(|v| v[1].abs() < 1e-12));
        }
        // Include the boundary-layer and bulk viscous losses during
        // the three quarters of a period since release.
        let omega = 2.0 * PI / period;
        let rate = (2e-6 * omega).sqrt() * (1.0 / 0.4 + 1.0 + 2.0) + 2e-6 * k * k;
        let max_speed = GRAVITY * 0.01 * k * norm(1) / omega * (-0.75 * period * rate).exp();
        assert!(flow[0][2][0].abs() < 1e-12 && flow[16][5][0].abs() < 1e-12);
        assert!((flow[8][1][0] + max_speed).abs() < 1e-12 * max_speed);
    }
    #[test]
    fn pulses_keep_walls_closed_and_displace_no_mean_volume() {
        let mut waves = RectangularSlosh::new([3.0, 1.4]).expect("valid tank");
        let liquid = Compartment::new(4.2, 0.73, 2.99).expect("valid tank");
        let pulse = SurfaceTransfer {
            position: [0.5, -0.6],
            volume_m3: 0.06,
            downward_mps: 1.9,
            radius_m: 0.12,
        };
        for i in 0..40 {
            waves
                .advance(
                    1.0 / 60.0,
                    &liquid,
                    if i == 0 {
                        std::slice::from_ref(&pulse)
                    } else {
                        &[]
                    },
                )
                .expect("valid tank");
            let mut sum = 0.0;
            let mut peak = 0.0_f64;
            for (ix, row) in waves.field::<25, 13>(1.0).into_iter().enumerate() {
                for (iz, [sx, h, sz]) in row.into_iter().enumerate() {
                    let mut weight = 1.0;
                    if ix == 0 || ix == 24 {
                        weight *= 0.5;
                        assert!(sx.abs() < 1e-12);
                    }
                    if iz == 0 || iz == 12 {
                        weight *= 0.5;
                        assert!(sz.abs() < 1e-12);
                    }
                    sum += weight * h;
                    peak = peak.max(h.abs());
                }
            }
            assert!(sum.abs() < 1e-10 && peak > 0.00001 && peak + liquid.depth_m() <= 0.73);
        }
        let before = waves.field::<7, 7>(1.0);
        let bad = SurfaceTransfer {
            radius_m: -1.0,
            ..pulse
        };
        assert!(waves.advance(0.02, &liquid, &[bad]).is_err());
        assert_eq!(before, waves.field::<7, 7>(1.0));
    }

    #[test]
    fn stationary_inclination_yields_the_rectangular_free_surface_moment() {
        let lengths = [3.0, 1.4];
        let area = lengths[0] * lengths[1];
        let mut waves = RectangularSlosh::new(lengths).expect("hold");
        let liquid = Compartment::new(area, 0.73, area * 0.25).expect("partly flooded");
        let slope = [0.018, -0.037];
        // Period-average the free oscillations after tilting a resting tank.
        let mut sum = [0.0; 2];
        let n = 12_000;
        for _ in 0..n {
            waves
                .advance_inclined(1.0 / 60.0, &liquid, &[], slope)
                .expect("roll");
            for (s, m) in sum.iter_mut().zip(waves.first_moment_m4()) {
                *s += m;
            }
        }
        for i in 0..2 {
            let target = -slope[i] * area * lengths[i].powi(2) / 12.0;
            assert!((sum[i] / f64::from(n) - target).abs() < 0.004 * target.abs());
        }
        let f = waves.field::<17, 17>(1.);
        for (i, j) in [(0, 0), (8, 8), (3, 4), (16, 16)] {
            let at = [
                (i as f64 / 16.0 - 0.5) * lengths[0],
                (j as f64 / 16.0 - 0.5) * lengths[1],
            ];
            let eta = waves.elevation_m(at).expect("interior");
            assert!((eta - f[i][j][1]).abs() < 1e-12);
        }
        let before = waves.first_moment_m4();
        assert!(
            waves
                .advance_inclined(0.01, &liquid, &[], [0.0, f64::NAN])
                .is_err()
        );
        assert_eq!(
            before.map(f64::to_bits),
            waves.first_moment_m4().map(f64::to_bits)
        );
    }
}
