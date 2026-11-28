use thrum_core::profile::Number;
use thrum_sim3d::{SweepGap, depth, distance, overlap};

use crate::cases::{frames, n, overlap_cases, ratio};

#[test]
fn hand_worked_distances_and_overlaps_in_both_orders() {
    for frame in frames() {
        for case in overlap_cases(frame) {
            let a = frame.shape(case.mover);
            let b = frame.shape(case.struck);
            let mut first_result = None;
            for (first, second) in [(a, b), (b, a)] {
                let gap = distance(first, second).unwrap();
                let label = format!("{} {}", frame.name, case.id);
                let tangent = case.id.ends_with("-touch") && !case.id.starts_with("turned-vertex-");
                if tangent {
                    assert!(
                        (Number::ZERO..=SweepGap::Tolerance.units()).contains(&gap),
                        "{label}: {gap:?}"
                    );
                } else if case.gap == Number::ZERO {
                    assert_eq!(gap, Number::ZERO, "{label}, {first:?} {second:?}");
                } else {
                    assert!(
                        (gap - case.gap).abs() <= ratio(1, 1 << 16),
                        "{label}: {gap:?} != {:?}",
                        case.gap
                    );
                }
                let intersects = overlap(first, second).unwrap();
                if !tangent {
                    assert_eq!(intersects, case.gap == Number::ZERO, "{label}");
                }
                assert_eq!(intersects, gap == Number::ZERO, "{label}");
                if let Some(previous) = first_result.replace(intersects) {
                    assert_eq!(intersects, previous, "{label}");
                }
                if case.id.ends_with("-unit-depth") {
                    let penetration = depth(first, second).unwrap().depth;
                    assert!(
                        (penetration - n(1)).abs() <= ratio(1, 1 << 16),
                        "{label}: {penetration:?}"
                    );
                }
            }
        }
    }
}
