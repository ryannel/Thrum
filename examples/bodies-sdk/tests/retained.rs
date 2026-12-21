use bodies_sdk::rehearsal;

/// The first 240 ticks of the retained corrected timeline, stepped with rewinds.
#[test]
fn retained_slice_and_witnesses() {
    let trace = rehearsal::trace(300, 240, false).expect("the retained field");
    let expected: Vec<_> = include_str!("../retained/bodies.txt")
        .lines()
        .filter_map(|row| {
            let digest = row.strip_prefix("slice 300 ")?.split_whitespace().nth(1)?;
            Some(u64::from_str_radix(digest, 16).expect("retained digest"))
        })
        .collect();
    assert_eq!(expected.len(), 240);
    assert_eq!(trace.timeline, expected);
    assert_eq!(trace.rewinds, 2);
    assert!(trace.changed_rewinds > 0);
    let seen = trace.witnesses;
    // The rocks fall at tick 1230, so the hard contacts are the full run's witnesses.
    assert!(seen.contacts_begun > 0 && seen.push_ticks > 0);
    // Includes the first reversal. The crate must stay on the platform.
    assert_eq!(seen.lift_ticks, 240);
}

/// Every starting rock size (small, medium, large) shatters when struck hard, while
/// fragments do not shatter again.
#[test]
fn retained_shatters_all_starting_rock_sizes() {
    let trace = rehearsal::trace(60, 1500, true).expect("field past release");
    let tiers = trace.witnesses.shattered_by_tier;
    assert!(
        tiers[0] > 0 && tiers[1] > 0 && tiers[2] > 0,
        "every starting size must shatter: {tiers:?}"
    );
    assert_eq!(
        tiers[0] + tiers[1] + tiers[2],
        trace.witnesses.shattered,
        "only original rocks shatter"
    );
}
