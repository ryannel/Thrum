use super::{Cell, Condensate, Parcel, smooth};
use crate::Parameters;
mod margin;
mod precipitation;
mod rain;
mod thermal;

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

/// One feeder, two rolling lanes with scud, three thermal trains with their margins,
/// one continuous anvil, a shower above and below cloud base, three fragments below
/// and a bounded trail of detached outflow cloud.
pub(super) const PER_CELL: usize = 1
    + super::roll::MAX_PARCELS
    + 3 * (thermal::SUPPORTS + margin::LAYERS as usize)
    + 1
    + 2
    + 3
    + precipitation::LAYERS
    + super::outflow::RELEASES;

pub(super) const RAIN_DEPTH: f64 = 2700.0;
const RAIN_RANGE: f64 = 2800.;

pub(super) fn rain_source(depth: f64) -> f64 {
    smooth((depth - RAIN_DEPTH) / RAIN_RANGE)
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
    fn feeder_z(&self, phase: f64) -> f64 {
        self.offset - self.radius * (1.18 + 0.52 * phase.sin())
    }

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
        line.margins();
        line.ice();
        line.shower();
        line.precipitation();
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
        // The shelf represents the joined moist lanes of the gust
        // front. A local lift has no saturated inflow along the line.
        let Some(roll) = cell.roll else { return };
        let r = cell.radius;
        let base = cell.ascent.base;
        let depth = rise * (0.18 + 0.82 * self.convection);
        let wet = smooth(depth / 900.0);
        let feed = self.fuel * wet * smooth((cell.supply + 240.0 - self.age) / 480.0);
        let head = depth.min(cell.depth * (1.75 + cell.organisation));
        // Behind the head the current drops back to the depth of the
        // cold pool. During the ascent the inflow moves a parcel back by
        // its travel time times its speed relative to the front.
        if feed > 0.0 {
            let layer = depth.min(cell.depth);
            let back = layer * cell.inflow() * cell.turnover / r;
            self.out.push(Parcel {
                phase: Condensate::Cloud,
                centre: [
                    cell.along,
                    base + 0.5 * layer,
                    cell.nose - 1.1 * r - 0.5 * back,
                ],
                radii: [1.71 * r, 0.75 * layer, 1.52 * r],
                floor: base,
                concentration: feed,
                incline: [0.0, -0.75 * back],
                spread: None,
                descent: [0.0; 3],
            });
        }
        roll.emit(cell, head, self.age, feed, self.out);
    }

    /// Air lifted at different times arrives at different positions.
    /// The steering integral comes from the same ascent as the height.
    fn drift(&self, path: &super::Ascent, height: f64) -> [f64; 2] {
        let [dt, steering] = path.drift_at(height);
        [
            self.shear[0] * steering,
            self.shear[1] * steering - self.cell.inflow() * dt,
        ]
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
        let z = cell.feeder_z(cell.phase);
        // Discharge of a cylindrical updraft turned into a thin
        // horizontal layer. Equate pi a² w dt to h d(pi R²).
        // Dilution arrests the expansion at the edge of this cell.
        let thickness = cell.radius * ICE_DEPTH;
        // Use the arriving core without the moist fringe of each
        // rising head. The cap has its own turning margin.
        let core = cell
            .ascent
            .radius(cell.core, 0.0, cap - cell.ascent.base)
            .min(cell.radius);
        let growth = core.powi(2) * cell.ascent.arrival_speed() / thickness;
        let start = core + 0.32 * cell.radius;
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
}

#[cfg(test)]
mod tests {
    use super::Condensate;
    use crate::{ColdPool, Front, Parameters, Sounding};

    pub(super) fn active() -> (Front, Parameters) {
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
            tower: None,
        };
        (front, controls)
    }

    #[test]
    fn saturated_air_uses_layer_mean_shear_and_drains_with_the_shower() {
        let (front, _) = active();
        let transit = super::RAIN_DEPTH / Front::RAIN_FALL_SPEED;
        let mut cell = front
            .cells
            .iter()
            .find(|c| c.ascent.cap_time().is_some_and(|t| t + transit < c.supply))
            .expect("deep, long-lived cell")
            .clone();
        let sample = |cell: &super::Cell, age: f64| {
            let mut out = Vec::new();
            super::Emission {
                cell,
                age,
                out: &mut out,
                fuel: 1.0,
                convection: 1.0,
                shear: front.shear,
                cap_wind: front.outflow_velocity(),
            }
            .shower();
            out
        };
        let base = cell.ascent.base;
        let onset = cell.ascent.time_at(base + super::RAIN_DEPTH).unwrap();
        assert_eq!(sample(&cell, onset), []);
        let end = cell.supply + super::SHOWER_TAIL;
        let full = sample(&cell, end - transit);
        let cloud = &full[0];
        let rain = &full[1];
        assert_eq!(cloud.phase, Condensate::Cloud);
        assert_eq!(rain.phase, Condensate::Rain);
        assert!((cloud.centre[1] - cloud.radii[1] - base).abs() < 1e-8);
        let fraction = cloud.centre[1] / cell.ascent.cap;
        for (i, j) in [(0, 0), (2, 1)] {
            let speed = front.shear[j] * fraction - if i == 2 { front.speed } else { 0.0 };
            let root = cloud.centre[i] - cloud.incline[j];
            assert!((root - rain.centre[i]).abs() < 1e-8);
            assert!((2.0 * cloud.incline[j] - speed * transit).abs() < 1e-8);
        }
        let half = sample(&cell, end - 0.5 * transit)[0];
        assert!((half.concentration - 0.5 * cloud.concentration).abs() < 1e-8);
        assert!((half.radii[1] - 0.5 * cloud.radii[1]).abs() < 1e-8);
        assert!((half.centre[1] + half.radii[1] - cloud.centre[1] - cloud.radii[1]).abs() < 1e-8);
        assert_eq!(sample(&cell, end), []);
        let mut pocket = cell.clone();
        pocket.roll = None;
        for dt in [0.1 * transit, 0.01 * transit] {
            let time = end - dt;
            let single = sample(&pocket, time);
            let line = sample(&cell, time);
            assert_eq!(single[1], line[1]);
            assert_eq!(single[0].centre, line[0].centre);
            assert!((single[0].radii[0] * 2. - dt * pocket.inflow()).abs() < 1e-8);
            assert!(single[0].radii[2] < line[0].radii[2]);
        }
        // A shower lasting less than one transit still has a source.
        cell.supply = onset + 10.0;
        let brief = sample(&cell, cell.supply + super::SHOWER_TAIL - 25.0);
        assert_eq!(brief[0].phase, Condensate::Cloud);
        assert!(brief[0].concentration > 0.0 && brief[0].concentration < half.concentration);
        assert_eq!(brief[1].phase, Condensate::Rain);
    }

    #[test]
    fn fresh_thermals_overtake_the_return_flow_and_reset_at_saturation() {
        let (front, _) = active();
        let mut observed = 0;
        for cell in &front.cells {
            let path = &cell.ascent;
            let Some(top) = path.cap_time() else {
                continue;
            };
            let saturation = path.time_at(path.base).expect("crosses the base");
            let period = (2. * cell.core / cell.radius * cell.turnover)
                .max((top - saturation) / f64::from(super::thermal::RISING));
            if top + period > cell.supply || top - saturation <= period {
                continue;
            }
            let heads = |stage| {
                let mut out = Vec::new();
                let mut line = super::Emission {
                    cell,
                    out: &mut out,
                    age: stage,
                    fuel: 1.,
                    convection: 1.,
                    shear: front.shear,
                    cap_wind: front.outflow_velocity(),
                };
                line.thermal(path, cell.core, stage, 0.);
                out
            };
            assert_eq!(heads(saturation), []);
            let first = heads(top);
            let later = heads(top + 0.75 * period);
            // After the two stem sections, each thermal emits the
            // core followed by its circulation, oldest first.
            let following = 2 + super::thermal::PER_HEAD;
            let apex = |v: &[super::Parcel], i: usize| v[i].centre[1] + v[i].radii[1];
            assert!((apex(&first, 2) - path.cap).abs() < 1e-8);
            // The top has been in the shear longer than the bottom.
            let head = &first[2];
            let bottom = head.centre[1] - head.radii[1];
            let [_, lower] = path.drift_at(bottom);
            let [_, upper] = path.drift_at(path.cap);
            let turn = front.shear[0] * (upper - lower);
            assert!(turn > 0.);
            assert!((2. * head.incline[0] - turn).abs() < 1e-8);
            assert!(apex(&later, 2) < apex(&first, 2));
            assert!(later[2].concentration < first[2].concentration);
            assert!(apex(&later, following) > apex(&first, following));
            let next = heads(top + period);
            assert!((apex(&next, following) - path.cap).abs() < 1e-8);
            assert!(apex(&next, following) > apex(&next, 2));
            assert_eq!(later, heads(top + 0.75 * period));
            observed += 1;
        }
        assert!(observed > 0);
    }

    #[test]
    fn the_last_release_clears_the_stem_from_the_base_upward() {
        let (front, _) = active();
        let cell = front
            .cells
            .iter()
            .find(|c| c.ascent.cap_time().is_some_and(|t| t < c.supply))
            .unwrap();
        let path = &cell.ascent;
        let begin = path.time_at(path.base).unwrap();
        let flight = path.cap_time().unwrap();
        let end = cell.supply + super::FADE;
        let last = end - flight;
        let sample = |source: &super::Cell, age: f64| {
            let mut out = Vec::new();
            super::Emission {
                cell: source,
                out: &mut out,
                age,
                fuel: 1.,
                convection: 1.,
                shear: front.shear,
                cap_wind: front.outflow_velocity(),
            }
            .thermal(&source.ascent, source.core, age, 0.);
            out
        };
        // At each flight time the final release should have swept
        // out the stem below it. A cloud remains above that level.
        for fraction in [0.2, 0.4, 0.7] {
            let height = path.base + fraction * (path.cap - path.base);
            let time = last + path.time_at(height).unwrap();
            let parcels = sample(cell, time);
            let stem = &parcels[0];
            assert!((stem.centre[1] - stem.radii[1] - height).abs() < 1e-8);
            assert!(parcels[1].concentration > 0.);
            let mut longer = cell.clone();
            longer.supply += 2. * (flight - begin);
            let held = sample(&longer, time);
            assert!((held[0].centre[1] - held[0].radii[1] - path.base).abs() < 1e-8);
            assert!(held[1].concentration > parcels[1].concentration);
        }
        assert_eq!(sample(cell, end), []);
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
