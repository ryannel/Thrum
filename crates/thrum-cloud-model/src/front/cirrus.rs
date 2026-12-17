//! Cirrus at the top of a sheared air column. Crystals formed at
//! different times reach different heights, lagging behind their heads.
use super::{Front, smooth};
use crate::{Error, State, field::lattice_random};
use std::sync::Arc;

const SIDE: u32 = 32;
const PERIOD: f64 = 131_072.0;
const BANDS: usize = 4;
const SINK: f64 = 0.4;
type Modes = [[f64; 2]; BANDS];

#[derive(Clone, Debug)]
pub(super) struct Source {
    depth: f64,
    peak: f64,
    modes: Arc<[Modes]>,
}

/// A field of ice falling from the cap into the drier air beneath it.
/// Positions are in the same horizontal axes as the front. The top of
/// the layer moves with the air at the cap, independently of the gust.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cirrus {
    origin: [f64; 3],
    depth: f64,
    peak: f64,
    lag: [f64; 2],
    releases: Vec<[u8; 4]>,
}

impl Cirrus {
    /// Number of ice sources in each horizontal direction.
    pub const SIDE: u32 = SIDE;
    /// Horizontal period in each local axis, metres.
    pub const PERIOD: f64 = PERIOD;

    /// World origin at the top of the layer, metres.
    pub fn origin(&self) -> [f64; 3] {
        self.origin
    }

    /// Fall distance to sublimation, metres.
    pub fn depth(&self) -> f64 {
        self.depth
    }

    /// Vertical optical depth of a continuously full column.
    pub fn optical_depth(&self) -> f64 {
        self.peak
    }

    /// Horizontal metres by which a crystal at the bottom trails its
    /// source. At a fraction f of the fall, the lag is f² times this.
    pub fn lag(&self) -> [f64; 2] {
        self.lag
    }

    /// Periodic source strengths at 1/8, 3/8, 5/8 and 7/8 of a fall
    /// time ago, in that order. Row-major, X first, 255 is saturated.
    pub fn releases(&self) -> &[[u8; 4]] {
        &self.releases
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "wrapped cell coordinates and four bounded age channels"
    )]
    pub(super) fn concentration(&self, [x, y, z]: [f64; 3]) -> f64 {
        let f = -y / self.depth;
        if !(0.0..1.0).contains(&f) || self.releases.is_empty() {
            return 0.0;
        }
        let locate = |p: f64, lag: f64| {
            let at =
                ((p + lag * f * f) / PERIOD * f64::from(SIDE) - 0.5).rem_euclid(f64::from(SIDE));
            (at as u32, at.fract())
        };
        let (ix, u) = locate(x, self.lag[0]);
        let (iz, v) = locate(z, self.lag[1]);
        let time = (4.0 * f - 0.5).clamp(0.0, 3.0);
        let k = time as usize;
        let sample = |i: u32, j: u32| {
            let at = ((j % SIDE) * SIDE + i % SIDE) as usize;
            let source = self.releases[at].map(f64::from);
            mix(source[k], source[(k + 1).min(3)], time.fract())
        };
        let a = mix(sample(ix, iz), sample(ix + 1, iz), u);
        let b = mix(sample(ix, iz + 1), sample(ix + 1, iz + 1), u);
        4.0 * f * (1.0 - f) * mix(a, b, v) / 255.0
    }
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

// Independent spatial scales of the lifting regions. Sample once at
// construction. Only the time coefficients need trigonometry per tick.
fn mode(seed: u32, x: u32, z: u32, size: u32, stream: u32) -> f64 {
    let coordinate = |i| {
        let span = SIDE / size;
        (
            i / span,
            smooth((f64::from(i % span) + 0.5) / f64::from(span)),
        )
    };
    let (a, u) = coordinate(x);
    let (b, v) = coordinate(z);
    let at = |i: u32, j: u32| lattice_random(seed, i % size, j % size, size, stream) - 0.5;
    let low = mix(at(a, b), at(a + 1, b), u);
    let high = mix(at(a, b + 1), at(a + 1, b + 1), u);
    mix(low, high, v)
}

impl Front {
    /// Supply upper ice independently of low-level convection. Give the
    /// layer depth in metres and the peak vertical optical depth. A warm
    /// cap or zero coverage leaves no ice.
    ///
    /// # Errors
    /// Refuses layers thicker than 3 km or half the sounding, depths below
    /// 100 m, and optical depths outside the thin-cloud range (0 to 1).
    pub fn with_cirrus(mut self, depth: f64, optical_depth: f64) -> Result<Self, Error> {
        let cell = &self.cells[0];
        if !(100.0..=3000.0_f64.min(cell.ascent.cap * 0.5)).contains(&depth)
            || !(0.0..=1.0).contains(&optical_depth)
        {
            return Err(Error::Invalid);
        }
        let peak = optical_depth * cell.frozen_cap;
        self.ice = (peak > 0.0).then(|| {
            let modes = (0..SIDE * SIDE)
                .map(|id| {
                    [4, 8, 16, 32].map(|size| {
                        [84, 85].map(|stream| mode(self.seed, id % SIDE, id / SIDE, size, stream))
                    })
                })
                .collect();
            Source { depth, peak, modes }
        });
        Ok(self)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "one rounded unorm8 per release age"
    )]
    pub(super) fn sample_ice(&self, state: &State, ice: &mut Cirrus) {
        ice.releases.clear();
        // Detrained ice travels with this air even when there is no
        // surrounding layer of cirrus.
        let cap = self.cells[0].ascent.cap;
        let [nx, nz] = self.normal;
        let [u, v] = self.shear;
        let [dx, dz] = state.travel();
        let t = state.time();
        ice.origin = [
            self.origin[0] + dx + t * (nz * u + nx * v),
            self.origin[1] + cap,
            self.origin[2] + dz + t * (nz * v - nx * u),
        ];
        let Some(source) = &self.ice else {
            ice.depth = 0.0;
            ice.peak = 0.0;
            ice.lag = [0.0; 2];
            return;
        };
        let fall = source.depth / SINK;
        ice.depth = source.depth;
        ice.peak = source.peak;
        let coverage = smooth(state.parameters().coverage);
        // Integral of the velocity deficit in a linear shear profile.
        ice.lag = self.shear.map(|s| s * 0.5 * source.depth * fall / cap);
        if coverage == 0.0 {
            return;
        }

        let ages = [0.125, 0.375, 0.625, 0.875].map(|fraction| {
            let release = (t / fall - fraction) * std::f64::consts::TAU;
            [(0.23, 0.90), (0.41, 0.64), (0.71, 0.42), (1.17, 0.30)].map(|(rate, weight)| {
                let (s, c) = (rate * release).sin_cos();
                [weight * s, weight * c]
            })
        });
        ice.releases.extend(source.modes.iter().map(|modes| {
            ages.map(|phase| {
                let mut lift = 0.0;
                for ([a, b], [s, c]) in modes.iter().zip(phase) {
                    lift += a * s + b * c;
                }
                (255.0 * coverage * smooth((lift + 0.05) / 0.47)).round() as u8
            })
        }));
    }
}
