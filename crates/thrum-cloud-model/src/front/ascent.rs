use super::Sounding;

#[derive(Clone, Debug)]
pub(super) struct Ascent {
    pub(super) base: f64,
    pub(super) cap: f64,
    // Travel time from ground to the centreline height in metres.
    path: Vec<(f64, f64)>,
}

impl Ascent {
    pub(super) fn solve(air: Sounding, lift: f64) -> Self {
        // Dry parcel cooling relative to its dew point is about 8 K/km.
        // On saturation latent heating reduces the lapse rate. Assume a
        // fixed moist rate here, and mix out the anomaly over a finite depth.
        let base = (air.temperature - air.dew_point) * 125.0;
        let mut path = vec![(0.0, 0.0)];
        let mut w = lift;
        let mut elapsed = 0.0;
        let mut height = 0.0;
        while height < air.cap && w > 0.0 {
            let dz = (air.cap - height).min(100.0);
            let z = height + 0.5 * dz;
            let ambient = 273.15 + air.temperature - air.lapse_rate * z * 0.001;
            let parcel =
                273.15 + air.temperature - 0.0098 * z.min(base) - 0.0058 * (z - base).max(0.0);
            let buoyancy = 9.81 * (parcel - ambient) / ambient / (1.0 + z / 6000.0);
            // Integrate w dw/dz = buoyancy - drag. Terminate within the step
            // if the warm air runs out of kinetic energy below condensation.
            let delta = 2.0 * dz * (buoyancy - w * w / 5500.0);
            let next = (w * w + delta).max(0.0).sqrt();
            let span = if next > 0.0 { dz } else { dz * w * w / -delta };
            height += span;
            elapsed += 2.0 * span / (w + next);
            path.push((elapsed, height));
            w = next;
            if next == 0.0 {
                break;
            }
        }
        Self {
            base,
            cap: air.cap,
            path,
        }
    }

    pub(super) fn height(&self, age: f64) -> f64 {
        let i = self.path.partition_point(|(time, _)| *time < age);
        if i == 0 {
            return 0.0;
        }
        let (start, height) = self.path[i - 1];
        self.path.get(i).map_or(height, |&(end, top)| {
            height + (top - height) * (age - start) / (end - start)
        })
    }

    pub(super) fn time_at(&self, elevation: f64) -> Option<f64> {
        let i = self.path.partition_point(|&(_, h)| h < elevation);
        let &(end, top) = self.path.get(i)?;
        if i == 0 {
            return Some(0.0);
        }
        let (start, base) = self.path[i - 1];
        Some(start + (end - start) * (elevation - base) / (top - base))
    }

    pub(super) fn duration(&self) -> f64 {
        self.path.last().map_or(0.0, |&(time, _)| time)
    }

    pub(super) fn cap_time(&self) -> Option<f64> {
        self.path
            .last()
            .and_then(|&(time, height)| (height >= self.cap).then_some(time))
    }
}
