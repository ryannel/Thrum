//! Cloud carried out of the sides of each updraft. Integrate the age
//! distribution at the query time, with no simulation history to replay.
use super::{Cell, Condensate, Emission, FADE, Parcel, RAIN_DEPTH, SHOWER_TAIL, smooth};
use crate::front::{
    Ascent,
    ascent::{entrainment, wind_lag},
};

pub(super) const LAYERS: u32 = 4;

struct Plume<'a> {
    path: &'a Ascent,
    core: f64,
    delay: f64,
    side: f64,
}

struct Band {
    rise: f64,
    half: f64,
    arrival: f64,
    speed: f64,
    cloud: f64,
    deficit: f64,
    growth: f64,
    lifetime: f64,
}

/// Velocity in the moving frame. The first term follows the free air.
/// The second is the initial excess momentum of the rising core.
fn wind(cell: &Cell, shear: [f64; 2], core: f64, rise: f64) -> [[f64; 2]; 2] {
    let path = &cell.ascent;
    let altitude = (path.base + rise) / path.cap;
    let lag = wind_lag(entrainment(core), rise) / path.cap;
    [
        [shear[0] * altitude, shear[1] * altitude - cell.advance],
        [-shear[0] * lag, cell.inflow() - shear[1] * lag],
    ]
}

impl Plume<'_> {
    fn bands(&self, cell: &Cell, shear: [f64; 2]) -> impl Iterator<Item = Band> {
        let path = self.path;
        let supply = cell.supply - self.delay;
        let depth = (path.height(supply) - path.base) / f64::from(LAYERS);
        (0..LAYERS).filter_map(move |i| {
            if depth <= 0. || cell.inflow() <= 0. {
                return None;
            }
            let rise = (f64::from(i) + 0.5) * depth;
            let (arrival, speed, [cloud, deficit]) = path.margin(path.base + rise)?;
            if cloud <= 0. || speed <= 0. {
                return None;
            }
            // The mixed cross section grows as (1+k t)². Solve for
            // complete evaporation, or stop following the coherent
            // eddy when it contains as much new air as original air.
            let [_, [x, z]] = wind(cell, shear, self.core, rise);
            let growth = 0.5 * entrainment(self.core) * speed.hypot(x.hypot(z));
            let ratio = if cloud >= deficit {
                1.
            } else {
                cloud / deficit
            };
            let lifetime =
                (((1. + ratio).sqrt() - 1.) / growth).min(supply + SHOWER_TAIL - arrival);
            let half = depth.min(rise).min(depth * f64::from(LAYERS) - rise);
            Some(Band {
                rise,
                half,
                arrival,
                speed,
                cloud,
                deficit,
                growth,
                lifetime,
            })
        })
    }

    fn origin(&self, cell: &Cell) -> [f64; 2] {
        [
            cell.along + self.side * cell.radius,
            cell.feeder_z(cell.phase + self.side * 3.47),
        ]
    }
}

#[derive(Default)]
struct Moments {
    mass: f64,
    area: f64,
    time: f64,
    carry: f64,
    first: [f64; 2],
    second: [f64; 2],
}

impl Band {
    // At a fixed height the water in one release is quadratic until
    // exhausted. Split at the start of the cubic supply taper. Four
    // Gauss points integrate mass, age and mixed area exactly on each
    // side, and approximate the rational momentum terms.
    fn integrate(
        &self,
        age: f64,
        last: f64,
        crossing: f64,
        wind: [[f64; 2]; 2],
    ) -> Option<Moments> {
        const NODES: [(f64, f64); 4] = [
            (-0.861_136_311_594_052_6, 0.347_854_845_137_453_85),
            (-0.339_981_043_584_856_26, 0.652_145_154_862_546_1),
            (0.339_981_043_584_856_26, 0.652_145_154_862_546_1),
            (0.861_136_311_594_052_6, 0.347_854_845_137_453_85),
        ];
        let young = (age - last).max(0.);
        let old = age.min(self.lifetime);
        if old <= young {
            return None;
        }
        let split = (age - last + crossing).clamp(young, old);
        let mut m = Moments::default();
        for (start, end) in [(young, split), (split, old)] {
            if start >= end {
                continue;
            }
            let half = 0.5 * (end - start);
            for (p, g) in NODES {
                let t = start + (1. + p) * half;
                let scale = 1. + self.growth * t;
                let area = scale * scale;
                let flux = smooth((last - age + t) / crossing);
                let mass = half * g * flux * (self.cloud - (area - 1.) * self.deficit).max(0.);
                // Relative speed dilutes as 1/area. Its integral is t/scale.
                let carry = t / scale;
                m.mass += mass;
                m.area += mass * area;
                m.time += mass * t;
                m.carry += mass * carry;
                let moments = m.first.iter_mut().zip(&mut m.second);
                for ((first, second), (free, lag)) in moments.zip(wind[0].iter().zip(&wind[1])) {
                    let shift = free * t + lag * carry;
                    *first += mass * shift;
                    *second += mass * shift * shift;
                }
            }
        }
        (m.mass > 0.).then_some(m)
    }
}

impl Cell {
    fn plumes(&self) -> impl Iterator<Item = Plume<'_>> {
        std::iter::once(Plume {
            path: &self.ascent,
            core: self.core,
            delay: 0.,
            side: 0.,
        })
        .chain(self.flanks.iter().map(|f| Plume {
            path: &f.ascent,
            core: f.core,
            delay: f.delay * self.turnover,
            side: f.side,
        }))
    }

    pub(in crate::front) fn bound_margins(
        &self,
        shear: [f64; 2],
        lo: &mut [f64; 3],
        hi: &mut [f64; 3],
    ) {
        for plume in self.plumes() {
            let origin = plume.origin(self);
            for band in plume.bands(self, shear) {
                let top = band.rise + band.half;
                let [dt, s] = plume.path.drift_at(plume.path.base + top);
                // Between the base and upper tip both wind profiles
                // vary monotonically. A release always travels between
                // the ambient and initial speeds at its own height.
                let bounds = [0., top].map(|h| wind(self, shear, plume.core, h));
                let width = (plume.core
                    + 0.18 * self.radius
                    + 0.5 * plume.core * entrainment(plume.core) * band.rise)
                    .min(self.radius);
                for (i, j) in [0, 2].into_iter().enumerate() {
                    let mut a: f64 = 0.;
                    let mut b: f64 = 0.;
                    let mut speed: f64 = 0.;
                    let scale = 1. + band.growth * band.lifetime;
                    for [v, u] in bounds {
                        let fast = v[i] + u[i];
                        let slow = v[i] + u[i] / scale;
                        a = a.min(fast).min(slow);
                        b = b.max(fast).max(slow);
                        speed = speed
                            .max(fast.abs())
                            .max((v[i] + u[i] / (scale * scale)).abs());
                    }
                    // The speed bounds the rate at which positions separate.
                    // The age variance is at most lifetime²/4.
                    let reach = band.lifetime * speed;
                    let radius = (width.powi(2) * scale.powi(2) + 7. / 4. * reach * reach).sqrt();
                    // Above the base, the steering speed is at least the
                    // fraction base/cap of a following wind.
                    let rear = if i == 1 {
                        (self.inflow() - shear[i].max(0.) * plume.path.base / plume.path.cap)
                            .max(0.)
                            * dt
                    } else {
                        0.
                    };
                    lo[j] = lo[j].min(
                        origin[i] + (shear[i] * s).min(0.) - rear + a * band.lifetime - radius,
                    );
                    hi[j] =
                        hi[j].max(origin[i] + (shear[i] * s).max(0.) + b * band.lifetime + radius);
                }
            }
        }
    }
}

impl Emission<'_> {
    pub(super) fn margins(&mut self) {
        let cell = self.cell;
        if self.convection <= 0. || self.age >= cell.supply + SHOWER_TAIL || cell.inflow() <= 0. {
            return;
        }
        let tail = smooth(
            (cell.supply + SHOWER_TAIL - self.age) / (RAIN_DEPTH / crate::Front::RAIN_FALL_SPEED),
        );
        for plume in cell.plumes() {
            let path = plume.path;
            let stage = self.age - plume.delay;
            let reach = (path.height(stage) - path.base) * self.convection;
            if reach <= 0. {
                continue;
            }
            let duration = cell.supply - plume.delay;
            let last = duration + FADE - path.travel_time().min(duration);
            let crossing = (2. * plume.core / cell.inflow()).min(last);
            let origin = plume.origin(cell);
            let start = path.time_at(path.base).expect("rising above saturation");
            let held = cell.moist_reach(stage - start);
            if held <= 0. {
                continue;
            }
            for band in plume.bands(cell, self.shear) {
                let rise = band.rise * self.convection;
                let half = (band.half * self.convection).min(reach - rise);
                if half <= 0. {
                    continue;
                }
                let Some(m) = band.integrate(
                    stage - band.arrival,
                    last,
                    crossing,
                    wind(cell, self.shear, plume.core, rise),
                ) else {
                    continue;
                };
                let tip = |h: f64| {
                    let drift = self.drift(path, path.base + h);
                    let [v, u] = wind(cell, self.shear, plume.core, h);
                    std::array::from_fn::<_, 2, _>(|i| {
                        origin[i] + drift[i] + (v[i] * m.time + u[i] * m.carry) / m.mass
                    })
                };
                let a = tip(rise - half);
                let b = tip(rise + half);
                let width = path
                    .radius(plume.core, 0.18 * cell.radius, rise)
                    .min(cell.radius)
                    .min(held);
                let inner = path.radius(plume.core, 0., rise).min(width);
                // The coherent wake contains the air released over
                // one residence time, expanded by mixing. Use the
                // occupied area at full supply for its width. The
                // finite start and stop act through the water integral
                // so a vanishing release cannot keep a dense centre.
                let renewal = entrainment(plume.core) * band.speed * self.convection;
                let active = inner.powi(2) * renewal * band.lifetime * (m.area / m.mass);
                // A parabolic ellipsoid has axis variance radius²/7.
                // Keep the integrated release as the wake spreads.
                let [rx, rz] = std::array::from_fn(|i| {
                    let variance = (m.second[i] / m.mass - (m.first[i] / m.mass).powi(2)).max(0.);
                    (active + 7. * variance).sqrt().min(held)
                });
                let flux = renewal * m.mass / crate::Front::CLOUD_WATER;
                let fraction = (flux * (inner / rx) * (inner / rz)).min(1.);
                self.out.push(Parcel {
                    phase: Condensate::Cloud,
                    centre: [
                        f64::midpoint(a[0], b[0]),
                        path.base + rise,
                        f64::midpoint(a[1], b[1]),
                    ],
                    incline: [0.5 * (b[0] - a[0]), 0.5 * (b[1] - a[1])],
                    radii: [rx, half, rz],
                    floor: path.base,
                    concentration: self.fuel * fraction * tail * smooth(reach / 1200.),
                    spread: None,
                    descent: [0.; 3],
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Band, Emission, SHOWER_TAIL};

    #[test]
    fn integrated_moisture_and_motion_match_individual_releases() {
        let band = Band {
            rise: 2000.,
            half: 500.,
            arrival: 100.,
            speed: 10.,
            cloud: 0.0009,
            deficit: 0.00055,
            growth: 0.001,
            lifetime: 410.,
        };
        let wind = [[-21., -4.], [7., 9.]];
        let last = 640.;
        let width = 180.;
        assert!(band.integrate(0., last, width, wind).is_none());
        assert!(
            band.integrate(last + band.lifetime, last, width, wind)
                .is_none()
        );
        for age in [55., 480., 610., 731., 1010.] {
            let m = band.integrate(age, last, width, wind).unwrap();
            let young = (age - last).max(0.);
            let old = age.min(band.lifetime);
            let n = 8192;
            let dt = old / f64::from(n);
            let mut position = [0.; 2];
            let mut mass = 0.;
            let mut area = 0.;
            let mut centre = [0.; 2];
            let mut square = [0.; 2];
            for i in 0..n {
                let t = (f64::from(i) + 0.5) * dt;
                let dilution = (1. + band.growth * t).powi(2);
                for j in 0..2 {
                    position[j] += dt * (wind[0][j] + wind[1][j] / dilution);
                }
                let flux = crate::smooth((last - (age - t)) / width);
                let q = dt * flux * (band.cloud - (dilution - 1.) * band.deficit);
                mass += q;
                area += q * dilution;
                for j in 0..2 {
                    let midpoint = position[j] - 0.5 * dt * (wind[0][j] + wind[1][j] / dilution);
                    centre[j] += q * midpoint;
                    square[j] += q * midpoint * midpoint;
                }
            }
            assert!(m.time >= young * m.mass && m.time <= old * m.mass);
            assert!((m.mass - mass).abs() < 1e-8 && (m.area - area).abs() < 1e-8);
            for j in 0..2 {
                let shift = (wind[0][j] * m.time + wind[1][j] * m.carry) / m.mass;
                assert!((shift - centre[j] / mass).abs() < 0.01);
                let radius = (m.second[j] / m.mass - (m.first[j] / m.mass).powi(2)).sqrt();
                let resolved = (square[j] / mass - (centre[j] / mass).powi(2)).sqrt();
                assert!((radius - resolved).abs() < 0.01);
            }
        }
    }

    #[test]
    fn a_margin_follows_its_feeder_and_outlasts_the_last_launch() {
        let (front, _) = super::super::tests::active();
        let cell = front
            .cells
            .iter()
            .find(|c| c.ascent.cap_time().is_some_and(|t| t < c.supply))
            .unwrap();
        let sample = |age, convection| {
            let mut out = Vec::new();
            Emission {
                cell,
                age,
                out: &mut out,
                fuel: 1.,
                convection,
                shear: front.shear,
                cap_wind: front.outflow_velocity(),
            }
            .margins();
            out
        };
        let mut events = 0;
        for plume in cell.plumes() {
            for band in plume.bands(cell, front.shear) {
                let time = plume.delay + band.arrival;
                let y = plume.path.base + band.rise;
                let mass = |age| {
                    sample(age, 1.)
                        .into_iter()
                        .filter(|p| (p.centre[1] - y).abs() < 1e-8)
                        .map(|p| p.concentration)
                        .sum::<f64>()
                };
                let before = mass(time - 1e-5);
                let after = mass(time + 1e-5);
                assert!((after - before).abs() < 1e-5);
                assert!(mass(time + 1.) > 0.);
                events += 1;
            }
        }
        assert!(events >= 4);
        let last = cell.supply + super::FADE - cell.ascent.travel_time();
        assert_ne!(sample(last + 1., 1.), []);
        assert_eq!(sample(last + 1., 0.), []);
        assert_eq!(sample(cell.supply + SHOWER_TAIL, 1.), []);
    }
}
