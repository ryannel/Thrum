//! A shallow convective layer carried by the air on both sides of the line.
//! Its thermals turn over independently of the mechanically lifted storm.
use super::{Condensate, Front, Parcel, random, smooth};
use crate::{Error, State};

const LANES: u32 = 11;
const SITES: usize = (LANES * LANES) as usize;
const HEADS: usize = 3;
const PERIOD: f64 = 36_864.0;

#[derive(Clone, Debug)]
pub(super) struct Supply {
    depth: f64,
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
    parcels: Vec<Parcel>,
}

impl MixedLayer {
    /// Horizontal period in each local axis, metres.
    pub const PERIOD: f64 = PERIOD;
    /// Maximum simultaneous supports in a period, before wrapping.
    pub const MAX_PARCELS: usize = SITES * HEADS;

    /// World origin, metres. The Y component is the common ground datum.
    pub fn origin(&self) -> [f64; 3] {
        self.origin
    }

    /// Condensation height and inversion height above the datum, metres.
    pub fn limits(&self) -> [f64; 2] {
        self.limits
    }

    /// Characteristic upward travel of the fine structure since the weather epoch, metres.
    pub fn rise(&self) -> f64 {
        self.rise
    }

    /// Active supports in local coordinates. Each horizontal centre lies
    /// in [0, PERIOD). The support may extend through a periodic boundary.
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
                point[i] -= PERIOD * ((point[i] - p.centre[i]) / PERIOD).round();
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
        let ascent = &self.cells[0].ascent;
        if !(400.0..=3600.0).contains(&depth) || depth > ascent.cap || !(0.0..=0.04).contains(&flux)
        {
            return Err(Error::Invalid);
        }
        self.supply = None;
        if flux == 0.0 || depth <= ascent.base {
            return Ok(self);
        }
        // Deardorff velocity and convective turnover time. The depth
        // is the inversion of the undisturbed mixed layer. The front
        // can force deeper ascent to the sounding's separate upper cap.
        let velocity = (depth * flux).cbrt();
        let turnover = depth / velocity;
        let fraction = f64::midpoint(ascent.base, depth) / ascent.cap;
        let steering = self.shear.map(|v| v * fraction);
        let separation = PERIOD / f64::from(LANES);
        let mut thermals = Vec::with_capacity(SITES);
        for i in 0..LANES * LANES {
            let rand = |stream: u32| random(self.seed, i as usize, stream + 110);
            let u = (f64::from(i % LANES) + rand(0)) / f64::from(LANES);
            let v = (f64::from(i / LANES) + rand(1)) / f64::from(LANES);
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
                centre: [u * PERIOD, v * PERIOD],
                radius,
                vigour,
                phase: rand(5),
                cycle: turnover * (1.55 + 1.6 * rand(6)),
                offset: [s * radius, c * radius],
            });
        }
        self.supply = Some(Supply {
            depth,
            velocity,
            steering,
            thermals,
        });
        Ok(self)
    }

    pub(super) fn sample_layer(&self, state: &State, layer: &mut MixedLayer) {
        layer.parcels.clear();
        let Some(supply) = &self.supply else {
            layer.origin = [0.0; 3];
            layer.limits = [0.0; 2];
            layer.rise = 0.0;
            return;
        };
        let time = state.time();
        let [nx, nz] = self.normal;
        let [u, v] = supply.steering;
        let [dx, dz] = state.travel();
        let base = self.cells[0].ascent.base;
        let column = supply.depth - base;
        layer.origin = [
            self.origin[0] + dx + (nz * u + nx * v) * time,
            self.origin[1],
            self.origin[2] + dz + (nz * v - nx * u) * time,
        ];
        layer.limits = [base, supply.depth];
        layer.rise = supply.velocity * time;
        let moisture = smooth(column / supply.depth * 2.0) * smooth(state.parameters().coverage);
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
                    (site.centre[j] + side * site.offset[j]).rem_euclid(PERIOD)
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
