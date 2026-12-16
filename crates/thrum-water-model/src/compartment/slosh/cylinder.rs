//! Free-surface motion of a vertical cylinder. Separate circular harmonics
//! and radial modes so each draw takes a short series per radius and angle.
mod radial;

use super::{Compartment, Mode, Step, SurfaceTransfer, WaterError, norm};
use radial::Radial;
use std::f64::consts::{PI, TAU};

const ORDERS: usize = 7;
const RADII: usize = 3;
const BANDS: usize = ORDERS * RADII;

/// Normal modes of a fixed upright cylinder. R counts radii including
/// the centre and rim. S counts sectors. Preparation allocates the shape
/// tables once. The compartment alone supplies the changing mean depth.
#[derive(Clone, Debug)]
pub struct CylindricalSlosh<const R: usize, const S: usize> {
    radius: f64,
    bands: [Radial; BANDS],
    modes: [[Mode; 2]; BANDS],
    rings: [[[f64; 3]; BANDS]; R],
    sectors: [[[f64; 2]; ORDERS]; S],
}

fn angular(angle: f64) -> [[f64; 2]; ORDERS] {
    std::array::from_fn(|i| {
        let (s, c) = (angle * i as f64).sin_cos();
        [c, s]
    })
}

impl<const R: usize, const S: usize> CylindricalSlosh<R, S> {
    /// Prepare a tank of the given radius in metres.
    /// # Errors
    /// Requires a positive representable radius, eight radii and thirteen sectors or more.
    pub fn new(radius: f64) -> Result<Self, WaterError> {
        if R < 8 || S < 2 * ORDERS - 1 || radius <= 0. || !(radius.powi(2) * PI).is_normal() {
            return Err(WaterError::new("slosh", "invalid cylinder"));
        }
        let mut bands = Radial::all(radius);
        let modes = bands.map(|b| {
            [Mode {
                k: b.k,
                ..Mode::default()
            }; 2]
        });
        let mut rings: [_; R] =
            std::array::from_fn(|i| bands.map(|b| b.at(radius * i as f64 / (R - 1) as f64)));
        // Lump one third of every triangle onto each of its nodes.
        // Non-axisymmetric terms sum to zero over the sector ring.
        // Correct only the radial discretization error in the readout.
        for (m, band) in bands.iter_mut().take(RADII).enumerate() {
            let mean = rings
                .iter()
                .enumerate()
                .map(|(i, row)| {
                    let w = if i == 0 {
                        1
                    } else if i == R - 1 {
                        3 * i - 1
                    } else {
                        6 * i
                    };
                    row[m][0] * w as f64
                })
                .sum::<f64>()
                / (3. * ((R - 1) as f64).powi(2));
            for row in &mut rings {
                row[m][0] -= mean;
            }
            band.peak += mean.abs();
        }
        let sectors = std::array::from_fn(|j| angular(TAU * j as f64 / S as f64));
        Ok(Self {
            radius,
            bands,
            modes,
            rings,
            sectors,
        })
    }

    /// Advance the free oscillations and apply the accepted transfers.
    /// # Errors
    /// Rejects inconsistent area, an invalid transfer or a nonpositive time step.
    pub fn advance(
        &mut self,
        seconds: f64,
        liquid: &Compartment,
        pulses: &[SurfaceTransfer],
    ) -> Result<(), WaterError> {
        if !seconds.is_finite()
            || seconds <= 0.
            || (PI * self.radius * self.radius - liquid.area).abs() > 1e-10 * liquid.area
            || pulses
                .iter()
                .any(|p| !p.valid() || p.position[0].hypot(p.position[1]) > self.radius)
        {
            return Err(WaterError::new(
                "slosh",
                "invalid round tank, step or transfer",
            ));
        }
        let mut next = self.modes;
        let mut through = 0.;
        for p in pulses {
            if p.volume_m3 == 0. {
                continue;
            }
            through += p.volume_m3.abs();
            if liquid.volume <= 0. || liquid.volume >= liquid.capacity {
                continue;
            }
            let [x, z] = p.position;
            let angle = angular(z.atan2(x));
            let [c, s] = angle[1];
            let r = x.hypot(z);
            let radial = self.bands.map(|b| b.at(r));
            p.project(&mut next, liquid.area, liquid.depth_m(), |i, j| {
                let [h, dr, turn] = radial[i];
                let axis = angle[i / RADII];
                let a = axis[j];
                let da = if j == 0 { -axis[1] } else { axis[0] };
                [
                    h * a,
                    c * dr * a - s * turn * da,
                    s * dr * a + c * turn * da,
                ]
            });
        }
        Step::new(seconds, liquid, through, 2. / self.radius).evolve(
            &self.modes,
            &mut next,
            |i, _| (0., self.bands[i].peak),
        )?;
        self.modes = next;
        Ok(())
    }

    /// Grid of x slope, height offset and z slope. Sector zero is
    /// positive x. The triangulated disc has exactly zero mean offset.
    #[must_use]
    pub fn field(&self, alpha: f64) -> [[[f64; 3]; S]; R] {
        let t = alpha.clamp(0., 1.);
        self.grid(|m| (m.height - m.last).mul_add(t, m.last))
    }

    /// Horizontal velocity in m/s at the nodes of [Self::field]. The
    /// resolved velocity potential has zero normal derivative at the rim.
    #[must_use]
    pub fn velocity(&self) -> [[[f64; 2]; S]; R] {
        self.grid(|m| m.potential)
            .map(|row| row.map(|[u, _, w]| [u, w]))
    }

    fn grid(&self, coefficient: impl Fn(Mode) -> f64) -> [[[f64; 3]; S]; R] {
        let amplitudes = self.modes.map(|pair| pair.map(&coefficient));
        std::array::from_fn(|i| {
            let mut lines = [[[0.; 3]; 2]; ORDERS];
            for (b, [h, dr, turn]) in self.rings[i].into_iter().enumerate() {
                for (line, u) in lines[b / RADII].iter_mut().zip(amplitudes[b]) {
                    line[0] += h * u;
                    line[1] += dr * u;
                    line[2] += turn * u;
                }
            }
            std::array::from_fn(|j| {
                let mut h = 0.;
                let mut radial = 0.;
                let mut tangent = 0.;
                for ([a, b], [c, s]) in lines.into_iter().zip(self.sectors[j]) {
                    h += c * a[0] + s * b[0];
                    radial += c * a[1] + s * b[1];
                    tangent += c * b[2] - s * a[2];
                }
                let [c, s] = self.sectors[j][1];
                [c * radial - s * tangent, h, s * radial + c * tangent]
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn off_axis_inflow_preserves_the_disc_volume_and_reflects_at_the_staves() {
        let r = 0.33;
        let area = PI * r * r;
        let mut tank = CylindricalSlosh::<13, 56>::new(r).unwrap();
        let liquid = Compartment::new(area, 0.88, area * 0.23).unwrap();
        let mut p = SurfaceTransfer {
            position: [-0.15, 0.],
            volume_m3: 0.0016,
            downward_mps: 7.7,
            radius_m: 0.034,
            ..SurfaceTransfer::default()
        };
        let mut peak: f64 = 0.;
        let mut reversal = false;
        for i in 0..80 {
            let pulses = if i == 0 {
                std::slice::from_ref(&p)
            } else {
                &[]
            };
            tank.advance(1. / 60., &liquid, pulses).unwrap();
            let f = tank.field(0.35);
            let velocities = tank.velocity();
            let mut sum = 0.;
            for (k, row) in f.iter().enumerate() {
                let w = match k {
                    0 => 1,
                    12 => 35,
                    _ => 6 * k,
                };
                for (j, &[dx, h, dz]) in row.iter().enumerate() {
                    peak = peak.max(h.abs());
                    sum += w as f64 * h;
                    if k == 12 {
                        let (s, c) = (j as f64 * TAU / 56.).sin_cos();
                        assert!((c * dx + s * dz).abs() < 1e-8);
                        let [u, w] = velocities[k][j];
                        assert!((c * u + s * w).abs() < 1e-8);
                    } else if k == 0 {
                        assert!((dx - f[0][0][0]).abs() < 1e-10 && (dz - f[0][0][2]).abs() < 1e-10);
                    }
                }
            }
            assert!(sum.abs() < 1e-8);
            if i == 0 {
                assert!(
                    velocities
                        .iter()
                        .flatten()
                        .any(|[u, w]| u.hypot(*w) > 0.001)
                );
            }
            reversal |= f[6][0][1].signum() != f[6][28][1].signum();
        }
        assert!(reversal && peak > 0.001 && peak < 0.23);
        let before = tank.field(1.);
        p.position = [0.35, 0.];
        assert!(tank.advance(1. / 60., &liquid, &[p]).is_err());
        assert_eq!(before, tank.field(1.));
    }
}
