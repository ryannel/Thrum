use super::{Cell, Condensate, Parcel, smooth};
use crate::Parameters;

/// Time from the onset of deep convection to falling precipitation.
pub(super) const RAIN_DELAY: f64 = 200.0;
/// Time after supply ends until the last rising heads have evaporated.
pub(super) const FADE: f64 = 260.0;
/// Time after the supply ends for the last shower to evaporate.
pub(super) const SHOWER_TAIL: f64 = 490.0;
/// Upper bound on the time a parcel of ice travels in the cap wind.
pub(super) const ICE_TRAVEL: f64 = 720.0;
/// Effective depth of the outflow in units of feeder radius.
pub(super) const ICE_DEPTH: f64 = 0.46;

/// One feeder, two rolling lanes with scud, three rising thermals,
/// one continuous anvil, one shower, three fragments below
/// and a bounded trail of detached outflow cloud.
pub(super) const PER_CELL: usize =
    1 + super::roll::MAX_PARCELS + 3 * 5 + 1 + 1 + 3 + super::outflow::RELEASES;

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
    cap_wind: [f64; 2],
}

impl Cell {
    pub(super) fn emit(
        &self,
        time: f64,
        shear: [f64; 2],
        cap_wind: [f64; 2],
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
            cap_wind,
        };
        line.gust(rise);
        // Pulses grow out of the same pool. A wider feeder or weaker
        // lift lengthens the interval between ascending heads.
        line.thermal(&self.ascent, self.core, age, 0.0);
        for flank in &self.flanks {
            line.thermal(
                &flank.ascent,
                flank.core,
                age - flank.delay * self.turnover,
                flank.side,
            );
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
                spread: None,
                incline: [0.0; 2],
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
        cell.roll.emit(cell, head, self.age, feed, self.out);
    }

    /// Air lifted at different times arrives at different positions.
    /// The steering integral comes from the same ascent as the height.
    fn drift(&self, path: &super::Ascent, height: f64) -> [f64; 2] {
        let [dt, steering] = path.drift_at(height);
        [
            self.shear[0] * steering,
            self.shear[1] * steering - self.cell.inflow * dt,
        ]
    }

    fn feeder_z(&self, phase: f64) -> f64 {
        self.cell.offset - self.cell.radius * (1.18 + 0.52 * phase.sin())
    }

    fn thermal(&mut self, path: &super::Ascent, core: f64, stage: f64, side: f64) {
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
        // The cloud contains the rising core and a margin of air
        // exchanged with the feeder. The ascending head runs above
        // the narrower neck where the surroundings mix in.
        let width = (core + 0.18 * r + 0.045 * reach).min(r);
        let x = cell.along + side * r;
        let z = self.feeder_z(phase);
        // Fit a secant of the wind path over each overlapping stem.
        // Narrow, slow flanks can travel many radii in a single tier.
        // Carry the entire section with the flow, including its neck.
        for (low, high, weight) in [(0.0, 0.64, 1.28), (0.31, 1.0, 0.97)] {
            let bottom = base + low * reach;
            let top = base + high * reach;
            let [ax, az] = self.drift(path, bottom);
            let [bx, bz] = self.drift(path, top);
            let root = width * weight;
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
                concentration: strength * smooth(remaining / 400.0),
            });
        }
        let head = (0.36 * reach).min(width);
        // The main head rises along the path. Condensate curls out
        // and back down on the two opposite flanks. Sample the roll
        // at two different ages about a fixed horizontal axis.
        let spin = stage / cell.turnover;
        for (sign, lag) in [(0.0, 0.0), (-1.0, 0.0), (1.0, 2.1)] {
            let edge = f64::abs(sign);
            let (s, c) = (phase + lag + spin).sin_cos();
            let lateral = sign * head * (0.81 + 0.26 * s);
            let radius = head * (1.0 - edge * (0.46 + 0.11 * c));
            let height = base + reach - head * (0.82 + edge * (0.59 - 0.57 * c));
            let [dx, dz] = self.drift(path, height);
            let (along, across) = phase.sin_cos();
            self.add(
                Condensate::Cloud,
                [x + dx + lateral * along, height, z + dz + lateral * across],
                [radius, 0.92 * radius, radius],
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
        // Intersect the interval that reached the cap with ice still
        // aloft. After cutoff the whole plume trails behind the storm.
        let oldest = (self.age - arrival).min(ICE_TRAVEL);
        let youngest = (self.age - cell.supply - FADE).max(0.0);
        let duration = oldest - youngest;
        if duration <= 0.0 {
            return;
        }
        let amount = cell.frozen_cap
            * smooth(duration / (2.0 * cell.turnover))
            * self.fuel
            * smooth((self.convection - 0.78) / 0.22);
        if amount <= 0.0 {
            return;
        }
        let cap = cell.ascent.cap;
        let [dx, dz] = self.drift(&cell.ascent, cap);
        let [u, v] = self.cap_wind;
        let z = self.feeder_z(cell.phase);
        // Discharge of a cylindrical updraft turned into a thin
        // horizontal layer. Equate pi a² w dt to h d(pi R²).
        // Dilution arrests the expansion at the edge of this cell.
        let thickness = cell.radius * ICE_DEPTH;
        let growth = cell.core.powi(2) * cell.ascent.arrival_speed / thickness;
        let start = cell.core + 0.32 * cell.radius;
        let area = |age: f64| (start * start + growth * age).min((2.45 * cell.radius).powi(2));
        let end = area(oldest);
        let width = end.sqrt();
        let half = 0.5 * thickness * (1.0 - 0.4 * youngest / ICE_TRAVEL);
        let drift = f64::midpoint(youngest, oldest);
        let travel = [u * duration, v * duration];
        // An age gradient is unresolved in a nearly stationary plume.
        let aspect = (travel[0].powi(2) + travel[1].powi(2)) / end;
        let density = |age: f64| 0.97 - 0.65 * age / ICE_TRAVEL;
        let dilution = (1.0 - density(oldest) / density(youngest)) * aspect / (1.0 + aspect);
        self.out.push(Parcel {
            phase: Condensate::Ice,
            centre: [cell.along + dx + u * drift, cap - half, z + dz + v * drift],
            radii: [width, half, 0.85 * width],
            incline: [0.0; 2],
            descent: [0.0; 3],
            spread: Some(super::IceSpread {
                travel,
                area_ratio: area(youngest) / end,
                dilution,
            }),
            floor: cell.ascent.base,
            concentration: amount * density(youngest),
        });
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

#[cfg(test)]
mod tests {
    use super::Condensate;
    use crate::{ColdPool, Front, Parameters, Sounding};

    fn active() -> (Front, Parameters) {
        let front = Front::new(
            73,
            Sounding {
                temperature: 25.0,
                dew_point: 19.0,
                lapse_rate: 7.6,
                cap: 10200.0,
                shear: [14.0, -4.0],
            },
            ColdPool {
                origin: [0.0; 3],
                direction: [0.0, 1.0],
                depth: 1200.0,
                deficit: 7.0,
            },
        )
        .unwrap();
        let controls = Parameters {
            coverage: 0.91,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
        };
        (front, controls)
    }

    #[test]
    fn the_last_ice_follows_the_cap_wind_as_the_boundary_runs_ahead() {
        let (front, controls) = active();
        let cell = front
            .cells
            .iter()
            .find(|c| c.ascent.cap_time().is_some_and(|t| t < c.supply))
            .unwrap();
        let outflow = |offset: f64| {
            let time = cell.start + cell.supply + super::FADE + offset;
            let mut list = Vec::new();
            cell.emit(
                time,
                front.shear,
                front.outflow_velocity(),
                controls,
                &mut list,
            );
            list.into_iter()
                .filter(|p| p.phase == Condensate::Ice)
                .collect::<Vec<_>>()
        };
        let early = outflow(10.0);
        let later = outflow(11.0);
        let p = early.first().unwrap();
        let q = later.first().unwrap();
        assert_eq!(early.len(), 1);
        let first = |p: &super::Parcel| {
            let [x, z] = p.spread.unwrap().travel;
            [p.centre[0] - 0.5 * x, p.centre[2] - 0.5 * z]
        };
        let [x, z] = first(p);
        let [u, v] = first(q);
        assert!((u - x - front.shear[0]).abs() < 1e-8);
        assert!((v - z + front.speed - front.shear[1]).abs() < 1e-8);
        assert!((p.centre[1] + p.radii[1] - cell.ascent.cap).abs() < 1e-8);
        let spread = p.spread.unwrap();
        assert!(spread.area_ratio < 1.0);
        // No holes or separate intensity peaks between adjacent ages.
        for i in 0..=64 {
            let t = f64::from(i) / 64.0;
            let at = [
                x + t * spread.travel[0],
                p.centre[1],
                z + t * spread.travel[1],
            ];
            let expected = p.concentration * (1.0 - t * spread.dilution);
            assert!((p.at(at) - expected).abs() < 1e-8);
        }
        assert_eq!(outflow(super::ICE_TRAVEL + 0.001), []);
    }

    #[test]
    fn flank_thermals_follow_their_own_lift_and_steering() {
        let (front, controls) = active();
        let mut parcels = Vec::new();
        let mut turned = 0;
        let mut stalled = 0;
        for cell in &front.cells {
            // Compare at the same age since release, independent of the lag.
            let stage = 620.0;
            let central = cell.ascent.height(stage);
            for edge in &cell.flanks {
                let top = edge.ascent.height(stage);
                let reach = top - edge.ascent.base;
                if reach <= 0.0 || central - top < 100.0 {
                    continue;
                }
                let time = cell.start + edge.delay * cell.turnover + stage;
                if time >= cell.start + cell.supply {
                    continue;
                }
                let [_, steering] = edge.ascent.drift_at(top);
                let [_, main] = cell.ascent.drift_at(top);
                let from = cell.along + edge.side * cell.radius;
                let x = from + front.shear[0] * steering;
                if (steering - main).abs() < 1.0 {
                    continue;
                }
                parcels.clear();
                cell.emit(
                    time,
                    front.shear,
                    front.outflow_velocity(),
                    controls,
                    &mut parcels,
                );
                let stem = parcels
                    .iter()
                    .find(|p| {
                        p.phase == Condensate::Cloud
                            && (p.centre[0] + p.incline[0] - x).abs() < 1e-6
                            && (p.centre[1] + p.radii[1] - top).abs() < 1e-6
                    })
                    .expect("inclined stem reaches the flank's own destination");
                for v in [-0.5, 0.0, 0.5] {
                    let axis = [
                        stem.centre[0] + v * stem.incline[0],
                        stem.centre[1] + v * stem.radii[1],
                        stem.centre[2] + v * stem.incline[1],
                    ];
                    let expected = stem.concentration * (1.0 - v * v);
                    assert!((stem.at(axis) - expected).abs() < 1e-9);
                }
                if cell.ascent.cap_time().is_some() && edge.ascent.cap_time().is_none() {
                    stalled += 1;
                }
                turned += 1;
            }
        }
        assert!(
            turned > 1 && stalled > 0,
            "turned={turned}, stalled={stalled}"
        );
    }
}
