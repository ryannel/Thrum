//! The reference range reproduces its retained digests and counts every tier, waking, limit,
//! rewind, and steering-savings witness.

const RETAINED: &str = include_str!("fixtures/range-digests.txt");

fn check(straight: bool, parallel: bool) {
    let result = herd_3d::run_range(straight, parallel);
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
            "range tick {tick}"
        );
    }
    assert!(result.characters >= 200, "characters {}", result.characters);
    for (t, &count) in result.tier_character_ticks.iter().enumerate() {
        assert!(count > 0, "tier {t} must have character-ticks > 0");
    }
    assert!(result.moved_nearer > 0, "moved nearer");
    assert!(result.moved_farther > 0, "moved farther");
    assert!(result.woken_by_poi > 0, "woken by POI");
    // Every wake and every Dormant place is checked against the itinerary stepped tick by tick
    // from the start of the spell, wakes after a second fall included.
    assert!(
        result.woken_checked > result.woken_by_poi,
        "rule wake checked"
    );
    assert!(result.woken_after_refall > 0, "woken after a second fall");
    assert!(result.dormant_places_checked > 0, "Dormant places checked");
    assert_eq!(
        result.woken_at_itinerary_mismatch, 0,
        "woken at itinerary place"
    );
    assert_eq!(result.dormant_place_mismatch, 0, "Dormant place");
    assert!(
        result.made_dormant_beside_poi_and_woken,
        "made dormant beside POI and woken by rule"
    );
    assert!(
        result.kept_awake_scored_beyond_far > 0,
        "kept awake beyond far scored"
    );
    assert!(
        result.steering_runs < result.full_only_steering_runs,
        "steering runs {} must be fewer than full-only {}",
        result.steering_runs,
        result.full_only_steering_runs
    );
    assert_eq!(result.changed_rewinds, usize::from(!straight));
    assert_eq!(result.rewind_abandoned_tier_change_prevented > 0, !straight);
    assert_eq!(
        result.parallel_jobs > 0,
        parallel && !cfg!(target_arch = "wasm32")
    );
}

#[test]
fn recorded_range_reproduces_every_retained_tick_after_replay() {
    check(false, false);
}

#[test]
fn straight_range_reproduces_the_retained_ticks() {
    check(true, false);
}

#[test]
fn parallel_range_reproduces_the_retained_ticks_after_replay() {
    check(false, true);
}
