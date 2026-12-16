//! A moored double-ended lighter has heave, pitch and roll. The berth
//! constrains translation in x,z and yaw. All torques are about the
//! instantaneous vertical centre of gravity, using a small-angle model.
use super::{EMPTY_KG, FLOOR, GRAVITY, SIDE, Snapshot, WATER_DENSITY, WATERPLANE, contact::N};
use super::{Reaction, ends};
use glam::{DMat4, DQuat, DVec3};

// Two-point Gauss quadrature on each axis integrates the waterplane
// second moments exactly on a sloping plane before emergence or immersion.
const A: f64 = 1.6 * 0.577_350_269_189_625_8;
const B: f64 = 0.8 * 0.577_350_269_189_625_8;
pub(super) const STATIONS: [[f64; 2]; 4] = [[-A, -B], [-A, B], [A, -B], [A, B]];
const KEEL_TO_CG: f64 = (1600.0 * 0.235 + ends::TANKS_KG * 0.705) / EMPTY_KG;
const PIVOT: f64 = 0.5 * SIDE;

impl Snapshot {
    pub(in crate::floating) fn pose(self) -> DMat4 {
        let [pitch, heel] = self.angles;
        let rotation = DQuat::from_scaled_axis(DVec3::new(-heel, 0.0, pitch));
        let shift = DVec3::Y * (self.bottom + PIVOT) - rotation * (DVec3::Y * PIVOT);
        DMat4::from_rotation_translation(rotation, shift)
    }

    pub(super) fn floor_height(self, [x, z]: [f64; 2]) -> f64 {
        self.bottom + FLOOR + self.angles[0] * x + self.angles[1] * z
    }

    pub(super) fn balance(
        &mut self,
        dt: f64,
        heads: &[f64; N],
        flooding: f64,
        moments: [f64; 2],
        (vertical, angular): (&mut f64, &mut [f64; 2]),
        ground: Option<super::berth::Ground>,
    ) -> Reaction {
        let mass = EMPTY_KG + flooding;
        let liquid_cg = FLOOR + 0.5 * self.depth;
        let kg = (EMPTY_KG * KEEL_TO_CG + flooding * liquid_cg) / mass;
        let mut torque = moments.map(|moment| -WATER_DENSITY * GRAVITY * moment);
        let mut reaction = Reaction::default();
        let hold = STATIONS.into_iter().map(|place| ends::Column {
            place,
            bottom: 0.0,
            top: SIDE,
            area: WATERPLANE * 0.25,
        });
        let tanks = ends::columns();
        let columns = hold.chain(tanks);
        let levels = heads[..4].iter().chain(&heads[15..]);
        for (i, (column, head)) in columns.zip(levels).enumerate() {
            let r = column.place;
            let surface = head - self.floor_height(r) + FLOOR;
            let wet = (surface - column.bottom).clamp(0.0, column.top - column.bottom);
            if wet == 0.0 {
                continue;
            }
            let buoyancy = WATER_DENSITY * GRAVITY * column.area * wet;
            let v = *vertical + angular[0] * r[0] + angular[1] * r[1];
            // Start the vertical drag continuously as the raked ends enter.
            let fraction = (wet / 0.1).min(1.0) * column.area / WATERPLANE;
            let drag = v * (5400.0 + 3000.0 * v.abs()) * fraction;
            let force = buoyancy - drag;
            reaction.force += force;
            if i >= 4 {
                reaction.ends[(i - 4) / (ends::COLUMNS / 2)] += force;
            }
            let kb = column.bottom + 0.5 * wet;
            for k in 0..2 {
                let moment = r[k] * force + buoyancy * (kg - kb) * self.angles[k];
                torque[k] += moment;
                reaction.moments[k] += moment;
            }
        }
        *vertical += dt * (reaction.force / mass - GRAVITY);
        self.bottom += dt * *vertical;
        let mut inverse = [1. / mass, 0., 0.];
        for i in 0..2 {
            let dry_length: f64 = [3.2, 1.6][i];
            let wet_length: f64 = [3.0, 1.4][i];
            let dry = (dry_length.powi(2) + SIDE.powi(2)) / 12.0 + (kg - 0.235).powi(2);
            // Plate mass concentrated at the two sealed end compartments.
            let end = [2.04_f64.powi(2) + 0.085, 0.14][i] + (kg - 0.705).powi(2);
            let wet = (wet_length.powi(2) + self.depth.powi(2)) / 12.0 + (kg - liquid_cg).powi(2);
            let inertia = (EMPTY_KG - ends::TANKS_KG) * dry + ends::TANKS_KG * end + flooding * wet;
            inverse[1 + i] = 1. / inertia;
            angular[i] += dt * torque[i] / inertia;
            self.angles[i] += dt * angular[i];
        }
        if let Some(bed) = ground {
            // The bed, not the surrounding water, takes this impulse.
            bed.support(self, vertical, angular, inverse);
        }
        reaction
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::floating::dock::{Dock, HOLE_X};
    const DT: f64 = 1.0 / 60.0;

    #[test]
    fn raised_water_at_one_end_responds_in_both_axes_and_mirrors() {
        for axis in 0..2 {
            let response = |sign: f64| {
                let mut d = Dock::new(true);
                let mut heads = [0.0; N];
                for (i, p) in STATIONS.iter().enumerate() {
                    heads[i] = sign * 0.04 * p[axis];
                }
                for _ in 0..420 {
                    d.step(DT, &heads, false, 0, 0.32);
                }
                d.current.angles
            };
            let a = response(1.0);
            let b = response(-1.0);
            assert!(a[axis] > 0.03 && a[axis] < 0.06, "{a:?}");
            assert!(a[1 - axis].abs() < 1e-10);
            assert!((a[axis] + b[axis]).abs() < 1e-10);
        }
    }

    #[test]
    fn incoming_port_lowers_its_side_then_the_last_air_escapes() {
        let mut d = Dock::new(true);
        let mut min_angle = [0_f64; 2];
        for i in 0..1200 {
            d.step(DT, &[0.0; N], false, if i < 145 { 1 } else { 3 }, 0.32);
            let s = d.current;
            for (k, a) in s.angles.into_iter().enumerate() {
                assert!(a.abs() < 0.18, "step {i} angles {:?}", s.angles);
                if i < 145 {
                    min_angle[k] = min_angle[k].min(a * [HOLE_X[0], -0.7][k]);
                }
            }
        }
        assert!(min_angle.into_iter().all(|y| y < -0.0001), "{min_angle:?}");
        assert!(d.current.submerged() && d.current.bottom < -SIDE);
    }
}
