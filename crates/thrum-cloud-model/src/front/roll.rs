//! Closed-form travel around the head of the cold current. The labels of
//! the active parcels depend only on the sounding and the committed time.
//! No integration buffer is lost when the observer cuts or seeks.
use super::{Cell, Condensate, Parcel, smooth};
use std::f64::consts::{FRAC_PI_4, TAU};

const SAMPLES: u32 = 6;
pub(super) const MAX_PARCELS: usize = 2 * SAMPLES as usize;

/// Section through a horizontal roll, in the frame translating with the front.
#[derive(Clone, Copy, Debug)]
pub(super) struct Roll {
    radius: f64,
    rate: f64,
    floor: f64,
}

impl Roll {
    pub(super) fn new(base: f64, deficit: f64, depth: f64, width: f64, lift: f64) -> Self {
        // A core cannot be deeper than the current or broader than its
        // feeder. The local inflow sets the tangential speed at its rim.
        let radius = depth.min(0.5 * width);
        // Follow the same dry cooling line as the free ascent. Mixing equal
        // volumes across the thermal contrast lowers the saturation height.
        let floor = (base - super::ascent::METRES_PER_K * deficit * 0.5).max(0.0);
        Self {
            radius,
            rate: lift / radius,
            floor,
        }
    }

    fn packet(self, cell: &Cell, head: f64, lane: f64, birth: f64, age: f64) -> Parcel {
        // The inflow lifts at the nose. Condensate then travels back
        // across the top and sinks into the feeder. A shallow inversion
        // flattens the orbit without changing the horizontal current.
        let angle = age * self.rate;
        let (sine, cosine) = angle.sin_cos();
        let top = cell.ascent.base + head;
        let height = self.radius.min((top - self.floor) / 3.5);
        // In the moving frame warm air also crosses the roll into the
        // feeder. It travels farther per sample on the upper return.
        // Include that projected arc in the sampling footprint so a
        // continuous stream cannot split into isolated puffs there.
        let pulse = cell.phase + birth / cell.turnover;
        let (side, volume) = pulse.sin_cos();
        let through = cell.inflow / (self.rate * self.radius);
        let chord = 2.0 * (FRAC_PI_4 * 0.5).sin();
        let core = 0.72 + 0.15 * volume;
        let across = core.hypot(1.5 * chord * (cosine - through));
        let vertical = core.hypot(1.5 * chord * sine);
        let fade_in = smooth(angle / FRAC_PI_4);
        let fade_out = smooth(f64::from(SAMPLES) - angle / FRAC_PI_4);
        Parcel {
            centre: [
                cell.along + lane * cell.radius * 0.5 + 0.25 * self.radius * side,
                self.floor + height * (1.0 - cosine),
                cell.offset + self.radius * (0.5 + sine) - cell.inflow * age,
            ],
            radii: [cell.radius * core, height * vertical, self.radius * across],
            floor: self.floor,
            concentration: fade_in * fade_out,
            phase: Condensate::Cloud,
            descent: [0.0; 3],
        }
    }

    pub(super) fn emit(self, cell: &Cell, head: f64, age: f64, feed: f64, out: &mut Vec<Parcel>) {
        if self.rate <= 0.0 || feed <= 0.0 || head <= 0.0 {
            return;
        }
        let interval = FRAC_PI_4 / self.rate;
        for lane in [-1.0, 1.0] {
            let start = (cell.phase / TAU + 0.25 * lane).rem_euclid(1.0);
            let generation = age / interval - start;
            if generation < 0.0 {
                continue;
            }
            for i in 0..SAMPLES {
                let index = generation.floor() - f64::from(i);
                if index < 0.0 {
                    break;
                }
                let birth = (index + start) * interval;
                let travel = (generation.fract() + f64::from(i)) * interval;
                let mut packet = self.packet(cell, head, lane, birth, travel);
                packet.concentration *= feed;
                if packet.concentration > 0.0 {
                    out.push(packet);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ColdPool, Front, Sounding};
    use std::f64::consts::FRAC_PI_2;

    fn sample(deficit: f64) -> Cell {
        let front = Front::new(
            39,
            Sounding {
                temperature: 25.0,
                dew_point: 19.0,
                lapse_rate: 7.6,
                cap: 10200.0,
                shear: [0.0; 2],
            },
            ColdPool {
                origin: [0.0; 3],
                direction: [0.0, 1.0],
                depth: 1200.0,
                deficit,
            },
        )
        .unwrap();
        front.cells[5].clone()
    }

    #[test]
    fn leading_air_rises_over_the_nose_and_returns_to_the_feeder() {
        let cell = sample(3.0);
        let roll = cell.roll;
        let at = |angle| roll.packet(&cell, 2550.0, 1.0, 0.0, angle / roll.rate);
        let low = at(0.1);
        let nose = at((cell.inflow / (roll.rate * roll.radius)).acos());
        let top = at(2.0 * FRAC_PI_2);
        let rear = at(5.0 * FRAC_PI_4);
        assert!(low.centre[1] < nose.centre[1] && nose.centre[1] < top.centre[1]);
        assert!(nose.centre[2] > low.centre[2] && top.centre[2] < nose.centre[2]);
        assert!(rear.centre[2] < cell.offset && rear.centre[1] < top.centre[1]);
        assert!(at(0.0).concentration.abs() < 1e-12);
        assert!(at(3.0 * FRAC_PI_2).concentration.abs() < 1e-12);
        let stronger = sample(12.0).roll;
        assert!((stronger.rate / roll.rate - 2.0).abs() < 1e-12);
        assert!(stronger.floor < roll.floor);
        assert!(sample(0.0).roll.rate.abs() < 1e-12);
    }
}
