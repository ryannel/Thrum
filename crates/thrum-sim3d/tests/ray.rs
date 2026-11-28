use thrum_sim3d::{SweepGap, ray};

use crate::cases::{capsule_wall_rays, frames, n, ratio, ray_cases};

#[test]
fn wall_is_reached_before_a_shallow_capsule() {
    let [capsule, wall] =
        capsule_wall_rays().map(|case| ray(case.start, case.motion, case.struck).unwrap().unwrap());
    assert!(wall.fraction < capsule.fraction, "{wall:?} {capsule:?}");
}

#[test]
fn hand_worked_rays() {
    for frame in frames() {
        for case in ray_cases(frame) {
            let hit = ray(
                frame.point(case.start),
                frame.vector(case.motion),
                frame.shape(case.struck),
            )
            .unwrap();
            let label = format!("{} {}", frame.name, case.id);
            if let Some((fraction, point, normal, depth)) = case.expected {
                let optional_graze = case.id == "sphere-graze-optional";
                if optional_graze && hit.is_none() {
                    continue;
                }
                let hit = hit.unwrap_or_else(|| panic!("missed {label}"));
                assert!((n(0)..=n(1)).contains(&hit.fraction), "{label} {hit:?}");
                assert_eq!(
                    hit.point,
                    frame.point(case.start) + frame.vector(case.motion) * hit.fraction,
                    "{label} {hit:?}"
                );
                if fraction == n(1) {
                    assert_eq!(hit.fraction, n(1), "{label} {hit:?}");
                } else if !optional_graze {
                    assert!(
                        (hit.fraction - fraction).abs() <= ratio(1, 1 << 20),
                        "{label} {hit:?}"
                    );
                }
                assert!(
                    (hit.point - frame.point(point)).length() <= SweepGap::Tolerance.units(),
                    "{label} {hit:?}"
                );
                assert!(
                    (hit.normal - frame.vector(normal)).length() <= ratio(1, 1 << 10),
                    "{label} {hit:?}"
                );
                assert!(
                    (hit.normal.length() - n(1)).abs() <= ratio(1, 1 << 20),
                    "{label} {hit:?}"
                );
                assert!(
                    (hit.depth - depth).abs() <= ratio(1, 1 << 16),
                    "{label} {hit:?} expected {depth:?}"
                );
            } else {
                assert!(hit.is_none(), "{label} {hit:?}");
            }
        }
    }
}
