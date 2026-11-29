use thrum::prelude::*;

use crate::followed_moves::{Mode, near, run};

#[test]
fn carry_and_step_share_one_tick_and_another_origin_starts_over() -> Result {
    let coin = [vec2(1, 0); 2];
    let hit = run(false, Mode::CarryThenFollow, Vec2::ZERO, coin)?
        .0
        .unwrap();
    near(hit.fraction, 0.4);
    let diagonal = [vec2(1, 0.5); 2];
    let sequential = [vec2(2, 0.5); 2];
    for mode in [Mode::CarryThenFollow, Mode::WrittenCarryThenFollow] {
        let (hit, end) = run(false, mode, vec2(0, 1), diagonal)?;
        assert_eq!(end, vec2(2, 1));
        let hit = hit.unwrap();
        assert!(hit.fraction > 0.4 && hit.fraction < 0.5);
        assert!(run(false, mode, vec2(0, 1), sequential)?.0.is_none());
    }
    let (hit, end) = run(false, Mode::FollowFromElsewhere, vec2(0, 1), diagonal)?;
    assert_eq!(end, vec2(6, 1));
    assert_eq!(hit, None);
    Ok(())
}
