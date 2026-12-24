//! The chop a current raises over its own bed.

/// How a current's depth and speed raise chop, and which flow band carries it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chop {
    /// The chop's rms height over depth times friction slope (`c`).
    pub height: f64,
    /// The depth limit on a layer's significant height, as a share of the depth.
    pub depth_limit: f64,
    /// Each flow band's own rms height, metres, as the map's flow bands hold it: a chart's gain
    /// for a band is the band's share of the chop over this.
    pub band_rms: [f64; 2],
    /// The depths, metres, at and under which the chop is all in the short band, and at and over
    /// which it is all in the long one; between, the long band's share of its variance follows
    /// the logarithm of the depth.
    pub band_depths: [f64; 2],
}

impl Default for Chop {
    fn default() -> Self {
        Self {
            height: 2.0,
            depth_limit: 0.6,
            band_rms: crate::FlowBandsProfile::default().rms,
            band_depths: [0.15, 1.0],
        }
    }
}

impl Chop {
    /// The friction slope at which the chop meets the depth limit: `S_cap = limit / (4 c)`.
    #[must_use]
    pub fn slope_cap(&self) -> f64 {
        self.depth_limit / (4.0 * self.height)
    }

    /// The flow's chop at a depth and speed under Manning's `n`, split between the two flow
    /// bands: each band's rms height, metres. The whole is `c d min(S, S_cap)` with the friction
    /// slope `S = n² u² / d^(4/3)`; none at rest or with no depth.
    #[must_use]
    pub fn heights(&self, depth: f64, speed: f64, manning: f64) -> [f64; 2] {
        if depth <= 0.0 || speed == 0.0 {
            return [0.0; 2];
        }
        let slope = manning * manning * speed * speed / depth.powf(4.0 / 3.0);
        let eta = self.height * depth * slope.min(self.slope_cap());
        let [shallow, deep] = self.band_depths;
        let long = ((depth / shallow).ln() / (deep / shallow).ln()).clamp(0.0, 1.0);
        [eta * (1.0 - long).sqrt(), eta * long.sqrt()]
    }

    /// The flow bands' gains for the chop at a depth and speed: each band's height over its
    /// own rms height.
    #[must_use]
    pub fn gains(&self, depth: f64, speed: f64, manning: f64) -> [f64; 2] {
        let h = self.heights(depth, speed, manning);
        [h[0] / self.band_rms[0], h[1] / self.band_rms[1]]
    }
}
