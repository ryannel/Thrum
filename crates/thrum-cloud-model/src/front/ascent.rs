use super::Sounding;

/// Relative cooling of 8 K per kilometre up to saturation.
pub(super) const METRES_PER_K: f64 = 125.0;

/// Fraction of the core exchanged for ambient air per metre of travel.
pub(super) fn entrainment(radius: f64) -> f64 {
    0.25 / radius
}

#[derive(Clone, Debug)]
pub(super) struct Ascent {
    pub(super) base: f64,
    pub(super) cap: f64,
    /// Speed on reaching the inversion, or zero when ascent stalls.
    pub(super) arrival_speed: f64,
    // Travel time from ground to the centreline height in metres.
    path: Vec<Level>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Level {
    time: f64,
    height: f64,
    // Integral of the unit linear wind profile h / cap during ascent.
    steering: f64,
}

impl Ascent {
    pub(super) fn solve(air: Sounding, lift: f64, core: f64) -> Self {
        // Dry parcel cooling relative to its dew point is about 8 K/km.
        // On saturation latent heating reduces the lapse rate. Assume a
        // fixed moist rate here, and mix out the anomaly over a finite depth.
        let base = (air.temperature - air.dew_point) * METRES_PER_K;
        // A narrow updraft mixes in a larger fraction of its surroundings
        // per metre. Approximate the evaporative cooling of that air from
        // the humidity deficit. These are closure coefficients, not a
        // resolved cloud microphysics or moisture budget.
        let mixing = entrainment(core);
        let cooling = 0.22 * (air.temperature - air.dew_point);
        let mut anomaly = 0.0;
        let mut path = vec![Level::default()];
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
            steering += dt * (height + dt * (2.0 * w + next) / 6.0) / air.cap;
            height += span;
            elapsed += dt;
            path.push(Level {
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
            arrival_speed: w,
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
            height: elevation,
            time: start.time + f * (end.time - start.time),
            steering: start.steering + f * (end.steering - start.steering),
        })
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
