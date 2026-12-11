//! The reference crowd reproduces its retained digests, and counts no touching, no wall breach
//! and every member through the gap.

use thrum_core::profile::Number as N;

const RETAINED: &str = include_str!("fixtures/crowd-digests.txt");

fn check(straight: bool, parallel: bool) {
    let result = herd_3d::run_crowd(straight, parallel);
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
            "crowd tick {tick}"
        );
    }
    assert_eq!(
        result.overlaps, 0,
        "pairs nearer than the sum of radii beyond the tolerance; first {:?}",
        result.first_overlap
    );
    assert_eq!(
        result.wall_breaches, 0,
        "bodies nearer a wall edge than their radius beyond the tolerance: {:?}",
        result.wall_closest
    );
    assert_eq!(
        result.beyond, [result.members; 2],
        "every member ends beyond the gap on its goal's side"
    );
    assert!(result.members >= 50);
    assert_eq!(result.changed_rewinds, usize::from(!straight));
    assert_eq!(
        result.one_query_each, result.stepped,
        "one query for each member to each layer every tick"
    );
    assert!(result.work.iter().all(|&count| count > 0));
    assert!(result.slip < N::ONE / N::from_i32(500));
    assert_eq!(
        result.parallel_jobs > 0,
        parallel && !cfg!(target_arch = "wasm32")
    );
}

#[test]
fn recorded_crowd_reproduces_every_retained_tick_after_replay() {
    check(false, false);
}

#[test]
fn straight_crowd_reproduces_the_retained_ticks() {
    check(true, false);
}

#[test]
fn parallel_crowd_reproduces_the_retained_ticks_after_replay() {
    check(false, true);
}
