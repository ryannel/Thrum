//! Air shed by the shower. In the translating frame a disconnected
//! fragment falls behind even when the wind at the ground is still.
use super::{Cell, Condensate, Parcel, smooth};

pub(super) const RELEASES: usize = 5;

#[derive(Clone, Debug)]
pub(super) struct Fragment {
    release: f64,
    duration: f64,
    available_depth: f64,
    path: [[f64; 3]; 3],
    width: [f64; 3],
    strength: f64,
}

impl Fragment {
    /// Precompute a small set of releases while the core is precipitating.
    /// No history buffer or catch-up loop is needed after a time jump.
    pub(super) fn from_cell(cell: &Cell, shear: [f64; 2], speed: f64) -> Vec<Self> {
        let base = cell.ascent.base;
        let Some(onset) = cell.ascent.time_at(base + super::parcels::RAIN_DEPTH) else {
            return Vec::new();
        };
        let first = onset + super::parcels::RAIN_DELAY;
        let feed = cell.supply - first;
        if feed <= 0.0 {
            return Vec::new();
        }
        let mut fragments = Vec::with_capacity(RELEASES);
        let lift = cell.depth.min(0.5 * (cell.ascent.cap - base));
        for i in 0..RELEASES {
            let (s, c) = (cell.phase + i as f64 * 2.4).sin_cos();
            let release = first + feed * (i as f64 + 0.5 + 0.24 * s) / RELEASES as f64;
            let duration = ((4.0 + 1.6 * cell.organisation) * cell.turnover)
                .min(720.0)
                .min(cell.supply + super::parcels::SHOWER_TAIL - release);
            let start = [
                cell.along + 0.73 * cell.radius * s,
                base + lift * (0.67 + 0.32 * c),
                cell.offset - cell.radius * (1.35 + 0.28 * c),
            ];
            let finish_height = 0.84 * base + lift * (0.21 + 0.13 * s);
            // Constant settling with linear vertical shear gives a quadratic
            // trajectory. Its end tangents are the local winds at release
            // and evaporation, less the speed of the moving boundary.
            let velocity = |y: f64| {
                let fraction = y / cell.ascent.cap;
                [
                    shear[0] * fraction,
                    (finish_height - start[1]) / duration,
                    shear[1] * fraction - speed,
                ]
            };
            let a = velocity(start[1]);
            let b = velocity(finish_height);
            let control = std::array::from_fn(|j| start[j] + a[j] * duration * 0.5);
            let end = std::array::from_fn(|j| control[j] + b[j] * duration * 0.5);
            fragments.push(Self {
                release,
                duration,
                available_depth: cell.ascent.height(release - super::parcels::RAIN_DELAY) - base,
                path: [start, control, end],
                width: [
                    cell.radius * (1.14 + 0.35 * c),
                    lift * (0.38 + 0.13 * s),
                    cell.radius * (0.87 + 0.27 * s),
                ],
                strength: 0.58 + 0.14 * c,
            });
        }
        fragments
    }

    /// The convex hull of a quadratic encloses its extrema even where
    /// the shear reverses the direction of travel.
    pub(super) fn expand(&self, lo: &mut [f64; 3], hi: &mut [f64; 3]) {
        for p in self.path {
            for j in 0..3 {
                lo[j] = lo[j].min(p[j] - self.width[j]);
                hi[j] = hi[j].max(p[j] + self.width[j]);
            }
        }
    }

    pub(super) fn sample(&self, age: f64, fuel: f64, convection: f64) -> Option<Parcel> {
        let t = (age - self.release) / self.duration;
        if t <= 0.0 || t >= 1.0 {
            return None;
        }
        let shower = super::parcels::rain_source(self.available_depth * convection);
        let wet = shower * self.strength * fuel * smooth(t * 3.5) * smooth((1.0 - t) * 1.58);
        if wet <= 0.0 {
            return None;
        }
        let [a, b, c] = self.path;
        let u = 1.0 - t;
        Some(Parcel {
            centre: std::array::from_fn(|j| u * u * a[j] + 2.0 * u * t * b[j] + t * t * c[j]),
            spread: None,
            incline: [0.0; 2],
            descent: [0.0; 3],
            radii: [
                self.width[0] * (0.55 + 0.45 * t),
                self.width[1] * (1.0 - 0.52 * t),
                self.width[2] * (0.52 + 0.48 * t),
            ],
            floor: 0.0,
            concentration: wet,
            phase: Condensate::Cloud,
        })
    }
}
