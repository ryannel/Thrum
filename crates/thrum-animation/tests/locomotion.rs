//! ANIMATION WP1.3: one gait at a time, advanced by the motion the world committed.
#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "short positive times in ticks"
)]
use glam::Vec3;
use thrum_animation::{Body, HYSTERESIS, Pose, Published};
use thrum_asset::animation::LoopRole;

use crate::rig::{
    self, DT, IDLE, IDLE_SECONDS, Route, TROT, TROT_LOOP, TURN, TURN_LEFT, TURN_RIGHT, WALK,
    WALK_LOOP, hold, ramp,
};

/// Phase advance agrees with achieved distance over stride within this much of a cycle.
const PHASE_TOLERANCE: f32 = 1e-4;

fn advanced(before: f32, after: f32) -> f32 {
    (after - before).rem_euclid(1.0)
}

#[test]
fn a_travelling_gait_advances_by_achieved_distance_over_its_stride_across_its_band() {
    let locomotion = rig::locomotion();
    let set = locomotion.set();
    for (gait, stride) in [(WALK_LOOP, WALK.2 / WALK.1), (TROT_LOOP, TROT.2 / TROT.1)] {
        let l = set.loops()[gait];
        let own = l.own_speed();
        for speed in [l.band_low * 1.02, own, l.band_high * 0.98] {
            // Settle at the gait's own speed, move to the speed in its band, then hold it.
            let route = Route::new(
                hold(1.0, own, 0.0)
                    .chain(ramp(0.5, (own, 0.0), (speed, 0.0)))
                    .chain(hold(2.0, speed, 0.0)),
            );
            let mut animator = rig::animator(&route, 7);
            let ticks: Vec<(usize, f32)> = (100..route.ticks())
                .map(|t| {
                    let b = animator.at(t);
                    (b.playing(), b.phase())
                })
                .collect();
            assert!(
                ticks.iter().all(|&(p, _)| p == gait),
                "{} at {speed} m/s plays {:?}",
                l.name(),
                ticks
                    .iter()
                    .map(|t| t.0)
                    .collect::<std::collections::BTreeSet<_>>()
            );
            for pair in ticks.windows(2) {
                let expected = speed * DT / stride;
                let got = advanced(pair[0].1, pair[1].1);
                assert!(
                    (got - expected).abs() < PHASE_TOLERANCE,
                    "{} at {speed} m/s advanced {got} for {expected}",
                    l.name()
                );
            }
        }
    }
}

#[test]
fn one_gait_plays_on_every_tick_and_one_pose_is_evaluated_for_each_sample() {
    let route = Route::new(
        hold(0.5, 0.0, 0.0)
            .chain(ramp(2.0, (0.0, 0.0), (1.6, 0.0)))
            .chain(ramp(2.0, (1.6, 0.0), (0.4, 0.6)))
            .chain(ramp(1.0, (0.4, 0.6), (0.0, 0.0)))
            .chain(hold(1.0, 0.0, 0.9)),
    );
    let mut animator = rig::animator(&route, 3);
    let mut pose = Pose::default();
    let mut seen = std::collections::BTreeSet::new();
    for tick in 0..route.ticks() - 1 {
        animator.at(tick + 1);
        for alpha in [0.0, 0.37, 0.81] {
            let before = thrum_animation::loop_poses_evaluated();
            let (_, report) = animator.sample(tick, alpha, &mut pose);
            assert_eq!(
                thrum_animation::loop_poses_evaluated() - before,
                1,
                "tick {tick}: one locomotion pose for the sample"
            );
            assert_eq!(report.locomotion_poses, 1);
        }
        seen.insert(animator.at(tick).playing());
    }
    assert_eq!(
        seen,
        [IDLE, WALK_LOOP, TROT_LOOP, TURN_RIGHT.min(TURN_LEFT)]
            .into_iter()
            .chain([TURN_LEFT])
            .collect(),
        "the route stands, walks, trots, and turns on the spot to the left"
    );
}

#[test]
fn near_zero_speed_a_heading_change_plays_the_turn_to_that_side() {
    for (rate, turn) in [(0.8, TURN_LEFT), (-0.8, TURN_RIGHT)] {
        let route = Route::new(hold(0.5, 0.0, 0.0).chain(hold(2.0, 0.0, rate)));
        let mut animator = rig::animator(&route, 11);
        let mut last = None;
        for tick in 40..route.ticks() {
            let body = animator.at(tick);
            if tick > 40 {
                assert_eq!(body.playing(), turn, "rate {rate} at tick {tick}");
                if let Some(before) = last
                    && body.playing() == turn
                {
                    let expected = rate.abs() * DT / TURN.2;
                    let got = advanced(before, body.phase());
                    assert!(
                        (got - expected).abs() < PHASE_TOLERANCE,
                        "turn advanced {got} for {expected}"
                    );
                }
            }
            last = (body.playing() == turn).then(|| body.phase());
        }
    }
}

#[test]
fn a_tick_with_no_achieved_distance_and_no_achieved_heading_advances_neither() {
    let locomotion = rig::locomotion();
    // Walking, then blocked for one tick, then walking again.
    let mut body = Body::new(
        &locomotion,
        5,
        glam::Mat4::IDENTITY,
        DT,
        0,
        Published::new(Vec3::ZERO, 0.0),
    );
    let mut at = Published::new(Vec3::ZERO, 0.0);
    for _ in 0..60 {
        at.position.x += 0.45 * DT;
        body.advance(&locomotion, at);
    }
    assert_eq!(body.playing(), WALK_LOOP);
    let before = body.phase();
    body.advance(&locomotion, at);
    assert_eq!(
        body.playing(),
        WALK_LOOP,
        "one blocked tick does not stop the walk"
    );
    assert_eq!(body.phase(), before, "no distance, no advance");
    // Turning on the spot, then held still for a tick.
    for _ in 0..60 {
        body.advance(&locomotion, at);
    }
    for _ in 0..60 {
        at.yaw += 0.8 * DT;
        body.advance(&locomotion, at);
    }
    assert_eq!(body.playing(), TURN_LEFT);
    let before = body.phase();
    body.advance(&locomotion, at);
    assert_eq!(body.phase(), before, "no heading, no advance");
}

#[test]
fn the_gait_holds_at_a_speed_held_on_the_edge_of_a_band() {
    let locomotion = rig::locomotion();
    let switch = locomotion.set().loops()[WALK_LOOP].band_high;
    for start in [0.6 * switch, 1.4 * switch] {
        // Settle in the walk or the trot, then hold the edge with a wobble inside the hysteresis.
        let wobble = (0..600).map(|i| {
            let w = 0.5 * HYSTERESIS * if i % 2 == 0 { 1.0 } else { -1.0 };
            (switch * (1.0 + w), 0.0)
        });
        let route = Route::new(
            hold(1.5, start, 0.0)
                .chain(ramp(0.5, (start, 0.0), (switch, 0.0)))
                .chain(wobble),
        );
        let mut animator = rig::animator(&route, 9);
        let gaits: Vec<usize> = (120..route.ticks())
            .map(|t| animator.at(t).playing())
            .collect();
        let changes = gaits.windows(2).filter(|w| w[0] != w[1]).count();
        assert_eq!(
            changes, 0,
            "from {start} m/s the gait changed {changes} times on the edge"
        );
    }
}

#[test]
fn a_change_of_gait_starts_the_new_gait_at_the_cooked_matching_phase() {
    let locomotion = rig::locomotion();
    let set = locomotion.set();
    let route = Route::new(
        hold(0.5, 0.45, 0.0)
            .chain(ramp(1.5, (0.45, 0.0), (1.4, 0.0)))
            .chain(hold(1.0, 1.4, 0.0))
            .chain(ramp(1.5, (1.4, 0.0), (0.45, 0.0))),
    );
    let mut body = Body::new(&locomotion, 2, glam::Mat4::IDENTITY, DT, 0, route.at[0]);
    let mut changes = 0;
    for next in &route.at[1..] {
        let (playing, phase) = (body.playing(), body.phase());
        let step = (next.position - body.committed().position).length();
        let reached = phase + step / (set.loops()[playing].cover);
        body.advance(&locomotion, *next);
        if body.playing() != playing && set.loops()[playing].role() == LoopRole::Travel {
            let expected = set
                .matching_phase(playing, body.playing(), reached)
                .expect("travelling pair");
            assert!(
                (body.phase() - expected).abs() < 1e-6,
                "{} to {}: started at {} for matching {expected}",
                set.loops()[playing].name(),
                set.loops()[body.playing()].name(),
                body.phase()
            );
            changes += 1;
        }
    }
    assert_eq!(changes, 2, "walk to trot and back");
}

#[test]
fn the_idle_plays_by_committed_game_time() {
    let route = Route::new(hold(3.0, 0.0, 0.0));
    let mut animator = rig::animator(&route, 4);
    let mut last = animator.at(0).phase();
    for tick in 1..route.ticks() {
        let body = animator.at(tick);
        assert_eq!(body.playing(), IDLE);
        let got = advanced(last, body.phase());
        assert!(
            (got - DT / IDLE_SECONDS).abs() < PHASE_TOLERANCE,
            "idle advanced {got}"
        );
        last = body.phase();
    }
}

#[test]
fn a_held_pause_returns_the_same_pose_and_resumes_from_it() {
    let route = Route::new(hold(0.5, 0.0, 0.0).chain(hold(2.0, 0.6, 0.2)));
    let mut paused = rig::animator(&route, 6);
    let mut straight = rig::animator(&route, 6);
    let (mut a, mut b) = (Pose::default(), Pose::default());
    // Pause at tick 80, fraction 0.4: every repeated sample is the same pose.
    let (at, _) = paused.sample(80, 0.4, &mut a);
    for _ in 0..50 {
        let (again, _) = paused.sample(80, 0.4, &mut b);
        assert_eq!(again, at);
        assert_eq!(a.model, b.model, "a held pause holds the pose");
    }
    // Resuming continues from the held state, exactly as a run that never paused.
    for tick in 80..140 {
        paused.sample(tick, 0.25, &mut a);
        straight.sample(tick, 0.25, &mut b);
        assert_eq!(a.model, b.model, "tick {tick} after the pause");
    }
}

#[test]
fn the_same_published_motion_gives_the_same_pose_at_another_draw_cadence() {
    let route = Route::new(
        hold(0.5, 0.0, 0.0)
            .chain(ramp(2.0, (0.0, 0.0), (1.5, 0.3)))
            .chain(ramp(2.0, (1.5, 0.3), (0.0, 0.0)))
            .chain(hold(1.0, 0.0, -0.8)),
    );
    let seconds = route.ticks() as f64 * f64::from(DT) - 0.1;
    // Draw one run at 60 Hz and one at 23 Hz. Each time a run's drawing reaches a probe tick it
    // also samples the probe at three fractions, between whatever frames it drew.
    let run = |hz: f64| {
        let mut animator = rig::animator(&route, 12);
        let mut pose = Pose::default();
        let mut out = std::collections::BTreeMap::new();
        let mut t = 0.0;
        let mut probe = 0;
        while t < seconds {
            let ticks = t / f64::from(DT);
            let tick = ticks.floor() as u64;
            animator.sample(tick, (ticks - ticks.floor()) as f32, &mut pose);
            while probe <= tick {
                for alpha in [0.0_f32, 0.5, 0.9] {
                    animator.sample(probe, alpha, &mut pose);
                    out.insert((probe, alpha.to_bits()), pose.model.clone());
                }
                probe += 7;
            }
            t += 1.0 / hz;
        }
        out
    };
    let fast = run(60.0);
    let slow = run(23.0);
    assert!(fast.len() > 100);
    for (key, model) in &fast {
        if let Some(other) = slow.get(key) {
            assert_eq!(
                other,
                model,
                "tick {} fraction {}",
                key.0,
                f32::from_bits(key.1)
            );
        }
    }
    assert!(slow.keys().filter(|k| fast.contains_key(k)).count() > 100);
}
