use super::{Cell, Condensate, Parcel, smooth};
use crate::Parameters;

/// Time from the onset of deep convection to falling precipitation.
pub(super) const RAIN_DELAY: f64 = 200.0;
/// Time after the supply ends for the last shower to evaporate.
pub(super) const SHOWER_TAIL: f64 = 490.0;
/// Upper bound on the time a parcel of ice travels in the cap wind.
pub(super) const ICE_TRAVEL: f64 = 720.0;

/// One feeder, a two-tier shelf in two lanes, three rising thermals,
/// three lobes of spreading ice, one shower, three fragments below
/// and a bounded trail of detached outflow cloud.
pub(super) const PER_CELL: usize = 1 + 2 * 2 + 3 * 5 + 3 + 1 + 3 + super::outflow::RELEASES;

pub(super) fn rain_source(depth: f64) -> f64 {
    smooth((depth - 2700.0) / 2800.0)
}

struct Emission<'a> {
    cell: &'a Cell,
    out: &'a mut Vec<Parcel>,
    age: f64,
    fuel: f64,
    convection: f64,
    shear: [f64; 2],
}

impl Cell {
    pub(super) fn upper_wind(&self, shear: [f64; 2]) -> [f64; 2] {
        [shear[0], shear[1] - self.inflow]
    }

    pub(super) fn emit(
        &self,
        time: f64,
        shear: [f64; 2],
        controls: Parameters,
        out: &mut Vec<Parcel>,
    ) {
        let age = time - self.start;
        let rise = self.ascent.height(age) - self.ascent.base;
        if rise <= 0.0 || controls.coverage <= 0.0 {
            return;
        }
        let mut line = Emission {
            cell: self,
            out,
            age,
            fuel: smooth(controls.coverage / 0.8),
            convection: smooth(controls.kind),
            shear,
        };
        line.gust(rise);
        // Pulses grow out of the same pool. A wider feeder or weaker
        // lift lengthens the interval between ascending heads.
        for (lag, side) in [(0.0, 0.0), (0.81, -0.61), (1.96, 0.67)] {
            line.thermal(age - lag * self.turnover, side);
        }
        line.ice();
        line.shower();
        for fragment in &self.trail {
            if let Some(parcel) = fragment.sample(age, line.fuel, line.convection) {
                line.out.push(parcel);
            }
        }
    }
}

impl Emission<'_> {
    fn add(
        &mut self,
        phase: Condensate,
        centre: [f64; 3],
        radii: [f64; 3],
        floor: f64,
        concentration: f64,
    ) {
        if concentration > 0.0 {
            self.out.push(Parcel {
                centre,
                radii,
                floor,
                concentration,
                phase,
                descent: if phase == Condensate::Rain {
                    self.cell.descent
                } else {
                    [0.0; 3]
                },
            });
        }
    }

    fn gust(&mut self, rise: f64) {
        let cell = self.cell;
        let r = cell.radius;
        let base = cell.ascent.base;
        let depth = rise * (0.18 + 0.82 * self.convection);
        let wet = smooth(depth / 900.0);
        let feed = self.fuel * wet * smooth((cell.supply + 240.0 - self.age) / 480.0);
        let head = depth.min(cell.depth * (1.75 + cell.organisation));
        let passage = self.age / cell.turnover;
        // A broad root ties the ascending air to the lifted sheet. The
        // lowest, thinnest part leads. Behind it the sheet rolls up and
        // back towards the feeder instead of ending in a second tube.
        self.add(
            Condensate::Cloud,
            [cell.along, base + 0.44 * head, cell.offset - 1.10 * r],
            [1.71 * r, 0.75 * head, 1.52 * r],
            base,
            feed,
        );
        for lane in [-1.0, 1.0] {
            let turn = cell.phase + lane * 1.1 + 1.7 * passage;
            let (s, c) = turn.sin_cos();
            let x = cell.along + (0.53 * lane + 0.13 * c) * r;
            let z = cell.offset + (0.16 * s + 0.11 * lane) * r;
            let lip = (0.16 + 0.17 * cell.organisation + 0.06 * s) * head;
            let toe = (base - 0.18 * head).max(base * 0.52);
            self.add(
                Condensate::Cloud,
                [x, toe + lip, z + 0.39 * r],
                [(0.76 + 0.18 * c) * r, lip * 0.92, 0.43 * r],
                toe,
                feed * (0.48 + 0.23 * c),
            );
            self.add(
                Condensate::Cloud,
                [
                    x + 0.12 * r * s,
                    base + head * (0.3 + 0.1 * c),
                    z - 0.21 * r,
                ],
                [1.03 * r, head * (0.37 + 0.12 * s), 0.84 * r],
                toe + 0.28 * lip,
                feed * (0.68 + 0.22 * s),
            );
        }
    }

    /// Air lifted at different times arrives at different positions.
    /// The steering integral comes from the same ascent as the height.
    fn drift(&self, height: f64) -> [f64; 2] {
        let [dt, steering] = self.cell.ascent.drift_at(height);
        [
            self.shear[0] * steering,
            self.shear[1] * steering - self.cell.inflow * dt,
        ]
    }

    fn thermal(&mut self, stage: f64, side: f64) {
        let cell = self.cell;
        let base = cell.ascent.base;
        let reach = (cell.ascent.height(stage) - base) * self.convection;
        if reach <= 0.0 {
            return;
        }
        let strength =
            self.fuel * smooth(reach / 1200.0) * smooth((cell.supply + 260.0 - stage) / 630.0);
        if strength <= 0.0 {
            return;
        }
        let phase = cell.phase + side * 3.47;
        let r = cell.radius;
        let width = r * (0.69 + 0.46 * cell.organisation + 0.14 * phase.cos());
        let x = cell.along + side * r;
        let z = cell.offset - r * (1.28 + 0.29 * phase.sin());
        // Connected lower and upper stems lean along the integrated
        // trajectory. Rising heads broaden by entrainment. The feeding
        // column narrows once the last warm air has gone through it.
        for (tier, span, weight) in [(0.23, 0.37, 1.18), (0.57, 0.35, 0.94)] {
            let h = base + tier * reach;
            let [dx, dz] = self.drift(h);
            let root = width * weight;
            self.add(
                Condensate::Cloud,
                [x + dx, h, z + dz],
                [root, span * reach, 1.05 * root],
                base,
                strength * smooth((cell.supply + 260.0 - stage) / 400.0),
            );
        }
        let head = (0.36 * reach).min(width);
        let spin = phase + stage / cell.turnover;
        // One rising cap pushes two smaller curls out to the sides.
        // They are shed at different levels of the shear profile.
        for (azimuth, edge) in [(0.0, 0.0), (-1.61, 1.0), (1.92, 1.0)] {
            let angle = spin + azimuth;
            let (s, c) = angle.sin_cos();
            let spread = 0.16 + edge * 0.55;
            let radius = head * (1.0 - edge * (0.47 + 0.11 * c));
            let height = base + reach - head * (0.73 + edge * (0.37 + 0.33 * s));
            let [dx, dz] = self.drift(height);
            self.add(
                Condensate::Cloud,
                [
                    x + dx + spread * c * head,
                    height,
                    z + dz + spread * s * head,
                ],
                [radius, 0.86 * radius, radius],
                base,
                strength,
            );
        }
    }

    fn ice(&mut self) {
        let cell = self.cell;
        let Some(arrival) = cell.ascent.cap_time() else {
            return;
        };
        let spreading = (self.age - arrival).max(0.0);
        let amount = cell.frozen_cap
            * smooth(spreading / 290.0)
            * smooth((cell.supply + 1050.0 - self.age) / 920.0)
            * self.fuel
            * smooth((self.convection - 0.78) / 0.22);
        if amount <= 0.0 {
            return;
        }
        let cap = cell.ascent.cap;
        let [dx, dz] = self.drift(cap);
        let extent = 1.0 - (-spreading / 540.0).exp();
        let [u, v] = cell.upper_wind(self.shear);
        for fraction in [0.0, 0.5, 1.0] {
            let drift = fraction * ICE_TRAVEL * extent;
            let r = cell.radius * (1.0 + (1.6 - fraction) * extent);
            self.add(
                Condensate::Ice,
                [
                    cell.along + dx + u * drift,
                    cap - cell.radius * 0.15,
                    cell.offset - 1.24 * cell.radius + dz + v * drift,
                ],
                [r, cell.radius * (0.47 - 0.28 * fraction), 0.85 * r],
                cell.ascent.base,
                amount * (0.9 - 0.36 * fraction),
            );
        }
    }

    fn shower(&mut self) {
        let cell = self.cell;
        let base = cell.ascent.base;
        let age = self.age;
        let supply = cell.supply;
        let convection = self.convection;
        let radius = cell.radius;
        let behind = cell.offset - radius * 0.75;
        let fuel = self.fuel;
        // A deep condensate column takes time to produce precipitation. The
        // leading edge falls from cloud base at a representative terminal speed.
        let depth_at_release = (cell.ascent.height(age - RAIN_DELAY) - base) * convection;
        let rain =
            rain_source(depth_at_release) * smooth((supply + SHOWER_TAIL - age) / 600.0) * fuel;
        let Some(onset) = (rain > 0.0)
            .then(|| cell.ascent.time_at(base + 2700.0 / convection))
            .flatten()
        else {
            return;
        };
        let fall = (super::Front::RAIN_FALL_SPEED * (age - RAIN_DELAY - onset)).max(0.0);
        self.add(
            Condensate::Rain,
            [cell.along, base * 0.73, behind - 0.33 * radius],
            [1.12 * radius, base * 1.5 + 550.0, 1.1 * radius],
            (base - fall).max(-350.0),
            rain,
        );
        // The evaporatively cooled outflow leaves moist fragments in
        // its wake after the main precipitation core has moved on.
        let wake = self.fuel * smooth(fall / 900.0) * smooth((supply + SHOWER_TAIL - age) / 710.0);
        for lane in [-1.0, 0.0, 1.0] {
            let (s, c) = (cell.phase + lane * 2.7 + age / cell.turnover).sin_cos();
            let h = base * (0.76 + 0.29 * s) + 0.13 * cell.depth;
            let width = radius * (0.44 + 0.15 * s);
            self.add(
                Condensate::Cloud,
                [
                    cell.along + lane * radius,
                    h,
                    behind - radius * (1.21 + 0.83 * c),
                ],
                [width, 0.32 * h, width * 0.94],
                0.49 * base,
                rain * 0.35 + wake * (0.21 + 0.17 * c),
            );
        }
    }
}
