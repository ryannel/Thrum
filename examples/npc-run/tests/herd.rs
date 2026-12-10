const RETAINED: &str = include_str!("fixtures/herd-digests.txt");

fn check(straight: bool, parallel: bool) {
    let result = herd_3d::run(straight, parallel);
    assert_eq!(
        RETAINED.lines().count(),
        result.timeline.len(),
        "trace length"
    );
    for (i, (digest, retained)) in result
        .timeline
        .into_iter()
        .zip(RETAINED.lines())
        .enumerate()
    {
        let tick = i + 1;
        assert_eq!(
            format!("{tick} {digest:016x}"),
            retained,
            "herd tick {tick}"
        );
    }
    assert_eq!(
        result.route_corners, result.route_length,
        "the herd's centre travels the route"
    );
    assert!(
        result.spread <= thrum_core::profile::Number::from_i32(herd_3d::SPREAD),
        "the herd ends within {} units of its centre: {:?}",
        herd_3d::SPREAD,
        result.spread
    );
    assert_eq!(result.below_ground, 0, "no flyer below the ground");
    assert_eq!(
        result.below_floor_over_ridge, 0,
        "no flyer below the band's floor over the ridge"
    );
    assert!(result.over_ridge > 0, "the flock crosses the ridge");
    assert_eq!(result.changed_rewinds, usize::from(!straight));
    assert_eq!(
        result.one_query_each, result.stepped,
        "one query for each member every tick"
    );
    assert!(result.terms.iter().all(|&terms| terms > 1));
    assert!(result.work.iter().flatten().all(|&count| count > 0));
    assert_eq!(
        result.parallel_jobs > 0,
        parallel && !cfg!(target_arch = "wasm32")
    );
}

#[test]
fn recorded_herd_reproduces_every_retained_tick_after_replay() {
    check(false, false);
}

#[test]
fn straight_and_parallel_runs_reproduce_the_retained_ticks() {
    check(true, false);
    check(false, true);
}
