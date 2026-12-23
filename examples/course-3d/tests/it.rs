//! A slice of the retained run, and what a crowd meets in the yard.

use course_3d::rehearsal;

/// The first 240 ticks of the retained timeline, stepped with rewinds.
#[test]
fn retained_slice_is_reproduced_after_rewinds() {
    let trace = rehearsal::trace(24, 240, false).expect("the retained yard");
    let expected: Vec<_> = include_str!("../retained/course.txt")
        .lines()
        .filter_map(|row| row.strip_prefix("slice 24 ")?.split_whitespace().nth(1))
        .map(|digest| u64::from_str_radix(digest, 16).expect("retained digest"))
        .collect();
    assert_eq!(expected.len(), 240);
    assert_eq!(trace.timeline, expected);
    assert_eq!(trace.rewinds, 2);
    assert!(
        trace.faults.iter().all(|&(_, count)| count == 0),
        "{:?}",
        trace.faults
    );
}
