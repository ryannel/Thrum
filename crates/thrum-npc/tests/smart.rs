//! Smart objects reserve as the design says: find by tag, distance and owner order; claims from a
//! serial rule answered at once; claims in a parallel pass settled in entity order; ending a
//! claim by release, disable, close, evict and despawn; and claims as world state.

use thrum_core::profile::{StateBytes, StateDecode, StateEncode, StateReader};
use thrum_npc::{
    ClaimEnd, ClaimEnded, ClaimRequests, Entity, Find, Owner, Pose, Spot, SpotRef, SpotTag, Spots,
};
use thrum_sim3d::Vector3 as V;

use crate::support::{executor, n, v};

pub(crate) const DRINK: SpotTag = SpotTag::bit(0);
const PERCH: SpotTag = SpotTag::bit(1);
pub(crate) const SEAT: SpotTag = SpotTag::bit(2);

const TROUGH: Owner = Owner::Entity(Entity(1));
pub(crate) const BENCH: Owner = Owner::Entity(Entity(3));
const POST: Owner = Owner::Entity(Entity(5));
const BANK: Owner = Owner::Piece(0);

fn spot(owner: Owner, index: u16) -> SpotRef {
    SpotRef { owner, index }
}

/// Owners with one to three spots and one level piece. The trough's spot and the bank's first
/// spot are both 4 from the origin, as are the bench's first two spots.
pub(crate) fn fixture() -> Spots {
    let mut spots = Spots::new();
    spots
        .place(TROUGH, Pose::at(v(4, 0, 0)), &[Spot::at(v(0, 0, 0), DRINK)])
        .expect("fixture owner");
    spots
        .place(
            BENCH,
            Pose::at(v(0, 0, 8)),
            &[
                Spot::at(v(-1, 0, 0), SEAT),
                Spot::at(v(1, 0, 0), SEAT),
                Spot::at(v(0, 0, 1), SEAT.with(DRINK)),
            ],
        )
        .expect("fixture owner");
    spots
        .place(
            POST,
            Pose::at(v(0, 3, -6)),
            &[Spot::at(v(0, 0, 0), PERCH), Spot::at(v(0, 1, 0), PERCH)],
        )
        .expect("fixture owner");
    spots
        .place(
            BANK,
            Pose::at(v(-4, 0, 0)),
            &[Spot::at(v(0, 0, 0), DRINK), Spot::at(v(-6, 0, 0), DRINK)],
        )
        .expect("fixture owner");
    spots
}

const ME: Entity = Entity(10);
const YOU: Entity = Entity(11);
const THEM: Entity = Entity(12);

fn near(tag: SpotTag, radius: i32) -> Find {
    Find::nearest(ME, tag, V::ZERO, n(radius))
}

fn found(spots: &Spots, question: Find) -> Option<SpotRef> {
    spots.find(&question, |_| false).map(|f| f.spot)
}

#[test]
fn find_orders_by_distance_then_owner_then_place() {
    let mut spots = fixture();
    // Trough (entity 1) and bank spot 0 (a piece) are both 4 away: the entity comes first.
    assert_eq!(found(&spots, near(DRINK, 20)), Some(spot(TROUGH, 0)));
    spots.claim(spot(TROUGH, 0), YOU).unwrap();
    assert_eq!(found(&spots, near(DRINK, 20)), Some(spot(BANK, 0)));
    spots.claim(spot(BANK, 0), YOU).unwrap();
    // Next nearest drinking places: the bench's third spot at 9, then the bank's second at 10.
    assert_eq!(found(&spots, near(DRINK, 20)), Some(spot(BENCH, 2)));
    // The bench's first two seats are equally near: the first place on the owner wins.
    assert_eq!(found(&spots, near(SEAT, 20)), Some(spot(BENCH, 0)));
    let answer = spots.find(&near(SEAT, 20), |_| false).unwrap();
    assert_eq!(answer.place, v(-1, 0, 8));
    assert_eq!(answer.holder, None);
}

#[test]
fn find_narrows_to_an_owner_a_least_distance_and_the_callers_test() {
    let spots = fixture();
    assert_eq!(found(&spots, near(DRINK, 20).of(BANK)), Some(spot(BANK, 0)));
    assert_eq!(found(&spots, near(PERCH, 20).of(BANK)), None);
    assert_eq!(found(&spots, near(DRINK, 20).of(Owner::Piece(9))), None);
    // At least 5 away: the trough and the bank's first spot are too near.
    assert_eq!(
        found(&spots, near(DRINK, 20).at_least(n(5))),
        Some(spot(BENCH, 2))
    );
    assert_eq!(found(&spots, near(DRINK, 20).at_least(n(11))), None);
    // The caller refuses entity owners: only the bank is left.
    let refuse = |owner: Owner| matches!(owner, Owner::Entity(_));
    assert_eq!(
        spots.find(&near(DRINK, 20), refuse).map(|f| f.spot),
        Some(spot(BANK, 0))
    );
}

#[test]
fn find_returns_none_held_by_others_or_out_of_reach_and_never_a_wrong_spot() {
    let mut spots = fixture();
    // Out of reach: the nearest drinking place is 4 away.
    assert_eq!(found(&spots, near(DRINK, 3)), None);
    assert_eq!(
        found(&spots, near(DRINK, 4)),
        Some(spot(TROUGH, 0)),
        "a spot exactly at the radius is within it"
    );
    // Every drinking place held by another.
    for s in [
        spot(TROUGH, 0),
        spot(BANK, 0),
        spot(BANK, 1),
        spot(BENCH, 2),
    ] {
        spots.claim(s, YOU).unwrap();
    }
    assert_eq!(found(&spots, near(DRINK, 50)), None);
    // Unless the question asks for held spots too, which come with their holders.
    let held = spots.find(&near(DRINK, 50).held_too(), |_| false).unwrap();
    assert_eq!((held.spot, held.holder), (spot(TROUGH, 0), Some(YOU)));
    // Never a spot of another tag, a disabled owner or closed spots.
    let mut spots = fixture();
    let mut events = Vec::new();
    assert!(spots.set_enabled(TROUGH, false, &mut events));
    assert!(spots.close(BANK, None, &mut events));
    assert!(events.is_empty(), "nothing was held");
    assert_eq!(found(&spots, near(DRINK, 50)), Some(spot(BENCH, 2)));
    assert!(spots.close(BENCH, Some(DRINK), &mut events));
    assert_eq!(found(&spots, near(DRINK, 50)), None);
    assert_eq!(
        found(&spots, near(SEAT, 50)),
        Some(spot(BENCH, 0)),
        "the bench's seats without the tag stay open"
    );
    assert_eq!(
        found(&spots, near(SpotTag(0), 50)),
        None,
        "an empty tag matches nothing"
    );
}

#[test]
fn a_spot_the_asker_holds_is_offered_to_it_as_free() {
    let mut spots = fixture();
    spots.claim(spot(TROUGH, 0), ME).unwrap();
    let mine = spots.find(&near(DRINK, 20), |_| false).unwrap();
    assert_eq!((mine.spot, mine.holder), (spot(TROUGH, 0), None));
    let theirs = Find::nearest(YOU, DRINK, V::ZERO, n(20));
    assert_eq!(found(&spots, theirs), Some(spot(BANK, 0)));
    // Claiming it again keeps it.
    assert_eq!(spots.claim(spot(TROUGH, 0), ME), Ok(()));
    assert_eq!(spots.holder(spot(TROUGH, 0)), Some(ME));
}

#[test]
fn a_serial_claim_is_answered_in_the_call_and_the_earlier_call_holds() {
    for _ in 0..3 {
        let mut spots = fixture();
        // Two characters claim one spot in one tick: the first call holds it, the later is refused.
        assert_eq!(spots.claim(spot(BANK, 1), YOU), Ok(()));
        assert_eq!(spots.claim(spot(BANK, 1), ME), Err(ClaimEnd::Taken));
        assert_eq!(spots.holder(spot(BANK, 1)), Some(YOU));
        // And the other way round, the other character.
        let mut spots = fixture();
        assert_eq!(spots.claim(spot(BANK, 1), ME), Ok(()));
        assert_eq!(spots.claim(spot(BANK, 1), YOU), Err(ClaimEnd::Taken));
        assert_eq!(spots.holder(spot(BANK, 1)), Some(ME));
    }
    let mut spots = fixture();
    assert_eq!(
        spots.claim(spot(Owner::Piece(7), 0), ME),
        Err(ClaimEnd::Gone)
    );
    assert_eq!(spots.claim(spot(BANK, 9), ME), Err(ClaimEnd::Gone));
}

/// One parallel pass: each character asks for the spots in its row, on one worker or many, and
/// the pass settles when it ends.
fn settle_pass(rows: &[(Entity, Vec<SpotRef>)], many: bool) -> (Spots, Vec<ClaimEnded>) {
    let mut spots = fixture();
    let mut jobs: Vec<(Entity, Vec<SpotRef>, ClaimRequests)> = rows
        .iter()
        .map(|(who, wants)| (*who, wants.clone(), ClaimRequests::default()))
        .collect();
    executor(many).for_each_query_row(&mut jobs, |(who, wants, requests)| {
        for &want in wants.iter() {
            requests.request(*who, want);
        }
    });
    let mut all = ClaimRequests::default();
    for (_, _, requests) in &mut jobs {
        all.append(requests);
    }
    let mut events = Vec::new();
    spots.settle(&mut all, &mut events);
    assert!(all.is_empty());
    (spots, events)
}

#[test]
fn parallel_claims_settle_in_entity_order_whatever_the_order_asked() {
    let wanted = spot(BANK, 0);
    let rows = vec![
        (THEM, vec![wanted, spot(POST, 0)]),
        (YOU, vec![wanted]),
        (ME, vec![wanted, wanted]),
    ];
    let mut reversed = rows.clone();
    reversed.reverse();
    let mut answers = Vec::new();
    for many in [false, true] {
        for order in [&rows, &reversed] {
            answers.push(settle_pass(order, many));
        }
    }
    for (spots, events) in &answers {
        assert_eq!(
            spots.holder(wanted),
            Some(ME),
            "the earliest in entity order"
        );
        assert_eq!(spots.holder(spot(POST, 0)), Some(THEM));
        // One event for each other character, naming the spot, even for a repeated request.
        assert_eq!(
            events,
            &vec![
                ClaimEnded {
                    holder: YOU,
                    spot: wanted,
                    why: ClaimEnd::Settled
                },
                ClaimEnded {
                    holder: THEM,
                    spot: wanted,
                    why: ClaimEnd::Settled
                },
            ]
        );
        assert_eq!(spots, &answers[0].0);
    }
}

#[test]
fn a_release_frees_the_spot_for_the_next_call() {
    let mut spots = fixture();
    spots.claim(spot(POST, 1), ME).unwrap();
    assert!(
        !spots.release(spot(POST, 1), YOU),
        "only its holder releases it"
    );
    assert_eq!(spots.claim(spot(POST, 1), YOU), Err(ClaimEnd::Taken));
    assert!(spots.release(spot(POST, 1), ME));
    assert_eq!(spots.claim(spot(POST, 1), YOU), Ok(()));
    assert_eq!(spots.held_by(YOU).collect::<Vec<_>>(), vec![spot(POST, 1)]);
}

fn ended(holder: Entity, spot: SpotRef, why: ClaimEnd) -> ClaimEnded {
    ClaimEnded { holder, spot, why }
}

#[test]
fn disabling_despawning_or_closing_an_owner_ends_its_claims_with_one_event_each() {
    let mut spots = fixture();
    let mut events = Vec::new();
    spots.claim(spot(BENCH, 0), ME).unwrap();
    spots.claim(spot(BENCH, 2), YOU).unwrap();
    spots.claim(spot(TROUGH, 0), THEM).unwrap();
    // Disable: both bench holders get an event; enabling makes the spots findable again.
    assert!(spots.set_enabled(BENCH, false, &mut events));
    assert_eq!(
        events,
        vec![
            ended(ME, spot(BENCH, 0), ClaimEnd::Disabled),
            ended(YOU, spot(BENCH, 2), ClaimEnd::Disabled)
        ]
    );
    assert_eq!(spots.claim(spot(BENCH, 0), ME), Err(ClaimEnd::Disabled));
    assert_eq!(found(&spots, near(SEAT, 50)), None);
    spots.set_enabled(BENCH, true, &mut events);
    assert_eq!(found(&spots, near(SEAT, 50)), Some(spot(BENCH, 0)));
    assert_eq!(events.len(), 2, "enabling sends nothing");
    // Close: the holder gets an event; opening makes it findable again.
    events.clear();
    spots.close(TROUGH, None, &mut events);
    assert_eq!(events, vec![ended(THEM, spot(TROUGH, 0), ClaimEnd::Closed)]);
    assert_eq!(spots.claim(spot(TROUGH, 0), THEM), Err(ClaimEnd::Closed));
    assert!(spots.open(TROUGH, None));
    assert_eq!(found(&spots, near(DRINK, 50)), Some(spot(TROUGH, 0)));
    // Despawn: the spots leave with their owner, and each holder gets an event.
    events.clear();
    spots.claim(spot(POST, 0), ME).unwrap();
    spots.claim(spot(POST, 1), YOU).unwrap();
    spots.owner_despawned(POST, &mut events);
    assert_eq!(
        events,
        vec![
            ended(ME, spot(POST, 0), ClaimEnd::Gone),
            ended(YOU, spot(POST, 1), ClaimEnd::Gone)
        ]
    );
    assert_eq!(found(&spots, near(PERCH, 50)), None);
    assert_eq!(spots.claim(spot(POST, 0), ME), Err(ClaimEnd::Gone));
    // A rule ends one claim, as a stag turns a hind off the bank, and claims it in the same rule.
    events.clear();
    spots.claim(spot(BANK, 0), ME).unwrap();
    spots.evict(spot(BANK, 0), &mut events);
    assert_eq!(spots.claim(spot(BANK, 0), THEM), Ok(()));
    assert_eq!(events, vec![ended(ME, spot(BANK, 0), ClaimEnd::Evicted)]);
}

#[test]
fn despawning_a_holder_frees_its_spot() {
    let mut spots = fixture();
    spots.claim(spot(BANK, 0), ME).unwrap();
    spots.claim(spot(BANK, 1), ME).unwrap();
    spots.holder_despawned(ME);
    assert_eq!(spots.holders().count(), 0);
    assert_eq!(spots.claim(spot(BANK, 1), YOU), Ok(()));
}

/// Characters 20 to 27 claim, release and lose spots over 200 ticks, serially and in parallel
/// passes, while owners close, open, disable and enable; every tick the holders are counted
/// against what each character believes it holds.
#[test]
fn in_every_tick_of_a_churning_run_no_spot_has_two_holders() {
    let mut spots = fixture();
    let all: Vec<SpotRef> = [(TROUGH, 1), (BENCH, 3), (POST, 2), (BANK, 2)]
        .iter()
        .flat_map(|&(owner, count)| (0..count).map(move |i| spot(owner, i)))
        .collect();
    let mut believed: Vec<Vec<SpotRef>> = vec![Vec::new(); 8];
    let mut events = Vec::new();
    let mut granted = 0;
    let mut refused = 0;
    for tick in 0_u32..200 {
        let pick = |k: u32| all[((tick * 7 + k * 13) % 8) as usize];
        events.clear();
        if tick % 2 == 0 {
            for k in 0_u32..8 {
                let who = Entity(20 + k);
                match spots.claim(pick(k), who) {
                    Ok(()) => {
                        granted += 1;
                        if !believed[k as usize].contains(&pick(k)) {
                            believed[k as usize].push(pick(k));
                        }
                    }
                    Err(_) => refused += 1,
                }
            }
        } else {
            let mut requests = ClaimRequests::default();
            for k in (0_u32..8).rev() {
                requests.request(Entity(20 + k), pick(k / 2));
            }
            spots.settle(&mut requests, &mut events);
            for k in 0_u32..8 {
                if spots.holder(pick(k / 2)) == Some(Entity(20 + k))
                    && !believed[k as usize].contains(&pick(k / 2))
                {
                    believed[k as usize].push(pick(k / 2));
                }
            }
        }
        match tick % 23 {
            5 => drop(spots.close(BENCH, Some(SEAT), &mut events)),
            9 => drop(spots.open(BENCH, Some(SEAT))),
            13 => drop(spots.set_enabled(BANK, false, &mut events)),
            17 => drop(spots.set_enabled(BANK, true, &mut events)),
            19 => {
                let k = tick % 8;
                for s in std::mem::take(&mut believed[k as usize]) {
                    assert!(spots.release(s, Entity(20 + k)));
                }
            }
            _ => {}
        }
        for event in &events {
            let k = (event.holder.0 - 20) as usize;
            believed[k].retain(|s| *s != event.spot);
        }
        // Every held spot has exactly the one holder that believes it holds it.
        let mut holders: Vec<(SpotRef, Entity)> = spots.holders().collect();
        holders.sort_unstable();
        let mut beliefs: Vec<(SpotRef, Entity)> = believed
            .iter()
            .enumerate()
            .flat_map(|(k, list)| {
                list.iter()
                    .map(move |s| (*s, Entity(20 + u32::try_from(k).expect("eight"))))
            })
            .collect();
        beliefs.sort_unstable();
        assert_eq!(holders, beliefs, "tick {tick}");
        for pair in holders.windows(2) {
            assert_ne!(pair[0].0, pair[1].0, "tick {tick}: a spot with two holders");
        }
    }
    assert!(granted > 0 && refused > 0);
}

fn encode(spots: &Spots) -> Vec<u8> {
    let mut bytes = StateBytes::new(1 << 16);
    bytes.record(|digest| spots.encode(digest));
    bytes.into_bytes().expect("within the limit")
}

#[test]
fn claims_are_world_state() {
    let mut spots = fixture();
    let free = encode(&spots);
    spots.claim(spot(BANK, 1), ME).unwrap();
    let held = encode(&spots);
    assert_ne!(
        free, held,
        "the encoded state differs between a spot claimed and free"
    );
    let mut reader = StateReader::new(&free, 1 << 20).unwrap();
    let before = Spots::decode(&mut reader).unwrap();
    assert_eq!(
        before.holder(spot(BANK, 1)),
        None,
        "decoded from before the claim, it is free"
    );
    assert_eq!(before, fixture());
    let mut reader = StateReader::new(&held, 1 << 20).unwrap();
    assert_eq!(Spots::decode(&mut reader).unwrap(), spots);
    // Closing and disabling are world state too.
    let mut events = Vec::new();
    spots.close(BANK, Some(DRINK), &mut events);
    assert_ne!(encode(&spots), held);
}
