//! The reference trek's retained world digests, reproduced after its rewinds,
//! straight with corrected orders and with the rules scheduled in parallel,
//! and its witnesses, each counted on the run.

use thrum_core::profile::{Digest, StateBytes, StateDecode, StateEncode, StateReader};
use trek_3d::{REWINDS, TICKS, TraceResult, WINDOW, Witnesses, predicted_ticks, run};

const RETAINED: &str = include_str!("fixtures/trek-digests.txt");

/// The first tick whose digest differs from the retained one, as the
/// conformance command reports it.
fn first_difference(retained: &str, result: &TraceResult) -> Option<String> {
    let actual: Vec<String> = result
        .timeline()
        .iter()
        .enumerate()
        .map(|(i, digest)| format!("{} {digest:016x}", i + 1))
        .collect();
    let mut expected = retained.lines();
    let mut tick = 0;
    loop {
        tick += 1;
        match (expected.next(), actual.get(tick - 1).map(String::as_str)) {
            (None, None) => return None,
            (want, got) if want == got => (),
            (want, got) => {
                return Some(format!("trek tick {tick}: retained {want:?}, got {got:?}"));
            }
        }
    }
}

fn final_witnesses(witnesses: Witnesses) -> [usize; 3] {
    [
        witnesses.built_on_demand,
        witnesses.stale_replaced,
        witnesses.incomplete_extended,
    ]
}

#[test]
fn the_recorded_trek_reproduces_every_retained_tick_after_its_rewinds() {
    let result = run(false, false);
    assert_eq!(RETAINED.lines().count(), result.ticks.len(), "trek length");
    assert_eq!(first_difference(RETAINED, &result), None);
    let w = result.witnesses;
    assert!(final_witnesses(w).iter().all(|&count| count > 0), "{w:?}");
    assert_eq!(w.changed_rewinds, REWINDS.len(), "{w:?}");
    assert!(w.abandoned_usable > 0, "{w:?}");
    assert!(w.abandoned_generation > 0, "{w:?}");
    assert_eq!(result.parallel_jobs, 0);
}

#[test]
fn a_straight_corrected_run_and_a_parallel_run_give_the_retained_digests() {
    let straight = run(true, false);
    assert_eq!(first_difference(RETAINED, &straight), None, "straight");
    let w = straight.witnesses;
    assert!(final_witnesses(w).iter().all(|&count| count > 0), "{w:?}");
    assert_eq!(
        [
            w.changed_rewinds,
            w.abandoned_usable,
            w.abandoned_generation
        ],
        [0; 3],
        "a straight run has no rewinds"
    );
    let parallel = run(false, true);
    assert_eq!(first_difference(RETAINED, &parallel), None, "parallel");
    assert!(
        parallel.parallel_jobs > 0,
        "the parallel run dispatched no walker jobs"
    );
    // The witnesses of the timeline a run ends with are the same in every run.
    assert_eq!(final_witnesses(parallel.witnesses), final_witnesses(w));
}

#[test]
fn a_changed_retained_digest_names_its_tick() {
    let result = run(true, false);
    let tick = RETAINED.lines().count() / 2 + 1;
    let changed: String = RETAINED
        .lines()
        .enumerate()
        .map(|(i, row)| {
            if i + 1 == tick {
                let (number, word) = row.split_once(' ').expect("a tick and a digest");
                let word = u64::from_str_radix(word, 16).expect("a hexadecimal digest") ^ 1;
                format!("{number} {word:016x}\n")
            } else {
                format!("{row}\n")
            }
        })
        .collect();
    let error = first_difference(&changed, &result).expect("the changed digest is refused");
    assert!(error.starts_with(&format!("trek tick {tick}:")), "{error}");
}

#[test]
fn every_predicted_order_is_corrected_by_a_rewind_and_the_rewinds_fit_the_trace() {
    let window = u64::try_from(WINDOW.get()).expect("a small window");
    let predicted = predicted_ticks();
    assert_ne!(predicted.len(), 0, "no predicted orders");
    for tick in predicted {
        assert!(
            REWINDS.iter().any(|&at| tick <= at && tick + window > at),
            "the predicted order of tick {tick} is outside every rewind"
        );
    }
    assert!(REWINDS.iter().all(|&at| at >= window && at <= TICKS));
}

#[test]
fn the_nav_state_is_in_every_ticks_resources_and_round_trips() {
    let result = run(true, false);
    let mut known = 0;
    for (i, tick) in result.ticks.iter().enumerate() {
        let mut whole = Digest::default();
        tick.state.encode(&mut whole);
        let mut bytes = StateBytes::new(1 << 20);
        bytes.record(|digest: &mut Digest<'_>| tick.state.encode(digest));
        let bytes = bytes.into_bytes().expect("the resources fit");
        let mut reader = StateReader::new(&bytes, 1 << 20).expect("a reader");
        let decoded = trek_3d::TrekState::decode(&mut reader).expect("the resources decode");
        assert_eq!(decoded, tick.state, "tick {}", i + 1);
        if tick
            .state
            .nav
            .iter()
            .any(|nav| nav.slots().next().is_some())
        {
            let mut without = tick.state.clone();
            without.nav = Default::default();
            let mut stripped = Digest::default();
            without.encode(&mut stripped);
            assert_ne!(whole.finish(), stripped.finish(), "tick {}", i + 1);
            known += 1;
        }
    }
    assert!(known > 0);
}
