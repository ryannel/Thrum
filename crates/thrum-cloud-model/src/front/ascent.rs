use super::Sounding;

/// Relative cooling of 8 K per kilometre up to saturation.
pub(super) const METRES_PER_K: f64 = 125.0;

/// Fraction of the core exchanged for ambient air per metre of travel.
pub(super) fn entrainment(radius: f64) -> f64 {
    0.25 / radius
}

pub(super) fn wind_lag(mixing: f64, rise: f64) -> f64 {
    (1.0 - 0.7) * -(-mixing * rise).exp_m1() / mixing
}

#[derive(Clone, Debug)]
pub(super) struct Ascent {
    pub(super) base: f64,
    pub(super) cap: f64,
    // Speed at saturation. Remains zero when lift fails beneath it.
    base_speed: f64,
    // Travel time from ground to the centreline height in metres.
    path: Vec<Level>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Level {
    // Condensed water and the mass a volume of ambient air can evaporate.
    water: [f64; 2],
    speed_sq: f64,
    time: f64,
    height: f64,
    // Time integral of the updraft response to unit vertical shear.
    steering: f64,
}

impl Ascent {
    pub(super) fn solve(air: Sounding, lift: f64, core: f64) -> Self {
        // Dry parcel cooling relative to its dew point is about 8 K/km.
        // On saturation latent heating reduces the lapse rate. Assume a
        // fixed moist rate here, and mix out the anomaly over a finite depth.
        let base = air.base();
        // A narrow updraft mixes in a larger fraction of its surroundings
        // per metre. Approximate the evaporative cooling of that air from
        // the humidity deficit. These are closure coefficients, not a
        // resolved cloud microphysics or moisture budget.
        let mixing = entrainment(core);
        let cooling = 0.22 * (air.temperature - air.dew_point);
        let mut anomaly = 0.0;
        let mut water = super::moisture::Supply::new(air);
        let mut path = vec![Level {
            speed_sq: lift * lift,
            ..Level::default()
        }];
        let mut base_speed = if base == 0.0 { lift } else { 0.0 };
        let mut steering = 0.0;
        let mut w = lift;
        let mut elapsed = 0.0;
        let mut height = 0.0;
        while height < air.cap && w > 0.0 {
            // End one step exactly at saturation.
            let ceiling = if height < base {
                base.min(air.cap)
            } else {
                air.cap
            };
            let dz = (ceiling - height).min(100.0);
            let z = height + 0.5 * dz;
            let ambient = 273.15 + air.temperature - air.lapse_rate * z * 0.001;
            // Solve dT'/dz = lapse difference - mixing * (T' + cooling)
            // analytically in each layer. Evaluate buoyancy at the midpoint.
            let loss = if z < base {
                0.0098
            } else {
                0.0058 + mixing * cooling
            };
            let source = (air.lapse_rate * 0.001 - loss) / mixing;
            let mixed = -(-0.5 * dz * mixing).exp_m1();
            let starting_anomaly = anomaly;
            let mid = anomaly + (source - anomaly) * mixed;
            anomaly = mid + (source - mid) * mixed;
            let buoyancy = 9.81 * mid / ambient;
            // Integrate w dw/dz = buoyancy - drag. Terminate within the step
            // if the warm air runs out of kinetic energy below condensation.
            let delta = 2.0 * dz * (buoyancy - w * w * (1.0 / 5500.0 + 0.42 * mixing));
            let next = (w * w + delta).max(0.0).sqrt();
            let span = if next > 0.0 { dz } else { dz * w * w / -delta };
            let dt = 2.0 * span / (w + next);
            // Within one step acceleration is constant. The time mean
            // of h(t)=h0+w0*t+a*t²/2 is h0+dt*(2*w0+w1)/6.
            let mean = height + dt * (2.0 * w + next) / 6.0;
            // Saturated air retains some of its incoming momentum.
            // In metres of the wind profile, the lag from ambient
            // solves dL/dz = 1 - pressure response - mixing * L.
            let rise = (mean - base).max(0.0);
            let lag = wind_lag(mixing, rise);
            steering += dt * (mean - lag) / air.cap;
            if height < base && height + span >= base {
                base_speed = next;
            }
            height += span;
            elapsed += dt;
            let lapse = air.lapse_rate * 0.001;
            let env = 273.15 + air.temperature - lapse * height;
            // At a stall only a fraction of this layer was traversed.
            let fraction = -(-mixing * span).exp_m1();
            let exchange = (height > base).then_some(fraction);
            path.push(Level {
                water: water.rise(
                    env,
                    starting_anomaly + (source - starting_anomaly) * fraction,
                    lapse,
                    [span, dt],
                    exchange,
                ),
                speed_sq: next * next,
                time: elapsed,
                height,
                steering,
            });
            w = next;
            if next == 0.0 {
                break;
            }
        }
        Self {
            base,
            cap: air.cap,
            base_speed,
            path,
        }
    }

    pub(super) fn height(&self, age: f64) -> f64 {
        let i = self.path.partition_point(|level| level.time < age);
        if i == 0 {
            return 0.0;
        }
        let start = self.path[i - 1];
        self.path.get(i).map_or(start.height, |end| {
            start.height
                + (end.height - start.height) * (age - start.time) / (end.time - start.time)
        })
    }

    fn level(&self, elevation: f64) -> Option<Level> {
        let i = self.path.partition_point(|p| p.height < elevation);
        let end = *self.path.get(i)?;
        if i == 0 {
            return Some(end);
        }
        let start = self.path[i - 1];
        let f = (elevation - start.height) / (end.height - start.height);
        Some(Level {
            water: std::array::from_fn(|i| start.water[i] + f * (end.water[i] - start.water[i])),
            speed_sq: start.speed_sq + f * (end.speed_sq - start.speed_sq),
            height: elevation,
            time: start.time + f * (end.time - start.time),
            steering: start.steering + f * (end.steering - start.steering),
        })
    }

    pub(super) fn margin(&self, elevation: f64) -> Option<(f64, f64, [f64; 2])> {
        self.level(elevation)
            .map(|p| (p.time, p.speed_sq.sqrt(), p.water))
    }

    pub(super) fn arrival_speed(&self) -> f64 {
        self.top().speed_sq.sqrt()
    }

    /// The mixed envelope at constant speed bounds the radius. When
    /// rising faster, preserve its volume flux (area times speed).
    /// The table stores squared speed because it is linear in height
    /// over a constant-acceleration step, including the final stall.
    pub(super) fn radius(&self, core: f64, fringe: f64, rise: f64) -> f64 {
        let mixed = core + fringe + 0.5 * core * entrainment(core) * rise;
        let level = self.level(self.base + rise).unwrap_or_else(|| self.top());
        let speed = level.speed_sq.max(0.0).sqrt();
        if self.base_speed > 0.0 && speed > self.base_speed {
            mixed * (self.base_speed / speed).sqrt()
        } else {
            mixed
        }
    }

    pub(super) fn time_at(&self, elevation: f64) -> Option<f64> {
        Some(self.level(elevation)?.time)
    }

    /// Time and wind integral from the condensation level. The support
    /// stays attached to its feeder even when a cloud has a high base.
    pub(super) fn drift_at(&self, elevation: f64) -> [f64; 2] {
        let top = self.level(elevation).unwrap_or_else(|| self.top());
        let base = self.level(self.base).unwrap_or_else(|| self.top());
        [
            (top.time - base.time).max(0.0),
            (top.steering - base.steering).max(0.0),
        ]
    }

    fn top(&self) -> Level {
        *self.path.last().expect("ascent includes the surface")
    }

    /// Time to the inversion or to the point where lift runs out.
    pub(super) fn travel_time(&self) -> f64 {
        self.top().time
    }

    pub(super) fn cap_time(&self) -> Option<f64> {
        let top = self.top();
        (top.height >= self.cap).then_some(top.time)
    }
}

#[cfg(test)]
mod tests {
    use super::{Ascent, Sounding, entrainment};

    fn storm() -> Sounding {
        Sounding {
            temperature: 25.0,
            dew_point: 19.0,
            lapse_rate: 7.6,
            cap: 10200.0,
            shear: [13.0, -4.0],
        }
    }

    #[test]
    fn entraining_wind_follows_the_parcel_below_the_ambient_shear() {
        let air = storm();
        let core = 1600.;
        let path = Ascent::solve(air, 17., core);
        let mut u = path.base / air.cap;
        let mut distance = 0.0;
        let mut ambient = 0.0;
        let mut time = 0.;
        // Integrate momentum and position directly along the ascent.
        // Resolve even the last step where the vertical speed changes.
        for pair in path.path.windows(2).filter(|p| p[0].height >= path.base) {
            let (a, b) = (pair[0], pair[1]);
            let n = 256;
            let dt = (b.time - a.time) / f64::from(n);
            let mut height = a.height;
            for k in 0..n {
                let t = (f64::from(k) + 0.5) / f64::from(n);
                let dz = dt * ((1.0 - t) * a.speed_sq.sqrt() + t * b.speed_sq.sqrt());
                let wind = (height + 0.5 * dz) / air.cap;
                let du = dz * (entrainment(core) * (wind - u) + 0.7 / air.cap);
                distance += dt * (u + 0.5 * du);
                ambient += dt * wind;
                u += du;
                height += dz;
                time += dt;
            }
        }
        let [travel, shear] = path.drift_at(air.cap);
        assert!(path.cap_time().is_some());
        assert!((travel - time).abs() < 1e-7);
        assert!(distance > time * path.base / air.cap && distance < ambient);
        assert!((distance - shear).abs() < 0.01);
    }

    #[test]
    fn a_faster_updraft_carries_the_mixed_flux_in_a_narrower_core() {
        let core = 1600.;
        let path = Ascent::solve(storm(), 17., core);
        let launch = path.level(path.base).unwrap().speed_sq.sqrt();
        let mut faster = false;
        let mut slower = false;
        for pair in path.path.windows(2).filter(|p| p[0].height >= path.base) {
            let (a, b) = (pair[0], pair[1]);
            let rise = f64::midpoint(a.height, b.height) - path.base;
            let speed = f64::midpoint(a.speed_sq, b.speed_sq).sqrt();
            let mixed = core + 0.125 * rise;
            let r = path.radius(core, 0., rise);
            if speed > launch {
                faster = true;
                assert!(r < mixed);
                assert!((r.powi(2) * speed / (mixed.powi(2) * launch) - 1.).abs() < 1e-12);
            } else {
                slower = true;
                assert!((r - mixed).abs() < 1e-9);
            }
        }
        assert!(faster && slower);
        let weak = Ascent::solve(
            Sounding {
                lapse_rate: 2.,
                dew_point: 25.,
                ..storm()
            },
            8.,
            core,
        );
        let height = weak.height(weak.travel_time());
        assert!(weak.cap_time().is_none() && height > weak.base);
        assert!((weak.radius(core, 0., height) - (core + 0.125 * height)).abs() < 1e-9);
    }
}
