//! Individual colours for plants that share a batch (VEGETATION WP13).
//!
//! A colour belongs to a planting ID and is resolved once, when a publication binds. Staged
//! instances carry it in lanes they already had, so it costs no bytes, writes or draw calls.

use std::fmt;

/// White: the factor that leaves a plant's material as it is.
pub(crate) const WHITE: u32 = 0x00FF_FFFF;

/// A planting colour [`crate::CookedConfig::set_foliage_colours`] refused.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FoliageColourError {
    /// Give the planting one colour; this ID was already assigned one.
    Duplicate {
        /// The planting assigned twice.
        id: u64,
    },
    /// Supply finite linear channels within 0–1.
    OutOfRange {
        /// The planting with the refused colour.
        id: u64,
        /// The refused colour.
        colour: [f32; 3],
    },
}

impl fmt::Display for FoliageColourError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate { id } => {
                write!(f, "planting {id} already has a colour; assign each ID once")
            }
            Self::OutOfRange { id, colour } => write!(
                f,
                "planting {id} has colour {colour:?}; supply finite linear channels within 0–1"
            ),
        }
    }
}

impl std::error::Error for FoliageColourError {}

/// Planting colours by ID, sorted, each packed as three unorm8 channels with red lowest.
#[derive(Clone, Debug, Default)]
pub(crate) struct PlantColours(Vec<(u64, u32)>);

impl PlantColours {
    /// Add assignments, or refuse them all and keep the colours as they were.
    pub(crate) fn assign(
        &mut self,
        colours: impl IntoIterator<Item = (u64, [f32; 3])>,
    ) -> Result<(), FoliageColourError> {
        let mut all = self.0.clone();
        for (id, colour) in colours {
            all.push((
                id,
                pack(colour).ok_or(FoliageColourError::OutOfRange { id, colour })?,
            ));
        }
        all.sort_by_key(|&(id, _)| id);
        if let Some(pair) = all.windows(2).find(|pair| pair[0].0 == pair[1].0) {
            return Err(FoliageColourError::Duplicate { id: pair[0].0 });
        }
        self.0 = all;
        Ok(())
    }

    /// The packed colour of a planting, white when it has none.
    pub(crate) fn of(&self, id: u64) -> u32 {
        self.0
            .binary_search_by_key(&id, |&(id, _)| id)
            .map_or(WHITE, |at| self.0[at].1)
    }

    /// Resident CPU bytes of the assignments.
    pub(crate) fn bytes(&self) -> u64 {
        (self.0.capacity() * size_of::<(u64, u32)>()) as u64
    }
}

/// Round each linear channel to the nearest unorm8, or `None` outside `[0, 1]` and for NaN.
fn pack(colour: [f32; 3]) -> Option<u32> {
    let mut packed = 0;
    for (channel, value) in colour.into_iter().enumerate() {
        if !(0.0..=1.0).contains(&value) {
            return None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "checked to lie within 0–1"
        )]
        let unorm = (value * 255.0).round() as u32;
        packed |= unorm << (8 * channel);
    }
    Some(packed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foliage_colour_rounds_channels_and_defaults_to_white() {
        let mut colours = PlantColours::default();
        assert_eq!(colours.of(7), WHITE);
        // Half steps round up, a hair below them down, and the ends are exact.
        let step = 1.0 / 255.0;
        colours
            .assign([
                (9, [0.0, 1.0, 0.5]),
                (2, [0.49 * step, 0.51 * step, 254.4 * step]),
                (5, [1.0; 3]),
            ])
            .expect("valid colours");
        assert_eq!(colours.of(9), 0x0080_FF00);
        assert_eq!(colours.of(2), 0x00FE_0100);
        assert_eq!(colours.of(5), WHITE);
        assert_eq!(colours.of(3), WHITE, "an unassigned planting is white");
    }

    #[test]
    fn foliage_colour_refuses_invalid_and_duplicate_assignments_by_id() {
        let mut colours = PlantColours::default();
        colours.assign([(1, [0.2; 3])]).expect("first");
        for bad in [f32::NAN, f32::INFINITY, -0.001, 1.001] {
            let error = colours.assign([(3, [0.5; 3]), (4, [0.5, bad, 0.5])]);
            assert!(
                matches!(error, Err(FoliageColourError::OutOfRange { id: 4, .. })),
                "{bad}: {error:?}"
            );
            assert!(
                error
                    .expect_err("refused")
                    .to_string()
                    .contains("planting 4")
            );
        }
        // Twice in one call, and again in a later call, even with the same colour.
        for repeat in [vec![(6, [0.1; 3]), (6, [0.1; 3])], vec![(1, [0.2; 3])]] {
            let id = repeat[0].0;
            assert_eq!(
                colours.assign(repeat),
                Err(FoliageColourError::Duplicate { id })
            );
        }
        assert_eq!(
            [1, 3, 4, 6].map(|id| colours.of(id)),
            [0x0033_3333, WHITE, WHITE, WHITE],
            "a refused call changes nothing"
        );
    }
}
