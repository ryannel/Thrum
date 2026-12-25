//! The start of the retained timeline of the yard, stepped with rewinds.

use bodies3d_sdk::rehearsal;

#[test]
fn the_yard_goes_as_it_was_retained_whatever_is_rewound() {
    let trace = rehearsal::trace(60, 240, false).expect("the yard");
    let retained: Vec<_> = include_str!("../retained/yard.txt")
        .lines()
        .filter_map(|row| {
            let digest = row.strip_prefix("slice 60 ")?.split_whitespace().nth(1)?;
            Some(u64::from_str_radix(digest, 16).expect("a retained digest"))
        })
        .collect();
    assert_eq!(retained.len(), 240);
    let differs = trace
        .timeline
        .iter()
        .zip(&retained)
        .position(|(a, b)| a != b);
    assert_eq!(differs, None, "the first tick that differs, counted from 0");
    assert_eq!((trace.rewinds, trace.changed_rewinds > 0), (2, true));
    let seen = trace.witnesses;
    assert!(seen.slept >= 40 && seen.woken > 0, "{seen:?}");
    assert!(seen.entered > 0 && seen.push_ticks > 0, "{seen:?}");
    assert!(seen.lift_ticks > 0, "{seen:?}");
    assert_eq!(
        seen.ride_ticks, 240,
        "the ball stays where it stands on the ferry"
    );
}
