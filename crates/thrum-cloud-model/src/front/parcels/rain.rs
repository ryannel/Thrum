//! A prescribed shower and its saturated feeder. Reconstruct the air
//! that is still in the layer from the ascent history at this epoch.
use super::{
    Cell, Condensate, Emission, Parcel, RAIN_DELAY, RAIN_DEPTH, SHOWER_TAIL, rain_source, smooth,
};
use crate::Front;

const RESIDENCE: f64 = RAIN_DEPTH / Front::RAIN_FALL_SPEED;
const HALF_WIDTH: f64 = 1.12;

impl Cell {
    fn behind(&self) -> f64 {
        self.offset - self.radius * 0.75
    }
    fn shower_origin(&self) -> [f64; 2] {
        [self.along, self.behind() - 0.33 * self.radius]
    }

    // Use the time the saturated updraft takes to reach the
    // precipitation layer. Limit the lifted air to that layer.
    fn moisture_lift(&self) -> f64 {
        let path = &self.ascent;
        let Some(top) = path.time_at(path.base + RAIN_DEPTH) else {
            return 0.;
        };
        let base = path.time_at(path.base).expect("rain requires saturation");
        RAIN_DEPTH / (top - base).max(RESIDENCE)
    }

    // In the moving frame the air travels with the mean wind below
    // its current height, minus the boundary speed. Integrate the
    // linear shear only from cloud base, where it leaves the feeder.
    fn moisture_path(&self, shear: [f64; 2], age: f64) -> [f64; 3] {
        let [x, z] = self.shower_origin();
        let base = self.ascent.base;
        let h = age * self.moisture_lift();
        let mean = (base + 0.5 * h) / self.ascent.cap;
        [
            x + age * shear[0] * mean,
            base + h,
            z + age * (shear[1] * mean - self.advance),
        ]
    }

    pub(in crate::front) fn bound_moisture(
        &self,
        shear: [f64; 2],
        lo: &mut [f64; 3],
        hi: &mut [f64; 3],
    ) {
        if self.ascent.time_at(self.ascent.base + RAIN_DEPTH).is_none() {
            return;
        }
        let a = self.moisture_path(shear, 0.0);
        let b = self.moisture_path(shear, 0.5 * RESIDENCE);
        let c = self.moisture_path(shear, RESIDENCE);
        let width = HALF_WIDTH * self.radius;
        // The chord endpoints always lie in the convex hull of this
        // quadratic. Include its control point even if the wind turns.
        for i in [0, 2] {
            let control = 2.0 * b[i] - f64::midpoint(a[i], c[i]);
            lo[i] = lo[i].min(a[i].min(c[i]).min(control) - width);
            hi[i] = hi[i].max(a[i].max(c[i]).max(control) + width);
        }
    }
}

impl Emission<'_> {
    fn rain_cloud(&mut self, onset: f64) {
        let cell = self.cell;
        let end = cell.supply + SHOWER_TAIL;
        // A marginal column can precipitate for less than a full transit.
        // Leave time for the last release to clear with the shower.
        let residence = RESIDENCE.min(end - onset - RAIN_DELAY);
        let youngest = (self.age - (end - residence)).max(0.0);
        let oldest = (self.age - onset).min(residence);
        let half = 0.5 * (oldest - youngest);
        if half <= 0.0 {
            return;
        }
        // Two-point Gauss quadrature of the source over surviving ages.
        // Divide by a full transit so the layer thins at both endpoints.
        let middle = f64::midpoint(youngest, oldest);
        let spread = half / 3_f64.sqrt();
        let emitted = |a: f64| {
            rain_source((cell.ascent.height(self.age - a) - cell.ascent.base) * self.convection)
        };
        let q = (emitted(middle - spread) + emitted(middle + spread)) * half / RESIDENCE;
        if q <= 0.0 {
            return;
        }
        // One inclined support between the youngest and oldest releases.
        let a = cell.moisture_path(self.shear, youngest);
        let b = cell.moisture_path(self.shear, oldest);
        // A single pocket can span at most the length of the
        // surviving stream of inflow, including while it drains.
        let width = (HALF_WIDTH * cell.radius).min(cell.moist_reach(half));
        self.out.push(Parcel {
            phase: Condensate::Cloud,
            centre: std::array::from_fn(|i| f64::midpoint(a[i], b[i])),
            incline: [0.5 * (b[0] - a[0]), 0.5 * (b[2] - a[2])],
            radii: [width, half * cell.moisture_lift(), width],
            spread: None,
            concentration: self.fuel * q,
            floor: cell.ascent.base,
            descent: [0.0; 3],
        });
    }

    pub(super) fn shower(&mut self) {
        let cell = self.cell;
        let base = cell.ascent.base;
        let age = self.age;
        let supply = cell.supply;
        let convection = self.convection;
        let radius = cell.radius;
        let behind = cell.behind();
        let fuel = self.fuel;
        if convection <= 0.0 || age >= supply + SHOWER_TAIL {
            return;
        }
        let Some(onset) = cell.ascent.time_at(base + RAIN_DEPTH / convection) else {
            return;
        };
        self.rain_cloud(onset);
        // A deep condensate column takes time to produce precipitation. The
        // leading edge falls from cloud base at a representative terminal speed.
        let depth_at_release = (cell.ascent.height(age - RAIN_DELAY) - base) * convection;
        let rain =
            rain_source(depth_at_release) * smooth((supply + SHOWER_TAIL - age) / 600.0) * fuel;
        if rain <= 0.0 {
            return;
        }
        let fall = (Front::RAIN_FALL_SPEED * (age - RAIN_DELAY - onset)).max(0.0);
        let [x, z] = cell.shower_origin();
        self.add(
            Condensate::Rain,
            [x, base * 0.73, z],
            [HALF_WIDTH * radius, base * 1.5 + 550.0, 1.1 * radius],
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
