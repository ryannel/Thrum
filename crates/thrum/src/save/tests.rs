use super::{SaveType, SlotBytes, check_bytes};
use crate::{Loaded, content::Catalog, prelude::*};

#[derive(Data, Default)]
struct Lap {
    time: Num,
}

#[derive(Data)]
enum Medal {
    None,
    Silver { laps: u32 },
}

#[derive(Save)]
struct Best {
    laps: List<Lap, 4>,
    medal: Medal,
    kept: Kept<Transform2d>,
}

/// `Best` and what it holds, moved, explained and opened up.
mod edited {
    use crate::prelude::*;

    /// One lap.
    #[derive(Data, Default)]
    pub(super) struct Lap {
        /// How long it took.
        #[warn(dead_code)]
        pub(super) time: Num,
    }

    /// What the player won.
    #[derive(Data)]
    pub(super) enum Medal {
        /// Nothing yet.
        None,
        Silver {
            /// Over this many laps.
            laps: u32,
        },
    }

    /// Renamed too: the slot, not the type, says whose save it is.
    #[derive(Save)]
    pub(super) struct Records {
        /// The fastest first.
        pub(super) laps: List<Lap, 4>,
        pub(super) medal: Medal,
        pub(super) kept: Kept<Transform2d>,
    }
}

/// Another type, name or order of a field each make another save.
mod changed {
    use super::Lap;
    use crate::prelude::*;

    #[derive(Save)]
    pub(super) struct Longer(pub(super) List<Lap, 5>);
    #[derive(Save)]
    pub(super) struct Shorter(pub(super) List<Lap, 4>);
    #[derive(Save)]
    pub(super) struct Named {
        pub(super) laps: List<Lap, 4>,
    }
    #[derive(Save)]
    pub(super) struct Renamed {
        pub(super) times: List<Lap, 4>,
    }
    #[derive(Save)]
    pub(super) enum Choice {
        A(u32),
        B(u32),
    }
    #[derive(Save)]
    pub(super) enum Swapped {
        B(u32),
        A(u32),
    }
}

#[test]
fn a_save_is_known_by_its_fields_names_and_types() {
    assert_eq!(Best::LAYOUT, edited::Records::LAYOUT);
    assert_ne!(Best::FORMER_LAYOUT, edited::Records::FORMER_LAYOUT);
    assert_eq!(Medal::SAVED_ID, edited::Medal::SAVED_ID);
    let layouts = [
        Best::LAYOUT,
        changed::Longer::LAYOUT,
        changed::Shorter::LAYOUT,
        changed::Named::LAYOUT,
        changed::Renamed::LAYOUT,
        changed::Choice::LAYOUT,
        changed::Swapped::LAYOUT,
    ];
    for (index, layout) in layouts.iter().enumerate() {
        assert!(!layouts[..index].contains(layout), "{index}");
    }
}

/// The slot as a Thrum before this identity wrote it.
pub(crate) fn former<T: SaveType>(value: &T) -> SlotBytes {
    let SlotBytes(mut bytes) = SlotBytes::encode(value).expect("test fixture");
    bytes[12..28].copy_from_slice(&T::FORMER_LAYOUT.to_le_bytes());
    let checksum = check_bytes(&bytes[..28], &bytes[36..]);
    bytes[28..36].copy_from_slice(&checksum.to_le_bytes());
    SlotBytes(bytes)
}

#[test]
fn a_slot_written_before_this_identity_still_opens() {
    let mut laps = List::new();
    assert!(laps.push(Lap { time: num(31.5) }));
    let best = Best {
        laps,
        medal: Medal::Silver { laps: 3 },
        kept: Kept::none(),
    };
    let old = former(&best);
    assert!(old.is_former::<Best>());
    assert!(!SlotBytes::encode(&best).unwrap().is_former::<Best>());
    assert_eq!(old.read::<Best>(&Catalog::default()), Loaded::Ready(best));
    // That identity covered the comments, so nothing tells such a slot from another layout once they change.
    assert!(matches!(
        old.read::<edited::Records>(&Catalog::default()),
        Loaded::Failed(_)
    ));
}
