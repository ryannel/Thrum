//! How much of the sky each kind of cloud covers.
//!
//! A rule asks for a share of the sky. The cloud model has a coverage of its own, and what a given
//! coverage covers depends on the kind of cloud: a deck is empty below 0.55 and closed above 0.9,
//! and banks are never closed. So [`Conditions`](super::Conditions) holds the share, and these
//! tables turn it into what draws that share. Their numbers were measured on the model, as the part
//! of the sky above 3 degrees that hides what is behind it.

use super::along;
use crate::{Num, num};

/// The kinds at which heaps become banks.
const HEAPS: Num = num(0.7);

/// The largest share of the sky for each kind of cloud. From banks to heaps the number is a name
/// and not a measurement: heaps stand apart, and all of them together still leave most of a sky open.
const MOST: [(f32, f32); 7] = [
    (0.42, 1.0),
    (0.45, 0.96),
    (0.5, 0.86),
    (0.55, 0.78),
    (0.667, 0.75),
    (0.7, 0.78),
    (1.0, 1.0),
];

/// The largest share of the sky that a kind of cloud covers.
pub(super) fn most(kind: Num) -> Num {
    along(&MOST, kind)
}

/// The kind that covers this share of the sky, and is otherwise the one asked for. Banks that are
/// to cover more than they can become more of a deck.
pub(super) fn covering(kind: Num, share: Num) -> Num {
    if kind >= HEAPS || share <= most(kind) {
        return kind;
    }
    along(&MOST.map(|(kind, most)| (-most, kind))[..5], -share)
}

/// What each coverage of the model covers, as a part of the most that the kind can: a storm's deck,
/// an overcast one, one that breaks into banks, and banks.
#[cfg(feature = "outdoors")]
const FILLED: [(f32, [f32; 4]); 15] = [
    (0.0, [0.0, 0.0, 0.0, 0.0]),
    (0.2, [0.0, 0.0, 0.03, 0.05]),
    (0.3, [0.0, 0.0, 0.18, 0.23]),
    (0.4, [0.0, 0.0, 0.42, 0.51]),
    (0.45, [0.0, 0.0, 0.5, 0.6]),
    (0.5, [0.0, 0.0, 0.6, 0.73]),
    (0.55, [0.01, 0.01, 0.68, 0.85]),
    (0.6, [0.13, 0.08, 0.73, 0.93]),
    (0.65, [0.42, 0.32, 0.78, 0.97]),
    (0.7, [0.68, 0.5, 0.83, 0.985]),
    (0.75, [0.8, 0.69, 0.89, 0.99]),
    (0.8, [0.92, 0.84, 0.97, 0.993]),
    (0.85, [0.985, 0.98, 0.985, 0.996]),
    (0.9, [0.995, 0.995, 0.995, 0.998]),
    (1.0, [1.0, 1.0, 1.0, 1.0]),
];
/// The kinds that these columns were measured at.
#[cfg(feature = "outdoors")]
const COLUMNS: [f32; 4] = [0.0, 0.333, 0.45, 0.667];

/// The coverage of the cloud model that covers this share of the sky with this kind of cloud.
#[cfg(feature = "outdoors")]
pub(super) fn coverage(kind: Num, share: Num) -> Num {
    let part = (share / most(kind)).min(Num::ONE);
    let filled = FILLED.map(|(coverage, columns)| {
        let at = |column: usize| (COLUMNS[column], columns[column]);
        (along(&[at(0), at(1), at(2), at(3)], kind).float(), coverage)
    });
    let banked = along(&filled, part);
    // The first heaps show at a fifth, and there are many more of them at a half.
    let heaps = along(&[(0.0, 0.0), (0.05, 0.22), (0.42, 0.45), (1.0, 1.0)], part);
    banked + (heaps - banked) * super::part(kind, HEAPS.float(), 1.0)
}
