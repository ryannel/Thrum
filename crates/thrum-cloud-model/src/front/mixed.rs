//! A shallow convective layer carried by the air on both sides of the line.
//! Its thermals turn over independently of the mechanically lifted storm.
use super::{Condensate, Front, Parcel, random, smooth};
use crate::{Error, State};

const LANES: u32 = 11;
// The shallowest layer has 12,288 / (2.1 × 200) sites per side.
const MAX_LANES: u32 = 29;
const HEADS: usize = 3;
const PERIOD: f64 = 36_864.0;

/// A moist, convecting layer lifted above the surface inversion.
/// Dry air below need not share its humidity or steering wind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElevatedLayer {
    /// Lower edge of the mixed air above the ground datum, metres.
    pub altitude: f64,
    /// Height from that edge to its inversion, metres.
    pub depth: f64,
    /// Temperature minus dew point at the lower edge, kelvins.
    pub deficit: f64,
    /// Kinematic buoyancy flux, m²/s³.
    pub buoyancy: f64,
    /// Mean wind relative to the advected column, local horizontal m/s.
    pub wind: [f64; 2],
}

#[derive(Clone, Debug)]
pub(super) struct Supply {
    limits: [f64; 2],
    period: f64,
    moisture: f64,
    velocity: f64,
    steering: [f64; 2],
    thermals: Vec<Thermal>,
}

#[derive(Clone, Debug)]
struct Thermal {
    centre: [f64; 2],
    radius: f64,
    phase: f64,
    cycle: f64,
    vigour: f64,
    offset: [f64; 2],
}

/// One sample of fair-weather convection in the air surrounding a front.
/// Positions in the horizontal plane repeat at a fixed metric interval.
/// The frame uses the same horizontal axes as the front but travels with
/// the mixed layer, independently of the leading edge of the cold pool.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MixedLayer {
    origin: [f64; 3],
    limits: [f64; 2],
    rise: f64,
    period: f64,
    parcels: Vec<Parcel>,
}

impl MixedLayer {
    /// Maximum horizontal period in each local axis, metres.
    pub const PERIOD: f64 = PERIOD;
    /// Maximum simultaneous supports in a period, before wrapping.
    pub const MAX_PARCELS: usize = (MAX_LANES * MAX_LANES) as usize * HEADS;

    /// World origin, metres. The Y component is the common ground datum.
    pub fn origin(&self) -> [f64; 3] {
        self.origin
    }

    /// Condensation height and inversion height above the datum, metres.
    pub fn limits(&self) -> [f64; 2] {
        self.limits
    }

    /// Horizontal extent of this repeating layer, metres.
    pub fn period(&self) -> f64 {
        self.period
    }

    /// Characteristic upward travel of the fine structure since the weather epoch, metres.
    pub fn rise(&self) -> f64 {
        self.rise
    }

    /// Active supports in local coordinates. Each horizontal centre lies
    /// within one period. The support may extend through a periodic boundary.
    pub fn parcels(&self) -> &[Parcel] {
        &self.parcels
    }

    pub(super) fn concentration(&self, local: [f64; 3]) -> f64 {
        if local[1] <= self.limits[0] || local[1] >= self.limits[1] {
            return 0.0;
        }
        let mut peak = 0.0_f64;
        for p in &self.parcels {
            let mut point = local;
            for i in [0, 2] {
                point[i] -= self.period * ((point[i] - p.centre[i]) / self.period).round();
            }
            peak = peak.max(p.at(point));
        }
        peak
    }
}

impl Front {
    /// Add shallow, thermally driven convection. The mixed depth is in metres
    /// and the kinematic surface buoyancy flux in m²/s³. Zero flux switches
    /// it off. A layer too dry to reach condensation stays clear.
    ///
    /// # Errors
    /// Refuses depths outside 400..=3600 m or above the sounding cap, and
    /// buoyancy fluxes outside 0..=0.04 m²/s³.
    pub fn with_mixed_layer(mut self, depth: f64, flux: f64) -> Result<Self, Error> {
        let base = self.air.base();
        if !(400.0..=3600.0).contains(&depth)
            || depth > self.air.cap
            || !(0.0..=0.04).contains(&flux)
        {
            return Err(Error::Invalid);
        }
        self.supply = None;
        if flux == 0.0 || depth <= base {
            return Ok(self);
        }
        // Deardorff velocity and convective turnover time. The depth
        // is the inversion of the undisturbed mixed layer. The front
        // can force deeper ascent to the sounding's separate upper cap.
        let fraction = f64::midpoint(base, depth) / self.air.cap;
        let steering = self.shear.map(|v| v * fraction);
        Ok(self.convection([base, depth], depth, flux, steering, PERIOD))
    }

    /// Maximum number of simultaneous supports from this source's
    /// mixed layer. Independent of the current heat and humidity.
    #[must_use]
    pub fn mixed_parcel_capacity(&self) -> usize {
        self.supply.as_ref().map_or(0, |s| s.thermals.len() * HEADS)
    }

    /// Mix an elevated layer. Replaces surface mixing and preserves the
    /// independently advected ice and convective line.
    ///
    /// # Errors
    /// Rejects an inverted layer, unsupported wind, humidity, depth or flux.
    pub fn with_elevated_layer(mut self, air: ElevatedLayer) -> Result<Self, Error> {
        let top = air.altitude + air.depth;
        if !(0.0..self.air.cap).contains(&air.altitude)
            || top > self.air.cap
            || !(200.0..=3600.0).contains(&air.depth)
            || !(0.0..=60.0).contains(&air.deficit)
            || !(0.0..=0.04).contains(&air.buoyancy)
            || !air.wind.iter().all(|v| v.abs() <= 60.0)
        {
            return Err(Error::Invalid);
        }
        self.supply = None;
        let base = air.altitude + air.deficit * super::ascent::METRES_PER_K;
        if base >= top || air.buoyancy == 0.0 {
            return Ok(self);
        }
        // Typical cell separation scales with the depth of the overturning air.
        let period = (2.1 * f64::from(LANES) * air.depth).clamp(12288.0, PERIOD);
        Ok(self.convection([base, top], air.depth, air.buoyancy, air.wind, period))
    }

    fn convection(
        mut self,
        limits: [f64; 2],
        depth: f64,
        flux: f64,
        steering: [f64; 2],
        period: f64,
    ) -> Self {
        let velocity = (depth * flux).cbrt();
        let turnover = depth / velocity;
        // A thin elevated layer can fill the full visible domain with
        // smaller, closer thermals. Keep the surface layer on its original
        // spacing. The number of sites is fixed for the life of the source.
        let lanes = if period < PERIOD {
            let ideal = period / (2.1 * depth);
            (LANES..MAX_LANES)
                .find(|&n| f64::from(n) + 0.5 >= ideal)
                .unwrap_or(MAX_LANES)
        } else {
            LANES
        };
        let separation = period / f64::from(lanes);
        let mut thermals = Vec::with_capacity((lanes * lanes) as usize);
        for i in 0..lanes * lanes {
            let rand = |stream: u32| random(self.seed, i as usize, stream + 110);
            let u = (f64::from(i % lanes) + rand(0)) / f64::from(lanes);
            let v = (f64::from(i / lanes) + rand(1)) / f64::from(lanes);
            // Long patches of vigorous turbulent mixing, separated by
            // gaps. Integer modes agree on opposite sides of the torus.
            let tau = std::f64::consts::TAU;
            let plume = (tau * (u + 2.0 * v + random(self.seed, 0, 131))).sin();
            let patch = (tau * (2.0 * u - v + random(self.seed, 0, 132))).cos();
            let vigour =
                (0.50 + 0.22 * plume + 0.17 * patch + 0.65 * (rand(2) - 0.5)).clamp(0.0, 1.0);
            let radius = (depth * (0.39 + 0.68 * rand(3))).min(separation * 0.79);
            let bearing = tau * rand(4);
            let (s, c) = bearing.sin_cos();
            thermals.push(Thermal {
                centre: [u * period, v * period],
                radius,
                vigour,
                phase: rand(5),
                cycle: turnover * (1.55 + 1.6 * rand(6)),
                offset: [s * radius, c * radius],
            });
        }
        self.supply = Some(Supply {
            limits,
            period,
            moisture: smooth((limits[1] - limits[0]) / depth * 2.0),
            velocity,
            steering,
            thermals,
        });
        self
    }

    pub(super) fn sample_layer(&self, state: &State, layer: &mut MixedLayer) {
        layer.parcels.clear();
        let Some(supply) = &self.supply else {
            layer.origin = [0.0; 3];
            layer.limits = [0.0; 2];
            layer.rise = 0.0;
            layer.period = 0.0;
            return;
        };
        let time = state.time();
        let [nx, nz] = self.normal;
        let [u, v] = supply.steering;
        let [dx, dz] = state.travel();
        let [base, top] = supply.limits;
        let column = top - base;
        layer.origin = [
            self.origin[0] + dx + (nz * u + nx * v) * time,
            self.origin[1],
            self.origin[2] + dz + (nz * v - nx * u) * time,
        ];
        layer.limits = supply.limits;
        layer.period = supply.period;
        layer.rise = supply.velocity * time;
        let moisture = supply.moisture * smooth(state.parameters().coverage);
        if moisture == 0.0 {
            return;
        }
        for site in &supply.thermals {
            let fuel = moisture * smooth((site.vigour - 0.09) / 0.67);
            if fuel == 0.0 {
                continue;
            }
            let age = (time / site.cycle + site.phase).rem_euclid(1.0);
            // The common base feeds a spreading shoulder and two offset
            // heads. Let each pulse evaporate fully before the next cycle.
            for (lag, duration, side, aspect, width) in [
                (0.0, 0.96, 0.0, 0.55, 1.22),
                (0.06, 0.77, -0.52, 1.0, 0.82),
                (0.30, 0.67, 0.73, 0.82, 0.69),
            ] {
                let t = (age - lag) / duration;
                let lift = smooth(t / 0.55);
                let visible = lift * smooth((1.0 - t) / 0.35);
                if visible <= 1e-9 {
                    continue;
                }
                let height = column * aspect * (0.36 + 0.64 * site.vigour) * lift;
                if height < 0.001 {
                    continue;
                }
                let r = site.radius * width * (0.48 + 0.52 * lift);
                let [x, z] = std::array::from_fn(|j| {
                    (site.centre[j] + side * site.offset[j]).rem_euclid(supply.period)
                });
                let ry = 0.77 * height;
                layer.parcels.push(Parcel {
                    centre: [x, base + height - ry, z],
                    radii: [r, ry, r * 0.84],
                    floor: base,
                    phase: Condensate::Cloud,
                    spread: None,
                    incline: [0.0; 2],
                    descent: [0.0; 3],
                    concentration: fuel * visible * 0.79,
                });
            }
        }
        debug_assert!(layer.parcels.len() <= MixedLayer::MAX_PARCELS);
    }
}
