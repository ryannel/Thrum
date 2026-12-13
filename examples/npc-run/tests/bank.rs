//! The reference bank reproduces its retained digests, and counts animals taking turns at the
//! drinking spots and perches: never two at one spot, a refused claim waiting, every animal
//! drinking or perching, the closed spot's holder told and choosing again, and the rewind
//! dropping the abandoned run's claim.

const RETAINED: &str = include_str!("fixtures/bank-digests.txt");

fn check(straight: bool, parallel: bool) {
    let result = herd_3d::run_bank(straight, parallel, None);
    assert_eq!(
        RETAINED.lines().count(),
        result.timeline.len(),
        "trace length"
    );
    for (i, (digest, retained)) in result.timeline.iter().zip(RETAINED.lines()).enumerate() {
        let tick = i + 1;
        assert_eq!(
            format!("{tick} {digest:016x}"),
            retained,
            "bank tick {tick}"
        );
    }
    assert_eq!(result.crowded_ticks, 0, "ticks with two animals at a spot");
    assert_eq!(result.pushed, 0, "an animal at its spot was moved");
    assert!(result.refused > 0, "no claim was refused");
    assert!(
        result.drank.iter().all(|&times| times > 0),
        "a deer never drank: {:?}",
        result.drank
    );
    assert!(
        result.perched.iter().all(|&times| times > 0),
        "a bird never perched: {:?}",
        result.perched
    );
    assert!(result.told_closed > 0, "no holder was told its spot closed");
    assert_eq!(
        result.chose_after_closed, result.told_closed,
        "every holder told its spot closed chose again"
    );
    assert!(result.claimed_target > 0);
    assert!(
        result.done_inside_stay > 0,
        "done never ended a minimum stay"
    );
    assert!(result.kept_by_bonus > 0, "the bonus never kept an option");
    assert!(
        result.held_by_stay > 0,
        "the minimum stay never held an option"
    );
    assert!(result.changed_on_event > 0, "no event changed an option");
    if straight {
        assert_eq!((result.changed_rewinds, result.dropped_claims), (0, 0));
    } else {
        assert_eq!(
            result.changed_rewinds, 1,
            "the correction changed the replay"
        );
        assert!(
            result.dropped_claims > 0,
            "the rewind kept the abandoned run's claim"
        );
    }
    assert_eq!(
        result.parallel_jobs > 0,
        parallel && !cfg!(target_arch = "wasm32")
    );
}

#[test]
fn recorded_bank_reproduces_every_retained_tick_after_replay() {
    check(false, false);
}

#[test]
fn straight_bank_reproduces_the_retained_ticks() {
    check(true, false);
}

#[test]
fn parallel_bank_reproduces_the_retained_ticks_after_replay() {
    check(false, true);
}

#[test]
fn the_record_names_the_winner_and_every_candidate() {
    let text = npc_run::why(Some(0), None);
    let mut lines = text.lines();
    let heading = lines.next().expect("a heading");
    assert!(heading.starts_with("#0 tick "), "{heading}");
    let candidates: Vec<&str> = lines.collect();
    assert!(candidates.len() >= 2, "{text}");
    assert_eq!(
        candidates
            .iter()
            .filter(|line| line.starts_with('>'))
            .count(),
        1,
        "{text}"
    );
}
