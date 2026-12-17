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

impl Emission<'_> {
    pub(super) fn thermal(&mut self, path: &Ascent, core: f64, stage: f64, side: f64) {
        let cell = self.cell;
        let base = path.base;
        let reach = (path.height(stage) - base) * self.convection;
        if reach <= 0.0 {
            return;
        }
        let remaining = cell.supply + FADE - self.age;
        let strength = self.fuel * smooth(reach / 1200.0) * smooth(remaining / 630.0);
        if strength <= 0.0 {
            return;
        }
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
        // Fit a secant of the wind path over each overlapping stem.
        // Narrow, slow flanks can travel many radii in a single tier.
        // Carry the entire section with the flow, including its neck.
        for (low, high, weight) in [(0.0, 0.64, 1.4), (0.31, 1.0, 1.08)] {
            let bottom = base + low * reach;
            let top = base + high * reach;
            let [ax, az] = self.drift(path, bottom);
            let [bx, bz] = self.drift(path, top);
            // The narrower the core, the less continuous the column
            // below its leading thermal. Use the same exchange length
            // as in the buoyancy budget.
            let level = f64::midpoint(low, high) * reach;
            let protection = (-entrainment(core) * level).exp();
            let root = (width(level) * weight).min(fed);
            self.out.push(Parcel {
                phase: Condensate::Cloud,
                centre: [
                    x + f64::midpoint(ax, bx),
                    f64::midpoint(bottom, top),
                    z + f64::midpoint(az, bz),
                ],
                radii: [root, 0.5 * (high - low) * reach, 1.05 * root],
                spread: None,
                incline: [0.5 * (bx - ax), 0.5 * (bz - az)],
                descent: [0.0; 3],
                floor: base,
                concentration: strength * (0.77 + 0.23 * protection) * smooth(remaining / 400.0),
            });
        }
        // Use the time needed to replace one core diameter of rising
        // fluid. Slow, deep columns group nearby pulses into one support.
        for (release, roll) in train.pulses(stage) {
            let rise = (path.height(stage - release) - base) * self.convection;
            if rise <= 0. {
                continue;
            }
            let scale = width(rise).min(0.41 * rise);
            let density = strength * smooth(rise / 1050.) * smooth(1. - roll);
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
                let [dx, dz] = self.drift(path, height);
                self.add(
                    Condensate::Cloud,
                    [
                        x + dx + shift * scale * along,
                        height,
                        z + dz + shift * scale * across,
                    ],
                    [w, 0.92 * w, w],
                    base,
                    density,
                );
            }
        }
    }
}
