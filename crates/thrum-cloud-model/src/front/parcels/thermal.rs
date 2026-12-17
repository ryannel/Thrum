//! Successive buoyant heads from one updraft. Use the age of air in the
//! column, so cuts and seeks need neither a stepper nor a list of births.
use super::{Condensate, Emission, FADE, Parcel, smooth};
use crate::front::{Ascent, ascent::entrainment};
use std::f64::consts::PI;

// At most three in flight and two rolling off at the top. Resolve each
// with an ascending core and an outboard return, plus two stem sections.
const RISING: u32 = 3;
const SHEDDING: u32 = 2;
pub(super) const SUPPORTS: usize = 2 + 2 * (RISING + SHEDDING) as usize;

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
        // For constant updraft speed the fractional growth of plume
        // area is the entrainment rate, 2 dR / (R dz). Apply this
        // spreading to the moist envelope up to the feeder width.
        let spread = 0.5 * core * entrainment(core);
        let width = |rise: f64| (core + 0.18 * r + spread * rise).min(r);
        let train = Train::new(path, 2. * core / r * cell.turnover);
        // Where there is no saturated line to draw from, the root
        // cannot fill sooner than the inflow crosses it. Both flanks
        // have their own age and condensation time.
        let fed = cell.moist_reach(stage - train.saturation);
        if fed <= 0. {
            return;
        }
        let x = cell.along + side * r;
        let z = self.feeder_z(phase);
        // The last air rises through each tier with the same travel
        // time as the first. Keep only the occupied part of the stem.
        let tail = (path.height(self.age - last) - base).max(0.) * self.convection;
        let span = reach - tail;
        for (low, high, weight) in [(0.0, 0.64, 1.4), (0.31, 1.0, 1.08)] {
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
            let root = (width(level) * weight).min(fed);
            self.lifted(
                path,
                [x, base + level, z],
                [root, 0.5 * (high - low) * span, 1.05 * root],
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
            let scale = width(rise).min(0.41 * rise);
            // The head keeps the supply of its own release interval.
            let flux = pulse_flux(last - delay - release, crossing, train.interval);
            if flux <= 0. {
                continue;
            }
            let density = strength * flux * smooth(rise / 1050.) * smooth(1. - roll);
            // Rise through the centre, turn outward and sink at the
            // perimeter. The release phase is fixed in the feeder frame.
            let heading = phase + release / cell.turnover;
            let (along, across) = heading.sin_cos();
            let (outward, up) = (PI * roll).sin_cos();
            let lean = 0.31 + 0.27 * outward;
            let sink = 0.48 * (1. - up);
            let arc = (rise / r + heading).sin();
            let radius = 0.68 + 0.10 * arc;
            for (shift, span, drop) in [
                (lean, radius, sink),
                (
                    -(0.73 + 0.15 * arc + 0.22 * outward),
                    0.52 - 0.09 * arc,
                    sink + 0.38 + 0.32 * arc,
                ),
            ] {
                let w = scale * span;
                let height = base + rise - scale * drop - 0.92 * w;
                self.lifted(
                    path,
                    [
                        x + shift * scale * along,
                        height,
                        z + shift * scale * across,
                    ],
                    [w, 0.92 * w, w],
                    density,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
