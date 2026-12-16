use super::{Cell, Condensate, Parcel, smooth};
use crate::Parameters;

/// Mean terminal speed of the liquid shower in metres per second.
pub(super) const FALL_SPEED: f64 = 7.0;

/// One feeder, two ribs of the shelf, three pulses with four turrets each,
/// three lobes of spreading ice and one rain curtain.
pub(super) const PER_CELL: usize = 1 + 2 + 3 * 4 + 3 + 1;

impl Cell {
    pub(super) fn emit(
        &self,
        time: f64,
        shear: [f64; 2],
        controls: Parameters,
        out: &mut Vec<Parcel>,
    ) {
        let age = time - self.start;
        let base = self.ascent.base;
        let top = self.ascent.height(age);
        let rise = top - base;
        if rise <= 0.0 || controls.coverage <= 0.0 {
            return;
        }
        let supply = self.supply;
        let fuel = smooth(controls.coverage / 0.8);
        let convection = smooth(controls.kind);
        let depth = rise * (0.18 + 0.82 * convection);
        let build = smooth(depth / 900.0);
        let feed = fuel * build * smooth((supply + 240.0 - age) / 480.0);
        let radius = self.radius;
        let behind = self.offset - radius * 0.75;
        let mut add = |phase, centre, radii, floor, concentration: f64| {
            if concentration > 0.0 {
                out.push(Parcel {
                    centre,
                    radii,
                    floor,
                    descent: if phase == Condensate::Rain {
                        self.descent
                    } else {
                        [0.0; 3]
                    },
                    concentration,
                    phase,
                });
            }
        };
        // The inflow and shallow rolling cloud underneath lead the convective cores.
        let feeder = depth.min(2400.0);
        add(
            Condensate::Cloud,
            [self.along, base + 0.31 * feeder, behind],
            [1.58 * radius, 0.69 * feeder, 1.21 * radius],
            base,
            feed,
        );
        for lane in [-1.0, 1.0] {
            let roll = self.phase + 0.009 * age + lane;
            let crest = 0.32 + 0.09 * roll.cos();
            add(
                Condensate::Cloud,
                [
                    self.along + radius * lane * 0.47,
                    base + crest * feeder,
                    self.offset + radius * (0.24 + 0.16 * roll.sin()),
                ],
                [1.08 * radius, 0.39 * feeder, 0.67 * radius],
                base * 0.73,
                0.8 * feed,
            );
        }
        // Each pulse starts at its own time and keeps a connected stem. The
        // rising heads lean with the integrated differential wind during ascent.
        let cap = self.ascent.cap;
        let lifetime = self.ascent.duration();
        for (lag, side) in [(0.0, 0.0), (125.0, -0.68), (285.0, 0.67)] {
            let stage = age - lag;
            let reach = (self.ascent.height(stage) - base) * convection;
            if reach <= 0.0 {
                continue;
            }
            let strength = fuel * smooth(reach / 1200.0) * smooth((supply + 260.0 - stage) / 630.0);
            let pulse = self.phase + side * 3.2;
            let width = radius * (0.87 + 0.23 * pulse.cos());
            let centre = self.along + side * radius;
            let back = behind - radius * (0.45 + 0.38 * pulse.sin());
            let drift = stage.min(lifetime) * 0.4 * reach / cap;
            add(
                Condensate::Cloud,
                [
                    centre + shear[0] * drift * 0.5,
                    base + 0.42 * reach,
                    back + shear[1] * drift * 0.5,
                ],
                [width, 0.52 * reach, 1.05 * width],
                base,
                strength,
            );
            for (tier, span) in [(0.53, 0.84), (0.74, 0.94), (1.0, 0.81)] {
                let turn = pulse + tier * 7.0 + age * 0.004;
                let r = width * span * (0.93 + 0.13 * turn.cos());
                let h = (0.91 * r).min(0.35 * reach);
                let crest = base + reach * tier * (0.94 + 0.06 * turn.sin());
                add(
                    Condensate::Cloud,
                    [
                        centre + shear[0] * drift * tier + 0.51 * width * turn.cos(),
                        crest - 0.66 * h,
                        back + shear[1] * drift * tier + 0.48 * width * turn.sin(),
                    ],
                    [r, h, r],
                    base,
                    strength,
                );
            }
        }
        // Air reaching the cap spreads and persists after the supply is cut.
        if let Some(arrival) = self.ascent.cap_time() {
            let spreading = (age - arrival).max(0.0);
            let amount = smooth(spreading / 290.0)
                * smooth((supply + 1050.0 - age) / 920.0)
                * fuel
                * smooth((convection - 0.78) / 0.22);
            let extent = 1.0 - (-spreading / 540.0).exp();
            for fraction in [0.0, 0.5, 1.0] {
                let drift = 0.4 * arrival + fraction * 720.0 * extent;
                let r = radius * (1.0 + (1.6 - fraction) * extent);
                add(
                    Condensate::Ice,
                    [
                        self.along + shear[0] * drift,
                        cap - radius * 0.15,
                        behind + shear[1] * drift,
                    ],
                    [r, radius * (0.47 - 0.28 * fraction), 0.85 * r],
                    base,
                    amount * (0.9 - 0.36 * fraction),
                );
            }
        }
        // A deep condensate column takes time to produce precipitation. The
        // leading edge falls from cloud base at a representative terminal speed.
        let depth_at_release = (self.ascent.height(age - 200.0) - base) * convection;
        let rain = smooth((depth_at_release - 2700.0) / 2800.0)
            * smooth((supply + 490.0 - age) / 600.0)
            * fuel;
        let Some(onset) = (rain > 0.0)
            .then(|| self.ascent.time_at(base + 2700.0 / convection))
            .flatten()
        else {
            return;
        };
        let fall = (FALL_SPEED * (age - 200.0 - onset)).max(0.0);
        add(
            Condensate::Rain,
            [self.along, base * 0.73, behind - 0.33 * radius],
            [1.12 * radius, base * 1.5 + 550.0, 1.1 * radius],
            (base - fall).max(-350.0),
            rain,
        );
    }
}
