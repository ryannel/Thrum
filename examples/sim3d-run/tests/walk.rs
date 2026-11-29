const RETAINED: &str = include_str!("fixtures/walk-digests.txt");

#[test]
fn recorded_walk_reproduces_every_retained_tick_after_replay() {
    let result = walk_3d::run(false, false);
    assert_eq!(
        RETAINED.lines().count(),
        result.timeline.len(),
        "walk length"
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
            "walk tick {tick}"
        );
    }
    assert!(result.movement.into_iter().flatten().all(|count| count > 0));
    assert!(result.ray_hits.into_iter().all(|count| count > 0));
    assert_eq!(result.gate_edits, [1, 1]);
    assert_eq!(result.changed_rewinds, 1);
}
