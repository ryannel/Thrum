//! Airborne precipitation in the rising cloud. Its lowest point
//! is cloud base. The subcloud shaft alone falls to the datum.
use super::{
    Cell, Condensate, Emission, FADE, Parcel, RAIN_DELAY, RAIN_DEPTH, RAIN_RANGE, SHOWER_TAIL,
    rain_source,
};
use crate::Front;
use crate::front::{ascent::entrainment, moisture::converted};

pub(super) const LAYERS: usize = 2;

// Rain onset follows smoothstep over the formation depth. Its derivative
// 6x(1-x) has mean 1/2 and variance 1/20. Two equally weighted levels
// match both moments. Overlapping supports contribute their peak.
fn levels(span: f64) -> [f64; LAYERS] {
    let half = 0.5 * span;
    let offset = half / 5_f64.sqrt();
    [RAIN_DEPTH + half - offset, RAIN_DEPTH + half + offset]
}

impl Cell {
    fn fall_speed(&self) -> f64 {
        // Approximate descent of the saturated air by the inflow speed.
        Front::RAIN_FALL_SPEED + self.inflow()
    }

    pub(in crate::front) fn bound_precipitation(
        &self,
        shear: [f64; 2],
        lo: &mut [f64; 3],
        hi: &mut [f64; 3],
    ) {
        let base = self.ascent.base;
        let extent = self.ascent.height(self.supply) - base;
        if extent <= RAIN_DEPTH {
            return;
        }
        let top = levels(RAIN_RANGE.min(extent - RAIN_DEPTH))[1];
        let time = top / self.fall_speed();
        let [dt, s] = self.ascent.drift_at(base + top);
        // Both the ascending and falling air follow the shear. The
        // wind fraction along the descent never exceeds the value
        // at release. Include both drift signs.
        let steering = s + time * (base + top) / self.ascent.cap;
        let x = self.along;
        let z = self.feeder_z(self.phase);
        let width = self.radius;
        lo[0] = lo[0].min(x - width + (shear[0] * steering).min(0.));
        hi[0] = hi[0].max(x + width + (shear[0] * steering).max(0.));
        lo[2] = lo[2].min(z - width - self.inflow() * (dt + time) + (shear[1] * steering).min(0.));
        hi[2] = hi[2].max(z + width + (shear[1] * steering).max(0.));
    }
}

impl Emission<'_> {
    pub(super) fn precipitation(&mut self) {
        let cell = self.cell;
        let path = &cell.ascent;
        let base = path.base;
        let end = cell.supply + SHOWER_TAIL;
        let depth = (path.height(cell.supply) - base) * self.convection;
        if depth <= RAIN_DEPTH || self.age >= end || cell.inflow() <= 0. {
            return;
        }
        let source = (path.height(self.age - RAIN_DELAY) - base) * self.convection;
        let available = self.fuel * rain_source(source);
        if available <= 0. {
            return;
        }
        let last = cell.supply + FADE - path.travel_time().min(cell.supply);
        let speed = cell.fall_speed();
        let inflow = cell.inflow();
        let saturation = path.time_at(base).expect("rain requires saturation");
        for rise in levels((depth - RAIN_DEPTH).min(RAIN_RANGE)) {
            let Some((arrival, _, [water, _])) = path.margin(base + rise / self.convection) else {
                continue;
            };
            let formed = arrival + RAIN_DELAY;
            let transit = rise / speed;
            // Last release from this layer, allowing enough time for
            // the trailing drops to leave the cloud before cutoff.
            let stop = (last + formed).min(end - transit);
            let young = (self.age - stop).max(0.);
            let old = (self.age - formed).min(transit);
            if young >= old {
                continue;
            }
            let amount = converted(water, RAIN_DELAY) / Front::RAIN_WATER;
            if amount <= 0. {
                continue;
            }
            let h = base + rise;
            let [dx, dz] = self.drift(path, h);
            let at = |time: f64| {
                // Keep the relative inflow of the moist core. Integrate
                // the linear wind profile between release and arrival.
                let mean = (h - 0.5 * speed * time) / path.cap;
                [
                    cell.along + dx + time * self.shear[0] * mean,
                    h - speed * time,
                    cell.feeder_z(cell.phase) + dz + time * (self.shear[1] * mean - inflow),
                ]
            };
            let a = at(old);
            let b = at(young);
            let core = path.radius(cell.core, 0.18 * cell.radius, rise);
            let spread = 0.5 * cell.core * entrainment(cell.core) * rise;
            let width = (core + spread)
                .min(cell.radius)
                .min(cell.moist_reach(self.age - saturation));
            self.out.push(Parcel {
                phase: Condensate::Rain,
                centre: std::array::from_fn(|i| f64::midpoint(a[i], b[i])),
                incline: [0.5 * (b[0] - a[0]), 0.5 * (b[2] - a[2])],
                radii: [width, 0.5 * speed * (old - young), width],
                floor: base,
                concentration: available * amount.min(1.) * (old - young) / transit,
                spread: None,
                descent: [0.; 3],
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::active;
    use super::{
        Condensate, Emission, Front, RAIN_DELAY, RAIN_DEPTH, RAIN_RANGE, SHOWER_TAIL, levels,
    };

    #[test]
    fn heights_integrate_the_first_three_moments_of_formation() {
        for span in [75., RAIN_RANGE] {
            let [a, b] = levels(span).map(|h| (h - RAIN_DEPTH) / span);
            for k in 1..=3 {
                // Integral of x^k * 6x(1-x) from zero to one.
                let moment = 6. / f64::from((k + 2) * (k + 3));
                assert!((f64::midpoint(a.powi(k), b.powi(k)) - moment).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn falling_drops_follow_the_integrated_shear_and_stop_at_cloud_base() {
        let (front, _) = active();
        let mut cell = front
            .cells
            .iter()
            .find(|c| c.ascent.cap_time().is_some())
            .unwrap()
            .clone();
        let path = &cell.ascent;
        let base = path.base;
        cell.supply = path.travel_time() + 1200.;
        let sample = |age, convection| {
            let mut out = Vec::new();
            Emission {
                cell: &cell,
                age,
                convection,
                fuel: 1.,
                shear: front.shear,
                cap_wind: front.outflow_velocity(),
                out: &mut out,
            }
            .precipitation();
            out
        };
        let speed = Front::RAIN_FALL_SPEED + cell.inflow();
        let rises = levels(RAIN_RANGE);
        let start = path.time_at(base + rises[0]).unwrap() + RAIN_DELAY;
        assert_eq!(sample(start, 1.), []);
        let first = sample(start + 1., 1.);
        assert_eq!(first.len(), 1);
        assert!((2. * first[0].radii[1] - speed).abs() < 1e-9);
        let full = sample(cell.supply, 1.);
        assert_eq!(full.len(), 2);
        for (p, rise) in full.iter().zip(rises) {
            assert_eq!(p.phase, Condensate::Rain);
            assert_eq!(p.floor, base);
            assert_eq!(p.descent, [0.; 3]);
            assert!((p.centre[1] - p.radii[1] - base).abs() < 1e-8);
            assert!((2. * p.radii[1] - rise).abs() < 1e-8);
            let duration = rise / speed;
            for k in 0..2 {
                let drift = front.shear[k] * p.centre[1] / path.cap
                    - if k == 1 { cell.inflow() } else { 0. };
                assert!((2. * p.incline[k] + drift * duration).abs() < 1e-8);
            }
            assert_eq!(p.at([p.centre[0], base, p.centre[2]]), 0.);
            assert!(p.at(p.centre) > 0.);
        }
        assert_eq!(sample(cell.supply, 0.), []);
        assert_eq!(sample(cell.supply, 0.2), []);
        assert_eq!(sample(cell.supply + SHOWER_TAIL, 1.), []);
    }
}
