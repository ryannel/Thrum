//! A sheltered mooring. The sounding below the dredged flat is shared by
//! the depth receiver, water map, terrain and the boat's contact constraints.
use super::Snapshot;
use thrum_water_model::{Bed, WaterError};

pub(super) fn cove() -> Result<Bed, WaterError> {
    let terrain = |x: f64, z: f64| {
        let r = crate::shore::bed::rough(x, z);
        let width = (0.12 * (z + 2.2)).sin().powi(2);
        let edge = -6.6
            + width * (5.2 + 1.6 * (z * 0.52).cos())
            + 6.7 * (-0.009 * (z + 24.).powi(2)).exp();
        let land = edge - x;
        let berm = land * 0.34 + 0.008 * (land - 2.).max(0.).powi(2);
        let rock = r * (0.78 + 0.12 * land.abs()) + 0.45 * (x * 0.48 + z * 0.23).sin();
        let approach = ((z + 2.2).abs() * 0.32 - 0.42).clamp(0., 1.);
        let ridge = berm + rock * approach;
        // Include the interpolation halo of the port chine in the flat.
        let sand = (-0.60 * (x + 6.6)).max(-2.5);
        let undisturbed = (ridge.max(-4.3 + r * 2.) - 0.04 * (x - 9.).max(0.)).min(16.);
        let side = ((z + 1.).abs() - 3.).max(0.);
        let run = (side / 6.)
            .max((x - 6.) / 7.)
            .max((-x - 7.) / 5.)
            .clamp(0., 1.);
        sand + (undisturbed - sand) * run * run * (3. - 2. * run)
    };
    let heights = (0..185)
        .flat_map(|j| {
            (0..145).map(move |i| terrain(f64::from(i) * 0.5 - 34., f64::from(j) * 0.5 - 46.))
        })
        .collect();
    Bed::new([-34., -46.], 0.5, [145, 185], heights)
}

const KEEL: [[f64; 2]; 4] = [[-1.6, -0.8], [1.6, 0.8], [-1.6, 0.8], [1.6, -0.8]];

#[derive(Clone, Copy)]
pub(super) struct Ground([f64; 4]);

impl Ground {
    pub(super) fn new(bed: &Bed) -> Self {
        // The mooring constrains horizontal displacement and yaw. The
        // four keel corners remain over these soundings for the entire run.
        Self(KEEL.map(|p| bed.height(p).expect("surveyed berth")))
    }

    pub(super) fn clearance(self, state: Snapshot) -> f64 {
        KEEL.into_iter()
            .zip(self.0)
            .map(|([x, z], bed)| state.bottom + state.angles[0] * x + state.angles[1] * z - bed)
            .fold(f64::INFINITY, f64::min)
    }

    pub(super) fn support(
        self,
        state: &mut Snapshot,
        vertical: &mut f64,
        angular: &mut [f64; 2],
        inverse: [f64; 3],
    ) {
        let mut y = [state.bottom, state.angles[0], state.angles[1]];
        let mut v = [*vertical, angular[0], angular[1]];
        let gap = |q: [f64; 3], i: usize| {
            let [x, z] = KEEL[i];
            q[0] + x * q[1] + z * q[2] - self.0[i]
        };
        if self.clearance(*state) > 0. {
            return;
        }
        // Project height and velocity separately in the mass metric.
        // Each corner can give back part of its impulse as its neighbours
        // engage. Clamping only the incremental impulse makes a settled
        // flat bottom rock indefinitely under a constant load.
        project(&mut y, inverse, self.0.map(Some));
        let active = std::array::from_fn(|i| (gap(y, i) < 1e-8).then_some(0.));
        project(&mut v, inverse, active);
        [state.bottom, state.angles[0], state.angles[1]] = y;
        [*vertical, angular[0], angular[1]] = v;
    }
}

// Unilateral normal constraints with no restitution or tangential impulse.
fn project(q: &mut [f64; 3], inverse: [f64; 3], lower: [Option<f64>; 4]) {
    let mut impulses = [0.; 4];
    for _ in 0..24 {
        let mut converged = true;
        for (i, [x, z]) in KEEL.into_iter().enumerate() {
            let Some(limit) = lower[i] else { continue };
            let at = |row: [f64; 3]| row[0] + x * row[1] + z * row[2];
            let normal = [inverse[0], x * inverse[1], z * inverse[2]];
            let shift = limit - at(*q);
            let d = at(normal);
            let change = (shift / d).max(-impulses[i]);
            impulses[i] += change;
            converged &= (change * d).abs() < 1e-12;
            for k in 0..3 {
                q[k] += change * normal[k];
            }
        }
        if converged {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::floating::dock::{Dock, contact::N};

    #[test]
    fn flooded_boat_comes_to_rest_on_the_drawn_bed() {
        let bed = cove().unwrap();
        let mut boat = Dock::new(true);
        let ground = Ground::new(&bed);
        assert_eq!(ground.0, [-2.5; 4]);
        boat.ground = Some(ground);
        let mut settled = false;
        for _ in 0..2100 {
            boat.step(1. / 60., &[0.; N], false, 7, 0.);
            let s = boat.current;
            for ([x, z], floor) in KEEL.into_iter().zip(ground.0) {
                let gap = s.bottom + s.angles[0] * x + s.angles[1] * z - floor;
                assert!(gap >= -1e-7, "penetration {gap}");
                settled |= gap.abs() < 1e-6;
            }
        }
        assert!(settled && boat.current.submerged());
        assert!(ground.clearance(boat.current).abs() < 1e-7);
        assert!(
            boat.velocity.abs() < 1e-6 && boat.angular_velocity.iter().all(|v| v.abs() < 1e-6),
            "unsettled {:?} {}",
            boat.angular_velocity,
            boat.velocity
        );
        assert!((boat.current.bottom - ground.0[0]).abs() < 1e-6);
    }
}
