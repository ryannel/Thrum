//! Closed-form travel around the head of the cold current. The labels of
//! the active parcels depend only on the sounding and the committed time.
//! No integration buffer is lost when the observer cuts or seeks.
use super::ascent::{METRES_PER_K, entrainment};
use super::{Cell, Condensate, Parcel, smooth};
use std::f64::consts::{FRAC_PI_4, TAU};

const SAMPLES: u32 = 6;
const FRAGMENTS: u32 = 3;
pub(super) const MAX_PARCELS: usize = 2 * (SAMPLES + FRAGMENTS) as usize;

/// Section through a horizontal roll, in the frame translating with the front.
#[derive(Clone, Copy, Debug)]
pub(super) struct Roll {
    radius: f64,
    rate: f64,
    cooling_depth: f64,
}

impl Roll {
    pub(super) fn new(deficit: f64, depth: f64, width: f64, lift: f64) -> Self {
        // A core cannot be deeper than the current or broader than its
        // feeder. The local inflow sets the tangential speed at its rim.
        let radius = depth.min(0.5 * width);
        Self {
            radius,
            rate: lift / radius,
            cooling_depth: METRES_PER_K * deficit,
        }
    }

    // Heat exchange over a path through the mixing layer, holding dew point
    // fixed. Saturation follows the same dry cooling line as free ascent.
    fn saturation(self, base: f64, core: f64, distance: f64) -> f64 {
        let cooled = -(-entrainment(core) * distance).exp_m1();
        (base - self.cooling_depth * cooled).max(0.0)
    }

    fn packet(self, cell: &Cell, head: f64, lane: f64, birth: f64, age: f64) -> Parcel {
        // The inflow lifts at the nose. Condensate then travels back
        // across the top and sinks into the feeder. A shallow inversion
        // flattens the orbit without changing the horizontal current.
        let angle = age * self.rate;
        let (sine, cosine) = angle.sin_cos();
        let base = cell.ascent.base;
        let height = self.radius.min(head / 3.5);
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
                base + height * (1.0 - cosine),
                cell.offset + self.radius * (0.5 + sine) - cell.inflow * age,
            ],
            radii: [cell.radius * core, height * vertical, self.radius * across],
            floor: self.saturation(base, core * self.radius, angle * self.radius),
            concentration: fade_in * fade_out,
            phase: Condensate::Cloud,
            spread: None,
            incline: [0.0; 2],
            descent: [0.0; 3],
        }
    }

    /// Smaller fragments pass underneath the rolling cloud. Cool air from
    /// the head mixes into these eddies before they enter the warm inflow.
    /// Their upward speed follows the same angular rate at a smaller radius.
    fn scud(self, cell: &Cell, head: f64, lane: f64, birth: f64, age: f64) -> Parcel {
        let angle = age * self.rate;
        let stage = angle / FRAC_PI_4;
        let phase = cell.phase + birth * self.rate;
        let (side, scale) = (phase * 2.37).sin_cos();
        let traverse = (phase * 3.71).sin();
        let core = self.radius * (0.41 + 0.13 * scale);
        let rise = core.min(head / 3.5);
        let base = cell.ascent.base;
        let release = (base - self.cooling_depth).max(0.0);
        let path = self.radius + angle * core + cell.inflow * age;
        let floor = self.saturation(base, core, path);
        let fade = smooth(stage) * smooth(f64::from(FRAGMENTS) - stage);
        Parcel {
            centre: [
                cell.along
                    + lane * cell.radius * 0.5
                    + side * self.radius
                    + traverse * rise * angle,
                release + rise * (0.5 + angle),
                cell.offset + self.radius * (0.87 + 0.42 * traverse) - cell.inflow * age,
            ],
            radii: [core, 0.55 * rise, core + 0.5 * cell.inflow * age],
            floor,
            concentration: fade * (0.53 + 0.24 * side),
            phase: Condensate::Cloud,
            spread: None,
            incline: [0.0; 2],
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
                if i < FRAGMENTS {
                    let mut fragment = self.scud(cell, head, lane, birth, travel);
                    fragment.concentration *= feed;
                    if fragment.concentration > 0.0
                        && fragment.centre[1] + fragment.radii[1] > fragment.floor
                    {
                        out.push(fragment);
                    }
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
    fn scud_mixes_across_the_interface_and_lifts_into_the_flow() {
        let cell = sample(7.0);
        let roll = cell.roll;
        let interval = FRAC_PI_4 / roll.rate;
        let at = |step: f64| roll.scud(&cell, 2550.0, -1.0, 0.0, step * interval);
        let entering = at(0.5);
        let active = at(1.0);
        let leaving = at(2.5);
        assert!(at(0.0).concentration.abs() < 1e-12 && at(3.0).concentration.abs() < 1e-12);
        assert!(leaving.floor < entering.floor && entering.floor < cell.ascent.base);
        assert!(leaving.centre[1] > entering.centre[1]);
        let drift = -2.0 * cell.inflow * interval;
        assert!((leaving.centre[2] - entering.centre[2] - drift).abs() < 1e-9);
        let mut within = active.centre;
        within[1] = within[1].max(active.floor + 40.0);
        assert!(within[1] < cell.ascent.base && active.at(within) > 0.0);
        within[1] = active.floor;
        assert!(active.at(within).abs() < 1e-12);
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
        let base = cell.ascent.base;
        assert!((at(0.0).floor - base).abs() < 1e-10);
        assert!(top.floor < nose.floor && nose.floor < low.floor);
        assert!(stronger.saturation(base, 500.0, 1000.0) < roll.saturation(base, 500.0, 1000.0));
        assert!(roll.saturation(base, 350.0, 1000.0) < roll.saturation(base, 500.0, 1000.0));
        assert!(sample(0.0).roll.rate.abs() < 1e-12);
    }
}
