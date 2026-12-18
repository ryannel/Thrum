//! Successive buoyant heads from one updraft. Use the age of air in the
//! column, so cuts and seeks need neither a stepper nor a list of births.
use super::{Condensate, Emission, FADE, Parcel, smooth};
use crate::front::{Ascent, ascent::entrainment};
use std::f64::consts::PI;

mod vortex;

// One leading lobe and three returning through the perimeter.
pub(super) const RISING: u32 = 4;
const SHEDDING: u32 = 2;
pub(super) const PER_HEAD: usize = 1 + vortex::LOBES as usize;
pub(super) const SUPPORTS: usize = 2 + PER_HEAD * (RISING + SHEDDING) as usize;

// Two equal ellipsoids on [0,2/3] and [1/3,1]. Their stronger
// parabola integrates to 51/80 of a cylinder of the same radius
// with parabolic cross section. Correct the area once.
fn stem_radius(mixed: f64, fraction: f64) -> f64 {
    mixed * ((80. / 51.) * fraction).sqrt()
}

#[derive(Clone, Copy)]
struct Train {
    saturation: f64,
    transit: f64,
    interval: f64,
}

impl Train {
    fn new(path: &Ascent, refill: f64) -> Self {
        let saturation = path.time_at(path.base).expect("rising above saturation");
        let transit = path.travel_time() - saturation;
        Self {
            saturation,
            transit,
            interval: refill.max(transit / f64::from(RISING)),
        }
    }

    /// The release time identifies a pulse for its whole life. When the
    /// window rotates the outgoing and incoming supports both have zero mass.
    fn pulses(self, stage: f64) -> impl Iterator<Item = (f64, f64)> {
        let elapsed = stage - self.saturation;
        let newest = (elapsed / self.interval).floor();
        (0..RISING + SHEDDING).rev().filter_map(move |i| {
            let release = (newest - f64::from(i)) * self.interval;
            let life = elapsed - release;
            let roll = (life - self.transit) / (self.interval * f64::from(SHEDDING));
            (release >= 0. && life > 0. && roll < 1.).then_some((release, roll.max(0.)))
        })
    }
}

/// Mean inflow represented by one head, including a partial final pulse.
fn pulse_flux(remaining: f64, width: f64, period: f64) -> f64 {
    if remaining <= 0. {
        return 0.;
    }
    if remaining >= period + width {
        return 1.;
    }
    // Integral of smoothstep from zero remaining supply time to r.
    let total = |r: f64| {
        let t = (r / width).clamp(0., 1.);
        width * t.powi(3) * (1. - 0.5 * t) + (r - width).max(0.)
    };
    (total(remaining) - total(remaining - period)) / period
}

/// Integral of travel divided by the mixed core radius. After
/// arrival let the speed decay with the same taper as the supply.
fn circulation(core: f64, rise: f64, since: f64, arrival: f64, roll: f64) -> f64 {
    let growth = 0.5 * entrainment(core);
    let extra = since * arrival * (1. - roll * roll * (1. - 0.5 * roll));
    (growth * rise).ln_1p() / (growth * core) + extra / (core * (1. + growth * rise))
}

impl Emission<'_> {
    /// Carry both ends of a support along the wind path. A narrow, slow
    /// plume can cover several radii between its lower and upper surfaces.
    fn lifted(&mut self, path: &Ascent, [x, y, z]: [f64; 3], radii: [f64; 3], concentration: f64) {
        let [ax, az] = self.drift(path, y - radii[1]);
        let [bx, bz] = self.drift(path, y + radii[1]);
        self.out.push(Parcel {
            phase: Condensate::Cloud,
            centre: [x + f64::midpoint(ax, bx), y, z + f64::midpoint(az, bz)],
            radii,
            spread: None,
            incline: [0.5 * (bx - ax), 0.5 * (bz - az)],
            descent: [0.; 3],
            floor: path.base,
            concentration,
        });
    }

    pub(super) fn thermal(&mut self, path: &Ascent, core: f64, stage: f64, side: f64) {
        let cell = self.cell;
        let base = path.base;
        let reach = (path.height(stage) - base) * self.convection;
        if reach <= 0.0 {
            return;
        }
        let delay = self.age - stage;
        let remaining = cell.supply + FADE - self.age;
        if remaining <= 0. || delay >= cell.supply || cell.inflow() <= 0. {
            return;
        }
        // The ascent can stay fed until the end of the cell's active
        // interval. The final air must have launched one flight earlier.
        // On a slow flank the leading head may still be climbing when
        // lift ceases. Use the crossing time of one core diameter for
        // both loss of inflow and mixing out the last rising heads.
        let flight = path.travel_time().min(cell.supply - delay);
        let last = cell.supply + FADE - flight;
        let crossing = (2. * core / cell.inflow()).min(last - delay);
        let strength = self.fuel * smooth(reach / 1200.) * smooth(remaining / crossing);
        let phase = cell.phase + side * 3.47;
        let r = cell.radius;
        let width = |rise: f64| path.radius(core, 0.18 * r, rise).min(r);
        let train = Train::new(path, 2. * core / r * cell.turnover);
        // Where there is no saturated line to draw from, the root
        // cannot fill sooner than the inflow crosses it. Both flanks
        // have their own age and condensation time.
        let fed = cell.moist_reach(stage - train.saturation);
        if fed <= 0. {
            return;
        }
        let x = cell.along + side * r;
        let z = cell.feeder_z(phase);
        // The last air rises through each tier with the same travel
        // time as the first. Keep only the occupied part of the stem.
        let tail = (path.height(self.age - last) - base).max(0.) * self.convection;
        let span = reach - tail;
        for (low, high) in [(0., 2. / 3.), (1. / 3., 1.)] {
            if span <= 0. {
                break;
            }
            // The narrower the core, the less continuous the column
            // below its leading thermal. Use the same exchange length
            // as in the buoyancy budget.
            let level = tail + f64::midpoint(low, high) * span;
            let flight = path
                .time_at(base + level / self.convection)
                .unwrap_or_else(|| path.travel_time());
            let flux = smooth((last - (self.age - flight)) / crossing);
            if flux <= 0. {
                continue;
            }
            let protection = (-entrainment(core) * level).exp();
            let root = stem_radius(width(level), protection).min(fed);
            self.lifted(
                path,
                [x, base + level, z],
                [root, 0.5 * (high - low) * span, root],
                strength * (0.77 + 0.23 * protection) * flux,
            );
        }
        // Use the time needed to replace one core diameter of rising
        // fluid. Slow, deep columns group nearby pulses into one support.
        for (release, roll) in train.pulses(stage) {
            let rise = (path.height(stage - release) - base) * self.convection;
            if rise <= 0. {
                continue;
            }
            // The head keeps the supply of its own release interval.
            let flux = pulse_flux(last - delay - release, crossing, train.interval);
            if flux <= 0. {
                continue;
            }
            let density = strength * flux * smooth(rise / 1050.) * smooth(1. - roll);
            // The stem carries the protected fraction. Integrate the
            // rest over this release interval by its midpoint area.
            // Stop the interval at arrival so its tail cannot consume
            // the head before it has turned over.
            let elapsed = stage - release;
            let climb = elapsed.min(path.travel_time());
            let low = (path.height(climb - train.interval) - base).max(0.) * self.convection;
            let mid = f64::midpoint(low, rise);
            let area = width(mid).powi(2) * -(-entrainment(core) * mid).exp_m1();
            let radius = (0.75 * (rise - low) * area).cbrt().min(r).min(0.5 * rise);
            if radius <= 0. {
                continue;
            }

            let heading = phase + release / cell.turnover;
            let centre = vortex::CENTRE * radius;
            let apex = base + rise - 0.5 * radius * (1. - (PI * roll).cos());
            self.lifted(path, [x, apex - centre, z], [centre; 3], density);
            let turns = circulation(core, rise, elapsed - climb, path.arrival_speed(), roll);
            for lobe in vortex::returns(heading, turns) {
                let [u, v, w] = lobe.offset;
                let width = radius * lobe.width;
                self.lifted(
                    path,
                    [x + radius * u, apex - radius * (1. - v), z + radius * w],
                    [width, radius * lobe.half, width],
                    density,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn overlapping_stems_preserve_the_integrated_column_at_constant_width() {
        let n = 4096;
        let width = super::stem_radius(1., 1.);
        let mass = (0..n)
            .map(|k| {
                let at = (f64::from(k) + 0.5) / f64::from(n);
                let d = 3. * at.min(1. - at) - 1.;
                // Integrate the radial parabola through one horizontal
                // section, relative to a unit-radius section at the peak.
                width * width * (1. - d * d).powi(2)
            })
            .sum::<f64>()
            / f64::from(n);
        assert!((mass - 1.).abs() < 1e-7);
    }

    #[test]
    fn each_pulse_carries_the_integral_of_its_supplied_air() {
        let period = 160.;
        for width in [37., 160., 510.] {
            for left in [-1., 0., 3., 59., 172., 380., 700.] {
                let n = 4096;
                let average = (0..n)
                    .map(|k| {
                        let age = (f64::from(k) + 0.5) * period / f64::from(n);
                        super::smooth((left - age) / width)
                    })
                    .sum::<f64>()
                    / f64::from(n);
                assert!((super::pulse_flux(left, width, period) - average).abs() < 1e-7);
            }
        }
    }
}
