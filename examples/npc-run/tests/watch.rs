//! The reference watch reproduces its retained digests and counts every sense, ray-allowance,
//! alarm, return, and rewind witness.

const RETAINED: &str = include_str!("fixtures/watch-digests.txt");

fn check(straight: bool, parallel: bool) {
    let result = herd_3d::run_watch(straight, parallel);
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
            "watch tick {tick}"
        );
    }
    assert!(result.herd >= 20, "herd size {}", result.herd);
    assert!(
        result.ray_allowance < result.herd as usize,
        "ray allowance {} must be below herd size {}",
        result.ray_allowance,
        result.herd
    );
    assert!(
        result.max_rays_cast <= result.ray_allowance as u64,
        "rays cast {} exceeded allowance {}",
        result.max_rays_cast,
        result.ray_allowance
    );
    assert!(result.sight_formed > 0, "sight percepts formed");
    assert!(result.hearing_formed > 0, "hearing percepts formed");
    assert!(result.proximity_formed > 0, "proximity percepts formed");
    assert!(result.rays_blocked > 0, "rays blocked by the level");
    assert!(
        result.ticks_with_deferred_rays > 0,
        "ticks with sight checks waiting for allowance"
    );
    assert!(result.renewed > 0, "percepts renewed");
    assert!(result.forgotten > 0, "percepts forgotten");
    assert!(result.alarm_ticks > 0, "alarm raised");
    assert!(result.returned_after_alarm, "herd returned after alarm");
    assert_eq!(result.changed_rewinds, usize::from(!straight));
    assert_eq!(result.dropped_percepts > 0, !straight);
    assert_eq!(
        result.parallel_jobs > 0,
        parallel && !cfg!(target_arch = "wasm32")
    );
}

#[test]
fn recorded_watch_reproduces_every_retained_tick_after_replay() {
    check(false, false);
}

#[test]
fn straight_watch_reproduces_the_retained_ticks() {
    check(true, false);
}

#[test]
fn parallel_watch_reproduces_the_retained_ticks_after_replay() {
    check(false, true);
}
