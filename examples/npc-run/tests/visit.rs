//! The reference visit reproduces its retained digests and witnesses: 10 ground animals taking
//! turns at 3 drinking spots via a drink routine, an alarm interrupting at least 2 walking and 1
//! drinking without leaking spots, and a guard whose search routine sweeps 4 places and times out
//! before the fourth.

const RETAINED: &str = include_str!("fixtures/visit-digests.txt");

fn check(straight: bool, parallel: bool) {
    let result = herd_3d::run_visit(straight, parallel, None);
    assert_eq!(
        RETAINED.lines().count(),
        result.timeline.len(),
        "visit trace length"
    );
    for (i, (digest, retained)) in result.timeline.iter().zip(RETAINED.lines()).enumerate() {
        let tick = i + 1;
        assert_eq!(
            format!("{tick} {digest:016x}"),
            retained,
            "visit tick {tick}"
        );
    }
    assert_eq!(result.crowded_ticks, 0, "two holders at one spot");
    assert_eq!(
        result.unheld_drink_ticks, 0,
        "drinking or head-up animal without holding a spot"
    );
    assert_eq!(
        result.leaked_spot_ticks, 0,
        "animal outside drink routine holding a spot"
    );
    assert!(
        result.interrupted_walking.len() >= 2,
        "at least two animals interrupted while walking to a spot: {:?}",
        result.interrupted_walking
    );
    assert!(
        !result.interrupted_drinking.is_empty(),
        "at least one animal interrupted while drinking: {:?}",
        result.interrupted_drinking
    );
    assert!(
        result.completed_drinks > 0,
        "at least one animal completed a drink routine"
    );
    assert!(
        result.guard_timed_out > 0,
        "guard search routine timed out before the fourth sweep"
    );
    if straight {
        assert_eq!(result.changed_rewinds, 0);
    } else {
        assert_eq!(result.changed_rewinds, 1, "rewind replay changed a digest");
    }
    assert_eq!(
        result.parallel_jobs > 0,
        parallel && !cfg!(target_arch = "wasm32")
    );
}

#[test]
fn recorded_visit_reproduces_every_retained_tick_after_replay() {
    check(false, false);
}

#[test]
fn straight_visit_reproduces_the_retained_ticks() {
    check(true, false);
}

#[test]
fn parallel_visit_reproduces_the_retained_ticks_after_replay() {
    check(false, true);
}

#[test]
fn why_visit_prints_scores_and_routine_state() {
    let text = npc_run::why_visit(Some(0), Some(80));
    assert!(text.contains("Routine:"), "{text}");
    assert!(text.contains("#0 tick "), "{text}");
}
