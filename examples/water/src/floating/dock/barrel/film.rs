//! A surface film on the same rings as the free surface. Its only
//! inventory is projected bubble area. Transport has no volume feedback.
use super::super::{
    BARREL_RADIUS,
    froth::{LIFETIME_S, YIELD_M2_PER_J},
};
use std::f64::consts::TAU;
use thrum_water_model::{CylindricalSlosh, SurfaceTransfer, WATER_DENSITY};
const DR: f64 = BARREL_RADIUS / 12.;
const STEP: f64 = TAU / 56.;
type Grid = [[f64; 56]; 13];
type Velocity = [[[f64; 2]; 56]; 13];
pub(in crate::floating) struct Film {
    old: Grid,
    area: Grid,
    axes: [[f64; 2]; 56],
    weights: [f64; 13],
    active: bool,
}
impl Film {
    pub(super) fn new() -> Self {
        Self {
            old: [[0.; 56]; 13],
            area: [[0.; 56]; 13],
            active: false,
            axes: std::array::from_fn(|j| {
                let (s, c) = (j as f64 * STEP).sin_cos();
                [c, s]
            }),
            // Each node owns a third of each incident triangle. Store
            // the central node as 56 equal shares, one per sector.
            weights: std::array::from_fn(|i| {
                DR * DR * STEP.sin() / 6.
                    * match i {
                        0 => 1.,
                        12 => 35.,
                        _ => 6. * i as f64,
                    }
            }),
        }
    }

    pub(super) fn advance(
        &mut self,
        dt: f64,
        depth: f64,
        waves: &CylindricalSlosh<13, 56>,
        pulse: SurfaceTransfer,
        share: f64,
    ) {
        self.old = self.area;
        self.area = [[0.; 56]; 13];
        if depth <= 0. {
            self.active = false;
            return;
        }
        if self.active {
            self.carry(&waves.velocity(), (-dt / LIFETIME_S).exp(), dt);
        }
        let work = 0.5 * WATER_DENSITY * pulse.volume_m3 * pulse.downward_mps.powi(2);
        if work > 0. && share > 0. {
            self.deposit(pulse, work * share * YIELD_M2_PER_J);
        }
        self.active = self.area.iter().flatten().any(|&a| a > 1e-14);
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positive ring and sector coordinates bounded by the disc"
    )]
    fn carry(&mut self, v: &Velocity, keep: f64, dt: f64) {
        for (i, (row, motion)) in self.old.iter().zip(v).enumerate() {
            let radius = i as f64 * DR;
            for ((&stock, &[u, w]), &[c, s]) in row.iter().zip(motion).zip(&self.axes) {
                if stock <= 0. {
                    continue;
                }
                let (x, z) = (radius * c + u * dt, radius * s + w * dt);
                let r = (x.hypot(z) / DR).min(12.);
                let a = (z.atan2(x) / STEP).rem_euclid(56.);
                let inner = (r as usize).min(11);
                let left = a as usize;
                let (f, g) = (r - inner as f64, a - left as f64);
                for (i, weight) in [(inner, 1. - f), (inner + 1, f)] {
                    let amount = stock * keep * weight;
                    self.area[i][left % 56] += amount * (1. - g);
                    self.area[i][(left + 1) % 56] += amount * g;
                }
            }
        }
        self.area[0] = [self.area[0].iter().sum::<f64>() / 56.; 56];
    }
    fn deposit(&mut self, jet: SurfaceTransfer, amount: f64) {
        let [x, z] = jet.position;
        let width = jet.radius_m.max(0.5 * DR);
        let mut kernel = [[0.; 56]; 13];
        let mut sum = 0.;
        for (i, row) in kernel.iter_mut().enumerate() {
            let r = i as f64 * DR;
            for (f, &[c, s]) in row.iter_mut().zip(&self.axes) {
                let d2 = (r * c - x).powi(2) + (r * s - z).powi(2);
                *f = self.weights[i] * (-0.5 * d2 / (width * width)).exp();
                sum += *f;
            }
        }
        let gain = amount / sum;
        for (a, f) in self
            .area
            .iter_mut()
            .flatten()
            .zip(kernel.into_iter().flatten())
        {
            *a += gain * f;
        }
    }

    #[expect(clippy::cast_possible_truncation, reason = "bounded material coverage")]
    pub(in crate::floating) fn coverage(&self, i: usize, j: usize, alpha: f32) -> f32 {
        let old = self.old[i][j];
        let amount = (self.area[i][j] - old).mul_add(f64::from(alpha), old);
        (-(-amount / self.weights[i]).exp_m1()) as f32
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swept_bubbles_cross_the_seam_and_centre_without_gaining_area() {
        let mut film = Film::new();
        let sum = |f: &Film| f.area.iter().flatten().sum::<f64>();
        for x in [0., -0.15, BARREL_RADIUS] {
            let jet = SurfaceTransfer {
                position: [x, 0.],
                radius_m: 0.03,
                ..SurfaceTransfer::default()
            };
            film.deposit(jet, 0.04);
        }
        assert!((sum(&film) - 0.12).abs() < 1e-12);
        let mut amount = 0.12;
        for v in [[0., -0.15], [0., 0.15], [1.5, 0.], [-1.5, 0.], [8., 8.]] {
            film.old = film.area;
            film.area = [[0.; 56]; 13];
            film.carry(&[[v; 56]; 13], 0.7, 0.1);
            amount *= 0.7;
            assert!((sum(&film) - amount).abs() < 1e-12);
            assert!(film.area.iter().flatten().all(|&a| a >= 0.));
            assert!(
                film.area[0]
                    .iter()
                    .all(|a| a.to_bits() == film.area[0][0].to_bits())
            );
        }
        assert!(film.area[12].iter().sum::<f64>() > 0.02);
    }
}
