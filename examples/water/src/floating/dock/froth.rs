//! A surface tracer for the hold. Volume and velocities belong to the
//! compartment. The tracer stores the projected area of entrained bubbles.
use super::Snapshot;
use thrum_water_model::{GRAVITY, RectangularSlosh, SurfaceTransfer, WATER_DENSITY};

// Shared air-film properties in both shapes. The yield models the
// fraction of impact work that returns as visible bubble area.
pub(super) const YIELD_M2_PER_J: f64 = 0.00031;
pub(super) const LIFETIME_S: f64 = 1.25;

const DX: f64 = 3.0 / 24.0;
const DZ: f64 = 1.4 / 12.0;
type Grid = [[f64; 13]; 25];

#[derive(Default)]
pub(in crate::floating) struct Froth {
    old: Grid,
    air: Grid,
    pending: Vec<(f64, SurfaceTransfer, f64)>,
}

impl Froth {
    pub(super) fn advance(
        &mut self,
        dt: f64,
        state: Snapshot,
        waves: &RectangularSlosh,
        pulses: &[SurfaceTransfer; 11],
    ) {
        self.old = self.air;
        self.air = Grid::default();
        if state.depth <= 0.0 || state.submerged() {
            self.pending.clear();
            return;
        }
        Self::carry(&mut self.air, &self.old, &waves.velocity(), dt);
        for (i, p) in pulses.iter().copied().enumerate() {
            if p.volume_m3 <= 0.0 {
                continue;
            }
            // The jet can entrain air at a submerged slot only while
            // the mixing layer intersects the surface. Fold in the
            // horizontal incident energy over that fraction of the jet.
            let mut energy = p.downward_mps.powi(2);
            if i < 3 {
                let cover = (state.depth - state.port_level(i)).max(0.0);
                let access = (1.0 - cover / super::PORT_HEIGHT).max(0.0);
                energy += state.speeds[i].powi(2) * access * access;
            }
            if energy > 0.0 {
                let joules = 0.5 * WATER_DENSITY * p.volume_m3 * energy;
                self.pending
                    .push((state.time + p.downward_mps / GRAVITY, p, joules));
            }
        }
        self.pending.retain(|&(arrival, p, joules)| {
            if arrival > state.time {
                return true;
            }
            Self::deposit(&mut self.air, p, joules);
            false
        });
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "indices are the floor of a position clamped to the grid"
    )]
    fn carry(next: &mut Grid, last: &Grid, velocity: &[[[f64; 2]; 13]; 25], dt: f64) {
        // Forward area scatter along the gradient of surface potential.
        // Clipping at a wall keeps all four weights inside the hold.
        let decay = (-dt / LIFETIME_S).exp();
        for (i, row) in last.iter().enumerate() {
            for (j, a) in row.iter().enumerate() {
                if *a == 0.0 {
                    continue;
                }
                let [u, w] = velocity[i][j];
                let x = (i as f64 + dt * u / DX).clamp(0.0, 24.0);
                let z = (j as f64 + dt * w / DZ).clamp(0.0, 12.0);
                let r = (x as usize).min(23);
                let s = (z as usize).min(11);
                let f = x - r as f64;
                let g = z - s as f64;
                let surviving = a * decay;
                next[r][s] += (1.0 - f) * (1.0 - g) * surviving;
                next[r + 1][s] += f * (1.0 - g) * surviving;
                next[r][s + 1] += (1.0 - f) * g * surviving;
                next[r + 1][s + 1] += f * g * surviving;
            }
        }
    }

    fn deposit(air: &mut Grid, p: SurfaceTransfer, joules: f64) {
        // Empirical area yield and collapse time are material parameters.
        // Normalize the kernel after clipping the footprint to the walls.
        let width = p.radius_m.max(0.5 * DX);
        let kernel = |i: usize, centre: f64, delta: f64| {
            let d = (i as f64 * delta - centre) / width;
            (-0.5 * d * d).exp()
        };
        let xs: [_; 25] = std::array::from_fn(|i| kernel(i, p.position[0] + 1.5, DX));
        let zs: [_; 13] = std::array::from_fn(|j| kernel(j, p.position[1] + 0.7, DZ));
        let area = joules * YIELD_M2_PER_J / (xs.iter().sum::<f64>() * zs.iter().sum::<f64>());
        for (row, wx) in air.iter_mut().zip(xs) {
            for (cell, wz) in row.iter_mut().zip(zs) {
                *cell += wx * wz * area;
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "the material reads single precision coverage in zero to one"
    )]
    pub(in crate::floating) fn coverage(&self, x: usize, z: usize, alpha: f32) -> f32 {
        let i = x / 2;
        let j = z / 2;
        let node = |a: usize, b: usize| {
            let old = self.old[a][b];
            let area = (self.air[a][b] - old).mul_add(f64::from(alpha), old);
            let dx = if a == 0 || a == 24 { DX * 0.5 } else { DX };
            let dz = if b == 0 || b == 12 { DZ * 0.5 } else { DZ };
            area / (dx * dz)
        };
        let right = x.div_ceil(2);
        let top = z.div_ceil(2);
        let count = (node(i, j) + node(right, j) + node(i, top) + node(right, top)) * 0.25;
        (1.0 - (-count).exp()) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bubbles_arrive_after_the_port_opens_and_follow_the_flow_to_the_wall() {
        let mut dock = super::super::Dock::new(true);
        let foam =
            |d: &super::super::Dock| d.froth.as_ref().unwrap().air.iter().flatten().sum::<f64>();
        dock.step(
            1. / 60.,
            &[0.0; crate::floating::dock::contact::N],
            false,
            1,
            0.32,
        );
        assert_eq!(foam(&dock), 0.0);
        for _ in 0..20 {
            dock.step(
                1. / 60.,
                &[0.0; crate::floating::dock::contact::N],
                false,
                1,
                0.32,
            );
        }
        assert!(foam(&dock) > 0.0);
        let mut advected = Grid::default();
        let initial = &dock.froth.as_ref().unwrap().air;
        Froth::carry(&mut advected, initial, &[[[1.0, 0.5]; 13]; 25], 4.0);
        let expected = foam(&dock) * (-4.0_f64 / 1.25).exp();
        assert!((advected[24][12] - expected).abs() < 1e-12);
    }
}
