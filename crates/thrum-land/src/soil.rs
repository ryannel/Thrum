//! Where each soil lies.

use std::sync::Arc;

use thrum_core::profile::Number;

use crate::{Map, Noise, n, ramp};

/// Where one soil lies over the soils before it. A soil with no condition lies everywhere.
#[derive(Clone, Debug, Default)]
pub struct Soil {
    /// Lies on slopes: none below the first rise in metres a metre, all from the second.
    pub steep: Option<[Number; 2]>,
    /// Lies by height: none below the first, all from the second.
    pub above: Option<[Number; 2]>,
    /// Lies by height: none above the first, all from the second down.
    pub below: Option<[Number; 2]>,
    /// Lies near what a map laid over the whole ground shows, such as water. It is as broken where it
    /// begins as a soil that lies by height is.
    pub near: Option<Arc<Map>>,
    /// Lies where a map laid over the whole ground is white.
    pub painted: Option<Arc<Map>>,
    /// Lies in patches.
    pub patches: Option<Patches>,
}

/// Patches of ground some `wide` metres across that cover a `share` of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patches {
    wide: Number,
    /// The noise at a patch's edge and well inside it.
    edge: [Number; 2],
}

/// The heights of [`Noise::hills`] that one, two, … nineteen twentieths of the ground lie under, by
/// count over 16 million points.
const TWENTIETHS: [Number; 21] = {
    let mut heights = [Number::ZERO; 21];
    let known: [f32; 21] = [
        -1.0, -0.7424, -0.6124, -0.5106, -0.4233, -0.3445, -0.271, -0.2005, -0.1325, -0.0659, 0.0,
        0.0659, 0.1325, 0.2005, 0.271, 0.3445, 0.4233, 0.5106, 0.6124, 0.7424, 1.0,
    ];
    let mut index = 0;
    while index < 21 {
        heights[index] = Number::literal(known[index]);
        index += 1;
    }
    heights
};

impl Patches {
    /// Patches some `wide` metres across, over `share` of the ground, from 0 to 1.
    pub fn new(wide: Number, share: Number) -> Self {
        // The bare ground lies under this height of the noise.
        let bare = (Number::ONE - share).clamp(Number::ZERO, Number::ONE) * n(20);
        let below = bare.floor().to_i32().min(19);
        let [low, high] = [below, below + 1].map(|at| TWENTIETHS[crate::index(at)]);
        let height = low + (high - low) * (bare - n(below));
        // An edge a metre or two wide on a patch of 40.
        let soft = Number::literal(0.05);
        Self {
            wide,
            edge: [height - soft, height + soft],
        }
    }

    fn share(&self, index: i32, x: Number, z: Number) -> Number {
        const PATCHES: Noise = Noise::new(0x50A7_C4E5);
        let [low, high] = self.edge;
        let noise = PATCHES.other(index.unsigned_abs());
        ramp(noise.hills(x, z, self.wide), low, high)
    }
}

/// A point of the ground, as a soil judges it.
#[derive(Clone, Copy)]
pub(crate) struct Spot {
    pub(crate) x: Number,
    pub(crate) z: Number,
    pub(crate) height: Number,
    /// Metres risen over a metre along the steepest way.
    pub(crate) slope: Number,
    /// How far across the whole ground the point is, from 0 to 1, along x and along z.
    pub(crate) across: [Number; 2],
}

/// Where a soil only begins, it lies in tongues and islands some metres across, and no line runs
/// along a height or a slope. None stays none and all stays all.
fn broken(index: i32, share: Number, spot: &Spot) -> Number {
    const EDGES: Noise = Noise::new(0x1E5A_60D3);
    const WIDE: Number = Number::literal(13.0);
    let noise = EDGES
        .other(index.unsigned_abs())
        .hills(spot.x, spot.z, WIDE);
    let half = Number::literal(0.5);
    let moved = share + noise * n(2) * share * (Number::ONE - share);
    ((moved - half) * Number::literal(1.6) + half).clamp(Number::ZERO, Number::ONE)
}

impl Soil {
    /// How much of a point this soil covers.
    pub(crate) fn share(&self, index: i32, spot: &Spot) -> Number {
        let mut share = Number::ONE;
        if let Some([low, high]) = self.steep {
            share = share.min(ramp(spot.slope, low, high));
        }
        if let Some([low, high]) = self.above {
            share = share.min(ramp(spot.height, low, high));
        }
        if let Some([high, low]) = self.below {
            share = share.min(ramp(-spot.height, -high, -low));
        }
        if share > Number::ZERO
            && let Some(near) = &self.near
        {
            share = share.min(near.at(spot.across));
        }
        if share > Number::ZERO && share < Number::ONE {
            share = broken(index, share, spot);
        }
        // The two that take time are asked only where the rest leaves something.
        if share > Number::ZERO
            && let Some(map) = &self.painted
        {
            share = share.min(map.at(spot.across));
        }
        if share > Number::ZERO
            && let Some(patches) = &self.patches
        {
            share = share.min(patches.share(index, spot.x, spot.z));
        }
        share
    }
}

/// The two soils there is most of at a point, and how much of the two is the second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mix {
    /// The soil there is most of.
    pub most: u8,
    /// The soil there is less of. It is the first again where only one lies.
    pub less: u8,
    /// How much of the two is the second, from 0 to 127 of 255.
    pub share: u8,
}

/// Soils a ground may have.
pub(crate) const SOILS: usize = 128;

impl Mix {
    /// The mix as the picture reads it: the first soil in the low byte, then the second, then the
    /// share.
    #[must_use]
    pub const fn packed(self) -> u32 {
        self.most as u32 | (self.less as u32) << 8 | (self.share as u32) << 16
    }

    /// Lay each soil over the ones before it, and keep the two there is most of.
    pub(crate) fn of(soils: &[Soil], spot: &Spot) -> Self {
        let mut left = [Number::ZERO; SOILS];
        let count = soils.len().min(SOILS);
        if let Some(base) = left.first_mut() {
            *base = Number::ONE;
        }
        for (index, soil) in soils.iter().enumerate().take(count).skip(1) {
            let share = soil.share(i32::try_from(index).unwrap_or(0), spot);
            if share > Number::ZERO {
                for under in &mut left[..index] {
                    *under = *under * (Number::ONE - share);
                }
                left[index] = share;
            }
        }
        let (mut most, mut less) = (0, 0);
        for index in 1..count {
            if left[index] > left[most] {
                less = most;
                most = index;
            } else if less == most || left[index] > left[less] {
                less = index;
            }
        }
        let name = |index: usize| u8::try_from(index).unwrap_or(0);
        let (a, b) = (left[most], left[less]);
        let share = if most == less || a + b <= Number::ZERO {
            0
        } else {
            (b / (a + b) * n(255) + Number::literal(0.5)).to_i32()
        };
        // Under a hundredth nobody sees the second.
        if share < 3 {
            return Self {
                most: name(most),
                less: name(most),
                share: 0,
            };
        }
        Self {
            most: name(most),
            less: name(less),
            share: u8::try_from(share).unwrap_or(u8::MAX),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(height: i32, slope: f32) -> Spot {
        Spot {
            x: n(3),
            z: n(8),
            height: n(height),
            slope: Number::literal(slope),
            across: [Number::literal(0.5); 2],
        }
    }

    fn pair(low: f32, high: f32) -> [Number; 2] {
        [low, high].map(Number::literal)
    }

    #[test]
    fn a_later_soil_lies_over_the_ones_before_it_where_all_it_asks_is_true() {
        let soils = [
            Soil::default(),
            Soil {
                steep: Some(pair(0.4, 0.6)),
                ..Soil::default()
            },
            Soil {
                above: Some(pair(220.0, 260.0)),
                steep: None,
                ..Soil::default()
            },
            Soil {
                below: Some(pair(4.0, 2.0)),
                ..Soil::default()
            },
        ];
        let at = |height, slope| Mix::of(&soils, &spot(height, slope));
        let alone = |soil| Mix {
            most: soil,
            less: soil,
            share: 0,
        };
        assert_eq!(at(10, 0.1), alone(0));
        assert_eq!(at(10, 0.9), alone(1));
        assert_eq!(at(300, 0.9), alone(2), "snow over the rock");
        assert_eq!(at(1, 0.9), alone(3));
        assert_eq!(at(3, 0.0).packed() >> 16, u32::from(at(3, 0.0).share));
    }

    #[test]
    fn a_soil_that_begins_lies_in_tongues_and_keeps_its_share() {
        let steep = Soil {
            steep: Some(pair(0.4, 0.6)),
            ..Soil::default()
        };
        let soils = [Soil::default(), steep];
        for (slope, least, most) in [(0.39, 0.0, 0.0), (0.5, 0.45, 0.55), (0.61, 1.0, 1.0)] {
            let mut rock = 0.0;
            let mut alone = 0;
            for at in 0..4_000 {
                let place = Spot {
                    x: n(at % 50 * 7),
                    z: n(at / 50 * 7),
                    ..spot(10, slope)
                };
                let mix = Mix::of(&soils, &place);
                let less = f64::from(mix.share) / 255.0;
                rock += if mix.most == 1 {
                    1.0 - less
                } else {
                    less * f64::from(mix.less)
                };
                alone += i32::from(mix.share == 0);
            }
            let share = rock / 4_000.0;
            assert!((least..=most).contains(&share), "{share} at {slope}");
            // Half-way up, much of the ground is all of one or all of the other.
            assert!(alone > 400, "{alone} at {slope}");
        }
    }

    #[test]
    fn patches_cover_the_share_they_are_asked_for() {
        for asked in [0.1_f32, 0.3, 0.5, 0.85] {
            let patches = Patches::new(n(40), Number::literal(asked));
            let mut covered = 0.0;
            for z in 0..400 {
                for x in 0..400 {
                    let share = patches.share(3, n(x * 11), n(z * 11));
                    covered += f32::from_bits(share.to_bits());
                }
            }
            let got = covered / 160_000.0;
            assert!((got - asked).abs() < 0.03, "{got} for {asked}");
        }
        let none = Patches::new(n(40), Number::ZERO);
        assert_eq!(none.share(1, n(5), n(6)), Number::ZERO);
    }
}
