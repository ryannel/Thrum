//! The skin of a plume: rounded billows of three sizes, over one level base.
//!
//! A plume's profile is the depth under its hull. The billows raise a threshold that the profile
//! must beat, least where one stands out and most in the crease between two, so that they push the
//! hull in and out and leave the core solid. `weather_volume/billow.wgsl` is the same skin on the
//! graphics processor, and a test holds the two together.
use crate::{Density, Field, smooth};

/// Shares of the broad, the middle and the small billows, about 550, 220 and 90 m across.
pub const PLUME_BILLOWS: [f64; 3] = [0.46, 0.33, 0.21];
/// The creases that raise the threshold: where they begin, and over how much they deepen.
pub const PLUME_CREASE: [f64; 2] = [0.18, 0.62];
/// Shares of the two sizes of billow that a second, finer read adds near by, 140 and 55 m across.
pub const PLUME_FRAY: [f64; 2] = [0.62, 0.38];
/// How many times finer that read is.
pub const PLUME_FINE_STRETCH: f64 = 4.0;
/// How much profile the edge takes to become solid, and the power of its rise.
pub const PLUME_EDGE: [f64; 2] = [0.16, 0.8];
/// The share of the billows left at the base, and the height in metres at which they are whole.
pub const PLUME_FOOT: [f64; 2] = [0.45, 420.0];
/// Metres over which cloud condenses above the base, its density there, and the height in metres at
/// which it is whole.
pub const PLUME_BASE: [f64; 3] = [90.0, 0.75, 500.0];
/// How fast the billows roll up a plume, in metres a second.
pub const PLUME_RISE: f64 = 1.6;

/// A billow is a dome. The noise holds one minus the distance to its middle, which is a cone.
fn dome(noise: f64) -> f64 {
    let far = 1.0 - (0.15 + 0.68 * noise);
    1.0 - far * far
}

/// How far the creases between billows raise the threshold, in 0..=1, from the noise's three
/// octaves and from the finer read of them, if there is one.
fn crease(octaves: [f64; 3], finer: Option<[f64; 3]>) -> f64 {
    let [broad, middle, small] = octaves.map(dome);
    let small = finer.map_or(small, |finer| {
        let [a, b] = PLUME_FRAY;
        a * dome(finer[0]) + b * dome(finer[1])
    });
    let [a, b, c] = PLUME_BILLOWS;
    let [begin, range] = PLUME_CREASE;
    ((1.0 - (a * broad + b * middle + c * small) - begin) / range).clamp(0.0, 1.0)
}

/// Density of a plume, 0..=1, from its profile, the threshold its billows raise and the height
/// above its base in metres. A threshold of zero gives the plume without its billows.
pub fn plume_edge_density(profile: f64, threshold: f64, height: f64) -> f64 {
    let [softness, power] = PLUME_EDGE;
    let solid = ((profile.min(1.0) - threshold) / softness).clamp(0.0, 1.0);
    solid.powf(power) * base_share(height)
}

/// How much of a plume's water has condensed at a height above its base.
pub(super) fn base_share(height: f64) -> f64 {
    let [condense, foot, whole] = PLUME_BASE;
    smooth(height / condense) * (foot + (1.0 - foot) * smooth(height / whole))
}

impl Field {
    /// The threshold that a plume's profile must beat at an air-frame point and weather time.
    pub fn plume_threshold(&self, point: [f64; 3], time: f64, base: f64, fidelity: Density) -> f64 {
        let strength = self.profile.puff_erosion;
        if strength == 0.0 || matches!(fidelity, Density::Uneroded) {
            return 0.0;
        }
        let scale = super::HEAPED_COARSE_SCALE;
        let at = [point[0], point[1] - PLUME_RISE * time, point[2]].map(|axis| axis * scale);
        let finer = matches!(fidelity, Density::Full).then(|| {
            self.shape_octaves(std::array::from_fn(|axis| {
                at[axis] * PLUME_FINE_STRETCH + super::HEAPED_FINE_OFFSET[axis]
            }))
        });
        let [foot, whole] = PLUME_FOOT;
        let share = foot + (1.0 - foot) * smooth((point[1] - base) / whole);
        strength * share * crease(self.shape_octaves(at), finer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_billow_moves_the_hull_and_leaves_the_core_solid() {
        let inside =
            |profile, octave| plume_edge_density(profile, 0.78 * crease([octave; 3], None), 800.0);
        assert!(inside(0.3, 0.9) > 0.9 && inside(0.3, 0.1) == 0.0);
        assert!(inside(1.0, 0.0) > 0.99);
        // The rise from clear air to solid cloud takes a sixth of the hull's depth: 50 to 60 m.
        assert!(inside(0.05, 1.0) < 0.5 && inside(0.05 + PLUME_EDGE[0], 1.0) > 0.99);
    }

    #[test]
    fn every_plume_condenses_at_one_height() {
        assert_eq!(plume_edge_density(1.0, 0.0, 0.0), 0.0);
        let low = plume_edge_density(1.0, 0.0, 100.0);
        assert!(low > 0.7 && plume_edge_density(1.0, 0.0, 500.0) > low);
    }
}
