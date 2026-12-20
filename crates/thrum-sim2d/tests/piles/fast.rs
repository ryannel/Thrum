//! WP12.1 (6): a ball of radius 0.1 at 500 units a second is stopped by a static wall 0.1
//! units thick, and so are a box and a capsule, wherever in a tick the wall falls.
use super::{Run, fast, i, n};
use thrum_core::profile::Number as N;

#[test]
fn a_ball_a_box_and_a_capsule_at_500_units_a_second_stop_at_a_thin_wall() {
    // Eight starts a little over a third of a unit apart, so the wall falls at eight
    // points of a tick's travel of 8.3 units.
    for start in 0..8 {
        let offset = i(start) * n(0.37);
        let mut run = Run::new(fast(offset));
        let mut met = [false; 3];
        for _ in 0..run.plan.ticks {
            run.tick();
            for (lane, projectile) in [2_u128, 4, 6].into_iter().enumerate() {
                let body = run.body(projectile);
                assert!(
                    body.position.x < N::ZERO,
                    "projectile {projectile} from {offset:?} passed the wall at {:?}",
                    body.position
                );
                met[lane] |= run
                    .scene
                    .events
                    .iter()
                    .any(|event| event.b.0 == projectile && event.speed > i(100));
            }
        }
        assert!(
            met.iter().all(|&m| m),
            "every projectile met its wall fast: {met:?}"
        );
        for projectile in [2_u128, 4, 6] {
            assert!(
                run.body(projectile).linear.x <= N::ZERO,
                "stopped or turned back"
            );
        }
    }
}
