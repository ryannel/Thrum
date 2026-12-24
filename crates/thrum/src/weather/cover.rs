//! How much of the sky each kind of cloud covers.
//!
//! A rule asks for a share of the sky. The cloud model has a coverage of its own, and what a given
//! coverage covers depends on the kind of cloud: a deck is empty below 0.55 and closed above 0.9,
//! and broken banks are never closed. So [`Conditions`](super::Conditions) holds the share, and these
//! tables turn it into what draws that share. Their numbers were measured on the model, as the part
//! of the sky above 3 degrees that hides what is behind it.

use super::along;
use crate::{Num, num};

/// The kinds at which heaps become banks.
const HEAPS: Num = num(0.5);

/// The largest share of the sky for each kind of cloud. From banks to heaps the number is a name
/// and not a measurement: heaps stand apart, and all of them together still leave most of a sky open.
const MOST: [(f32, f32); 7] = [
    (0.38, 1.0),
    (0.42, 0.94),
    (0.44, 0.78),
    (0.455, 0.612),
    (0.5, 0.45),
    (0.6, 0.72),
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
/// an overcast one and broken banks.
#[cfg(feature = "outdoors")]
const FILLED: [(f32, [f32; 3]); 9] = [
    (0.0, [0.0, 0.0, 0.0]),
    (0.6, [0.15, 0.09, 0.01]),
    (0.65, [0.37, 0.25, 0.04]),
    (0.7, [0.61, 0.47, 0.12]),
    (0.75, [0.82, 0.72, 0.35]),
    (0.8, [0.92, 0.88, 0.68]),
    (0.85, [0.985, 0.98, 0.9]),
    (0.9, [0.995, 0.995, 0.98]),
    (1.0, [1.0, 1.0, 1.0]),
];
/// The kinds that these columns were measured at.
#[cfg(feature = "outdoors")]
const COLUMNS: [f32; 3] = [0.0, 0.33, 0.455];

/// The coverage of the cloud model that covers this share of the sky with this kind of cloud.
#[cfg(feature = "outdoors")]
pub(super) fn coverage(kind: Num, share: Num) -> Num {
    let part = (share / most(kind)).min(Num::ONE);
    let [thinner, broken] =
        [0, 1].map(|at| super::part(kind, COLUMNS[at], COLUMNS[at + 1]).float());
    let filled = FILLED.map(|(coverage, [storm, deck, banks])| {
        let filled = storm + (deck - storm) * thinner + (banks - deck) * broken;
        (filled, coverage)
    });
    let banked = along(&filled, part);
    // The first heaps show at a third, and there are many more of them at a half.
    let heaps = along(&[(0.0, 0.0), (0.05, 0.33), (0.42, 0.42), (1.0, 1.0)], part);
    banked + (heaps - banked) * super::part(kind, HEAPS.float(), 0.6)
}
