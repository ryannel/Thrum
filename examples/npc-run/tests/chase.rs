//! The reference chase reproduces its retained digests and counts every known-target, lost,
//! search-from-last-known, telling, makerless-noise, recency-refusal, and rewind witness.

const RETAINED: &str = include_str!("fixtures/chase-digests.txt");

fn check(straight: bool, parallel: bool) {
    let result = herd_3d::run_chase(straight, parallel);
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
            "chase tick {tick}"
        );
    }
    assert!(result.guards >= 4, "guards {}", result.guards);
    assert_eq!(
        result.wrong_steering_target_ticks, 0,
        "guard on go-to or pursue about a percept must steer to percept place"
    );
    assert!(result.lost_steps > 0, "a step failed as lost");
    assert_eq!(
        result.guard0_lost_steps, 1,
        "Guard 0 loses the walker once at the corner"
    );
    assert!(
        result.search_from_last_known > 0,
        "search begun within arrival distance of lost target's last known place"
    );
    assert_eq!(
        result.guard0_search_from_last_known, 1,
        "Guard 0 begins searching within arrival distance of the corner"
    );
    assert_eq!(
        result.set_out_for_told, 1,
        "Guard 1 sets out for the told place once without looping"
    );
    assert_eq!(
        result.set_out_for_place, 1,
        "Guard 2 sets out for the makerless noise place once"
    );
    assert!(
        result.investigate_succeeded > 0,
        "Guard 2 completes investigate (ForgetTarget + look about) as Succeeded"
    );
    assert_eq!(
        result.investigate_interrupted, 0,
        "post-ForgetTarget steps must not be interrupted"
    );
    assert!(
        result.told_refused > 0,
        "a told percept refused because the hearer's own was newer"
    );
    assert_eq!(result.changed_rewinds, usize::from(!straight));
    assert_eq!(
        result.parallel_jobs > 0,
        parallel && !cfg!(target_arch = "wasm32")
    );
}

#[test]
fn recorded_chase_reproduces_every_retained_tick_after_replay() {
    check(false, false);
}

#[test]
fn straight_chase_reproduces_the_retained_ticks() {
    check(true, false);
}

#[test]
fn parallel_chase_reproduces_the_retained_ticks_after_replay() {
    check(false, true);
}
