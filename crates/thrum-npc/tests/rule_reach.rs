//! A rule reaches the choice and the spots directly: a mark that scores the character at its
//! next think pass with the record's reason an event, wherever the rule stands, and closing and
//! opening an owner's spots by a tag.

use thrum_npc::{ClaimEnd, ClaimEnded, Entity, Find, Reason, SpotRef};
use thrum_sim3d::Vector3 as V;

use crate::{
    minds::{Config, Placement, run},
    smart::{BENCH, DRINK, SEAT, fixture},
    support::n,
};

#[test]
fn a_marked_character_scores_at_its_next_think_pass_with_an_event_as_its_reason() {
    for placement in [Placement::Above, Placement::Below] {
        let marked = Config {
            placement,
            stay: 1000,
            record: true,
            marks: vec![(7, 4), (7, 6)],
            ..Config::new(10, 5, 12)
        };
        let unmarked = Config {
            marks: vec![],
            ..marked.clone()
        };
        let ticks = run(&marked);
        let plain = run(&unmarked);
        let pass = if placement == Placement::Above { 7 } else { 8 };
        // Characters 4 and 6 would next think on ticks 9 and 11.
        let at = &ticks[pass - 1];
        for slot in [4, 6] {
            assert!(
                at.scored.contains(&slot),
                "{placement:?}: {slot} scored at {pass}"
            );
            let why = at
                .whys
                .iter()
                .find(|w| w.character == Entity(slot))
                .unwrap();
            assert_eq!(why.reason, Some(Reason::Event("called")), "{placement:?}");
            assert!(!plain[pass - 1].scored.contains(&slot));
        }
        // The mark stands in the encoded state until that pass: through tick 7 when the rule is
        // below the pass, and never past a tick's end when it is above.
        for tick in 1..=12 {
            let expected: Vec<u32> = if placement == Placement::Below && tick == 7 {
                vec![4, 6]
            } else {
                vec![]
            };
            assert_eq!(
                ticks[tick - 1].marked,
                expected,
                "{placement:?} tick {tick}"
            );
        }
        if placement == Placement::Below {
            assert_ne!(
                ticks[6].digest, plain[6].digest,
                "the mark is in the digest"
            );
        }
        assert_eq!(
            ticks[5].digest, plain[5].digest,
            "nothing differs before the mark"
        );
    }
}

fn seat(index: u16) -> SpotRef {
    SpotRef {
        owner: BENCH,
        index,
    }
}

#[test]
fn closing_by_a_tag_ends_only_those_claims_and_opening_offers_them_again() {
    let mut spots = fixture();
    let mut events = Vec::new();
    // The bench's spots: two seats, then a seat that is also a drinking place.
    spots.claim(seat(0), Entity(1)).unwrap();
    spots.claim(seat(2), Entity(2)).unwrap();
    assert!(spots.close(BENCH, Some(DRINK), &mut events));
    assert_eq!(
        events,
        vec![ClaimEnded {
            holder: Entity(2),
            spot: seat(2),
            why: ClaimEnd::Closed
        }]
    );
    assert_eq!(
        spots.holder(seat(0)),
        Some(Entity(1)),
        "a seat without the tag stays claimed"
    );
    let drink = Find::nearest(Entity(9), DRINK, V::new(n(0), n(0), n(9)), n(3));
    assert_eq!(
        spots.find(&drink, |_| false),
        None,
        "the find offers none of them"
    );
    let seats = Find::nearest(Entity(9), SEAT, V::new(n(1), n(0), n(8)), n(3));
    assert_eq!(
        spots.find(&seats, |_| false).map(|f| f.spot),
        Some(seat(1)),
        "still offered"
    );
    assert_eq!(spots.claim(seat(2), Entity(3)), Err(ClaimEnd::Closed));
    assert!(spots.open(BENCH, Some(DRINK)));
    assert_eq!(spots.find(&drink, |_| false).map(|f| f.spot), Some(seat(2)));
    assert_eq!(spots.holder(seat(0)), Some(Entity(1)));
}
