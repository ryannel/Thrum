use crowd_sdk::rehearsal;

#[test]
fn trace_slice_and_witnesses() {
    let trace = rehearsal::trace(64, 40, false).expect("small retained crowd");
    let expected: Vec<_> = include_str!("../retained/crowd.txt")
        .lines()
        .filter_map(|row| {
            let digest = row.strip_prefix("slice 64 ")?.split_whitespace().nth(1)?;
            Some(u64::from_str_radix(digest, 16).expect("retained digest"))
        })
        .collect();
    assert_eq!(trace.timeline, expected);
    let witness = trace.witnesses;
    assert!(witness.movement.iter().all(|&distance| distance > 0));
    assert!(witness.hits > 0 && witness.deaths > 0 && witness.same_tick_gems > 0);
    assert!(witness.respawns > 0 && witness.rotation_degrees > 0 && witness.refusals > 0);
    assert_eq!(witness.prefabs, rehearsal::PREFAB_NAMES);
    assert_eq!(trace.rewinds, 8);
}
