//! Cirrus at the top of a sheared air column. Crystals formed at
//! different times reach different heights, lagging behind their heads.
use super::{Front, smooth};
use crate::{Error, State, field::lattice_random};
use std::sync::Arc;

const SIDE: u32 = 32;
const PERIOD: f64 = 131_072.0;
const BANDS: usize = 4;
const SINK: f64 = 0.4;
#[derive(Clone, Copy, Debug)]
struct Modes {
    waves: [[f64; 2]; BANDS],
    // Moisture variations ride with the air supplying the heads.
    // The local lift changes with time even on the same streamline.
    vapour: f64,
}

/// An upper moist patch carried by the mean wind of the ice layer.
/// Coordinates and shear are in the column's horizontal axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IceFeed {
    /// Centre relative to the column at time zero, metres.
    pub centre: [f64; 2],
    /// Distance from the centre to dry air, metres.
    pub radius: f64,
    /// Depth through which ice can survive before sublimating, metres.
    pub depth: f64,
    /// Potential ice water path at the centre, grams per square metre.
    pub water_path: f64,
    /// Top minus bottom wind across this layer, metres per second.
    /// The sounding specifies the wind at the middle of this layer.
    pub shear: [f64; 2],
    /// Kinematic buoyancy flux within the layer, m²/s³.
    pub buoyancy: f64,
}

/// Instantaneous source region in the moving frame of the crystal heads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IcePlume {
    /// Current centre in horizontal metres, relative to the top wind.
    pub centre: [f64; 2],
    /// Radius of the advected supply, metres.
    pub radius: f64,
    /// Overturning speed as a fraction of overturning plus fall speeds.
    pub mixing: f64,
}

#[derive(Clone, Debug)]
pub(super) struct Source {
    depth: f64,
    peak: f64,
    modes: Arc<[Modes]>,
    smooth_columns: f64,
    feed: Option<IceFeed>,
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
    smooth_columns: f64,
    plume: Option<IcePlume>,
    releases: Vec<[u8; 4]>,
}

impl Cirrus {
    /// Number of ice sources in each horizontal direction.
    pub const SIDE: u32 = SIDE;
    /// Maximum horizontal period of the releases, metres.
    pub const PERIOD: f64 = PERIOD;

    /// A finite supply only needs distinct release sites across its
    /// diameter. Spend the same lattice over that width when possible.
    #[must_use]
    pub fn period(&self) -> f64 {
        self.plume.map_or(PERIOD, |p| (2.0 * p.radius).min(PERIOD))
    }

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

    /// Fraction of upper ice extinction due to smooth hexagonal columns.
    #[must_use]
    pub fn smooth_column_fraction(&self) -> f64 {
        self.smooth_columns
    }

    /// Horizontal metres by which a crystal at the bottom trails its
    /// source. At a fraction f of the fall, the lag is f² times this.
    pub fn lag(&self) -> [f64; 2] {
        self.lag
    }

    /// Finite moisture source, if the upper air is horizontally bounded.
    pub fn plume(&self) -> Option<IcePlume> {
        self.plume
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
        // In coordinates moving with the moist supply, a crystal
        // released at p follows p + k*s*(1-s) at age s. Integrate the
        // squared distance from the moist core over its entire fall.
        let (deficit, loss) = self.plume.map_or((0.0, 0.0), |plume| {
            let at = |v: f64, i: usize| {
                let kf = self.lag[i] * f / plume.radius;
                let p = (v - plume.centre[i]) / plume.radius + kf * (f - 1.0);
                let mean = p + kf * (0.5 - f / 3.0);
                let variance = kf * kf * (1.0 / 12.0 - f / 6.0 + 4.0 / 45.0 * f * f);
                (p * p, mean * mean + variance)
            };
            let (dx, lx) = at(x, 0);
            let (dz, lz) = at(z, 1);
            (dx + dz, f * (lx + lz))
        });
        if deficit >= 1.0 {
            return 0.0;
        }
        let locate = |p: f64, lag: f64| {
            let at = ((p + lag * f * f) / self.period() * f64::from(SIDE) - 0.5)
                .rem_euclid(f64::from(SIDE));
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
        // A release spends its initial ice surplus overcoming the
        // local deficit. Diffusion then reduces projected area in
        // proportion to the accumulated exposure to dry air.
        let deposit = mix(a, b, v) / 255.0;
        let surviving = (deposit - deficit - loss).max(0.0);
        surviving * 4.0 * f * (1.0 - f)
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
        if !(100.0..=3000.0_f64.min(self.air.cap * 0.5)).contains(&depth)
            || !(0.0..=1.0).contains(&optical_depth)
        {
            return Err(Error::Invalid);
        }
        let peak = optical_depth * self.air.frozen_cap();
        self.ice = (peak > 0.0).then(|| {
            let modes = (0..SIDE * SIDE)
                .map(|id| {
                    let (x, z) = (id % SIDE, id / SIDE);
                    Modes {
                        waves: [4, 8, 16, 32]
                            .map(|size| [84, 85].map(|stream| mode(self.seed, x, z, size, stream))),
                        vapour: lattice_random(self.seed, x, z, SIDE, 86) - 0.5,
                    }
                })
                .collect();
            Source {
                depth,
                peak,
                modes,
                feed: None,
                smooth_columns: 0.,
            }
        });
        Ok(self)
    }

    /// Set the fraction of the current cirrus extinction carried by smooth
    /// hexagonal columns. This changes angular scattering at fixed ice water
    /// path. It has no effect in a clear column. A new ice supply starts rough.
    ///
    /// # Errors
    /// Rejects non-finite shares and fractions outside zero through one.
    pub fn with_smooth_ice_columns(mut self, fraction: f64) -> Result<Self, Error> {
        if !(0.0..=1.0).contains(&fraction) {
            return Err(Error::Invalid);
        }
        if let Some(ice) = &mut self.ice {
            ice.smooth_columns = fraction;
        }
        Ok(self)
    }

    /// Feed a finite ice layer with a prescribed water path. A warm cap
    /// leaves the upper air clear. Replaces any ambient cirrus.
    ///
    /// # Errors
    /// Requires a stratified column. Refuses unsupported profiles. Accepts up to 24 g/m²
    /// of ice, a 1 to 500 km radius and the depth range of [Self::with_cirrus].
    pub fn with_ice_feed(mut self, feed: IceFeed) -> Result<Self, Error> {
        if !self.cells.is_empty()
            || !(1_000.0..=500_000.0).contains(&feed.radius)
            || !(0.0..=24.0).contains(&feed.water_path)
            || !(0.0..=0.04).contains(&feed.buoyancy)
            || !feed.centre.iter().all(|v| v.abs() <= 1e6)
            || !feed.shear.iter().all(|v| v.abs() <= 40.0)
        {
            return Err(Error::Invalid);
        }
        // Equivalent spherical ice radius of 40 microns, density
        // 917 kg/m³ and geometric optics efficiency of two.
        let optical_depth = 3.0 * 0.001 * feed.water_path / (2.0 * 917.0 * 40e-6);
        self = self.with_cirrus(feed.depth, optical_depth)?;
        if let Some(source) = &mut self.ice {
            source.feed = Some(feed);
        }
        Ok(self)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "one rounded unorm8 per release age"
    )]
    pub(super) fn sample_ice(&self, state: &State, ice: &mut Cirrus) {
        ice.releases.clear();
        ice.smooth_columns = self.ice.as_ref().map_or(0.0, |s| s.smooth_columns);
        // Detrained ice travels with this air even when there is no
        // surrounding layer of cirrus.
        let cap = self.air.cap;
        let [nx, nz] = self.normal;
        let feed = self.ice.as_ref().and_then(|s| s.feed);
        let half = feed.map_or([0.0; 2], |m| m.shear.map(|v| 0.5 * v));
        let [u, v] = [self.shear[0] + half[0], self.shear[1] + half[1]];
        let [dx, dz] = state.travel();
        let t = state.time();
        ice.origin = [
            self.origin[0] + dx + t * (nz * u + nx * v),
            self.origin[1] + cap,
            self.origin[2] + dz + t * (nz * v - nx * u),
        ];
        ice.plume = feed.map(|m| {
            let speed = (m.buoyancy * m.depth).cbrt();
            IcePlume {
                centre: std::array::from_fn(|i| m.centre[i] - half[i] * t),
                radius: m.radius,
                mixing: speed / (speed + SINK),
            }
        });
        // In a stable feed the saturated core also supplies the space
        // between lifting regions. As overturning overtakes sedimentation,
        // new crystals come mainly from rising air. Use the same speed
        // ratio as for the small heads within each release cell.
        let background = ice.plume.map_or(0.0, |p| 1.0 - p.mixing);
        let edge = mix(0.05, 0.42, background);
        let span = mix(0.47, 0.57, background);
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
        ice.lag = if feed.is_some() {
            half.map(|s| s * fall)
        } else {
            self.shear.map(|s| s * 0.5 * source.depth * fall / cap)
        };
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
                let mut surplus = if feed.is_some() { modes.vapour } else { 0.0 };
                for ([a, b], [s, c]) in modes.waves.iter().zip(phase) {
                    surplus += a * s + b * c;
                }
                let deposit = smooth((surplus + edge) / span);
                (255.0 * coverage * deposit).round() as u8
            })
        }));
    }
}
