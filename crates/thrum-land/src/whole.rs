//! Every height of a land at once: its name, and its bytes in a world's image.
//!
//! A game that is being written has the engine unoptimised around it, and a valley has a million
//! heights. So they are gone through here, in the one crate that is optimised for it.
use std::borrow::Cow;

use thrum_core::profile::Number;

use crate::land::{Heights, Land};

impl Land {
    /// Every height, with x varying fastest. A land from a function makes every tile.
    #[must_use]
    pub fn whole(&self) -> Cow<'_, [Number]> {
        match self.heights() {
            Heights::Grid(grid) => Cow::Borrowed(grid),
            Heights::Rule(_) => {
                self.make_tiles();
                let [wide, deep] = self.cells();
                let rows = (0..=deep).flat_map(|z| (0..=wide).map(move |x| self.height(x, z)));
                Cow::Owned(rows.collect())
            }
        }
    }
}

/// Go on from the name `so_far` with these heights: 128-bit FNV-1a over their bits.
#[inline(never)]
#[must_use]
pub fn name(so_far: u128, heights: &[Number]) -> u128 {
    let bytes = heights
        .iter()
        .flat_map(|height| height.to_bits().to_le_bytes());
    bytes.fold(so_far, |name, byte| {
        (name ^ u128::from(byte)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b)
    })
}

/// The bits of heights, four bytes each and the lowest first.
#[inline(never)]
#[must_use]
pub fn to_bytes(heights: &[Number]) -> Vec<u8> {
    let bits = heights.iter().map(|height| height.to_bits().to_le_bytes());
    bits.flatten().collect()
}

/// The heights that [`to_bytes`] wrote, or none where one is not a finite number.
#[inline(never)]
#[must_use]
pub fn from_bytes(bytes: &[u8]) -> Option<Vec<Number>> {
    let (heights, rest) = bytes.as_chunks();
    let height = |&bits: &[u8; 4]| {
        let height = f32::from_le_bytes(bits);
        height.is_finite().then(|| Number::literal(height))
    };
    rest.is_empty()
        .then(|| heights.iter().map(height).collect())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{index, n};

    #[test]
    fn a_function_and_its_heights_are_one_land_by_name_and_by_bytes() {
        let rule = |x: Number, z: Number| x * Number::literal(0.3) - z * z / n(90);
        let land = |heights| Land::new([70, 9], Number::ONE, [n(-35), n(4)], heights, Vec::new());
        let shaped = land(Heights::Rule(Box::new(rule))).unwrap();
        let heights = shaped.whole();
        assert_eq!(heights.len(), 71 * 10);
        assert_eq!(heights[index(3 * 71 + 66)], shaped.height(66, 3));
        let grid = land(Heights::Grid(heights.iter().copied().collect())).unwrap();
        assert_eq!(grid.whole(), heights);

        assert_eq!(from_bytes(&to_bytes(&heights)).unwrap(), heights.as_ref());
        assert_eq!(from_bytes(&[0; 7]), None);
        assert_eq!(from_bytes(&f32::NAN.to_le_bytes()), None);

        // Names go on from one another, and tell a zero from another by its sign.
        assert_eq!(
            name(name(7, &heights[..5]), &heights[5..]),
            name(7, &heights)
        );
        assert_ne!(name(7, &[n(0)]), name(7, &[-n(0)]));
    }
}
