//! Compare reduced-rate and unposed playback against the full body.
use crate::rig::{self, DT};
use glam::{Mat4, Vec3};
use thrum_animation::{
    Body, Label, MidPose, Playback, Pose, Published, Tier, TierState, loop_poses_evaluated,
};

#[test]
fn richest_visible_request_including_mirror_and_shadow_only() {
    use Tier::{Far, Mid, Near};
    let mut views = [Far; 3];
    for (sizes, expected) in [
        ([12., 64., 200.], Near),
        ([0., 115., 0.], Mid),
        ([0., 0., 110.], Mid),
        ([0., 0., 12.], Far),
    ] {
        for (old, size) in views.iter_mut().zip(sizes) {
            *old = old.select(size);
        }
        assert_eq!(views.into_iter().max(), Some(expected));
    }
    for (tier, edge) in [(Far, 96.), (Mid, 96.), (Mid, 160.), (Near, 160.)] {
        assert_eq!(tier.select(edge - 1.).select(edge + 1.), tier);
    }
}

#[test]
fn no_joint_work_even_across_changes() {
    let rig = rig::rig_locomotion();
    let mut at = Published::new(Vec3::ZERO, 0.);
    let mut near = Body::new(&rig, 13, Mat4::IDENTITY, DT, 0, at);
    let mut count = loop_poses_evaluated();
    let mut far = Playback::new(&rig, 13, Mat4::IDENTITY, DT, 0, at);
    let mut speeds = vec![];
    for &index in rig.set().travel() {
        let gait = &rig.set().loops()[index];
        speeds.extend([gait.band_low, gait.own_speed(), gait.band_high]);
    }
    let mut seen = vec![false; rig.set().loops().len()];
    let travel = speeds.into_iter().map(|speed| (speed, 0., None, None));
    for (speed, turn, stance, activity) in travel.chain([
        (0., 0., None, None),
        (0., 1., None, None),
        (0.4, 0., Some(Label::new("crouched")), None),
        (0., 0., None, Some(Label::new("drink"))),
    ]) {
        for _ in 0..150 {
            at.position.x += speed * DT;
            at.yaw += turn * DT;
            at.stance = stance;
            at.activity = activity;
            far.advance(&rig, at);
            let phase = far.sample(&rig, 0.);
            assert_eq!(loop_poses_evaluated(), count);
            assert_eq!(phase.clip, near.playing());
            assert!((phase.phase - near.phase()).abs() < 1e-6);
            seen[phase.clip] = true;
            near.advance(&rig, at);
            count = loop_poses_evaluated();
        }
    }
    for i in [
        rig::TURN_LEFT,
        rig::WALK_LOOP,
        rig::TROT_LOOP,
        rig::CROUCH_WALK,
        rig::DRINK,
    ] {
        assert!(seen[i], "{i}");
    }
}

#[test]
fn mid_reuses_samples_and_skips_to_the_same_pose() {
    let rig = rig::rig_locomotion();
    let mut mid = MidPose::default();
    let mut sparse = MidPose::default();
    let mut at = Published::new(Vec3::ZERO, 0.);
    let mut far = Playback::new(&rig, 7, Mat4::IDENTITY, DT, 0, at);
    let mut near = Body::new(&rig, 7, Mat4::IDENTITY, DT, 0, at);
    let mut out = Pose::default();
    let mut reference = Pose::default();
    let mut evaluations = 0;
    for tick in 0..300 {
        at.position.x += DT * rig.set().loops()[rig::WALK_LOOP].own_speed();
        near.advance(&rig, at);
        far.advance(&rig, at);
        let phase = far.sample(&rig, 0.35);
        let before = loop_poses_evaluated();
        mid.interpolate(&rig, phase, &mut out);
        evaluations += loop_poses_evaluated() - before;
        if tick % 7 == 0 {
            sparse.interpolate(&rig, phase, &mut reference);
            assert_eq!(out.model, reference.model);
        }
        if tick > 100 {
            near.locomotion_pose(&rig, 0.35, &mut reference);
            reference.globals(rig.parents());
            for (a, b) in out.model.iter().zip(&reference.model) {
                assert!(a.w_axis.distance(b.w_axis) < 0.02, "{tick} {a:?} {b:?}");
            }
        }
    }
    assert!((100..135).contains(&evaluations), "{evaluations}");
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a bounded cycle indexes the fixture's sixty rows"
)]
fn straight_travel_matches_across_tiers_at_the_edges_and_centre_of_each_band() {
    let rig = rig::rig_locomotion();
    for &index in rig.set().travel() {
        let gait = &rig.set().loops()[index];
        for speed in [gait.band_low, gait.own_speed(), gait.band_high] {
            let mut at = Published::new(Vec3::ZERO, 0.);
            let mut near = Body::new(&rig, 13, Mat4::IDENTITY, DT, 0, at);
            let mut far = Playback::new(&rig, 13, Mat4::IDENTITY, DT, 0, at);
            let mut mid = MidPose::default();
            let mut full = Pose::default();
            let mut reduced = Pose::default();
            let mut rows = [
                vec![Mat4::IDENTITY; rig.joint_count()],
                vec![Mat4::IDENTITY; rig.joint_count()],
            ];
            for tick in 0..360 {
                // Enter the band at its own speed to settle the gait before testing hysteresis.
                at.position.x += DT * if tick < 90 { gait.own_speed() } else { speed };
                near.advance(&rig, at);
                far.advance(&rig, at);
                if tick < 180 {
                    continue;
                }
                let phase = far.sample(&rig, 0.5);
                assert_eq!(phase.clip, index);
                near.pose(&rig, 0.5, &mut full);
                mid.interpolate(&rig, phase, &mut reduced);
                // Emulate two GPU rows in model space. The common inverse bind cancels.
                let cursor = phase.phase * gait.frames as f32;
                for (offset, row) in rows.iter_mut().enumerate() {
                    let first =
                        (cursor as usize + offset) % gait.frames as usize * rig.joint_count();
                    for (i, parent) in rig.parents().iter().enumerate() {
                        let local = rig.set().frames(index)[first + i].matrix();
                        row[i] = parent.map_or(local, |p| row[p] * local);
                    }
                }
                for (i, joint) in full.model.iter().enumerate() {
                    let baked = rows[0][i].w_axis.lerp(rows[1][i].w_axis, cursor.fract());
                    let a = joint.w_axis;
                    let b = reduced.model[i].w_axis;
                    // Three centimetres on a body about a metre high, including the loss of foot planting.
                    let error = a.distance(b).max(a.distance(baked)).max(b.distance(baked));
                    assert!(
                        error < 0.03,
                        "{} speed {speed} tick {tick} joint {i} error {error}",
                        gait.name()
                    );
                }
            }
            far.advance(&rig, at);
            let before = far.sample(&rig, 0.);
            assert_eq!(before, far.sample(&rig, 1.));
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum CadenceSample {
    Near(Vec<Mat4>),
    Mid(Vec<Mat4>),
    Far(usize, u32),
}

fn cadence_view_sizes(instance: usize, t_ticks: f32) -> Vec<(u64, f32)> {
    const MAIN: u64 = 0;
    const MIRROR: u64 = 1;
    const SHADOW: u64 = 2;

    match instance {
        0 => {
            // Sharp peak above 106 px at tick 40 (only ~1 tick wide so 23 Hz skips it),
            // then held at 100 px inside the [86.4, 105.6] hysteresis band until tick 120,
            // then sharp peak above 178 px at tick 140, held at 155 px until tick 220,
            // then drops below 80 px.
            let px = if t_ticks < 38.0 {
                70.0
            } else if t_ticks < 41.0 {
                108.0 - (t_ticks - 40.0).abs() * 4.0
            } else if t_ticks < 120.0 {
                100.0
            } else if t_ticks < 138.0 {
                140.0
            } else if t_ticks < 141.0 {
                180.0 - (t_ticks - 140.0).abs() * 4.0
            } else if t_ticks < 220.0 {
                155.0
            } else {
                60.0
            };
            vec![(MAIN, px)]
        }
        1 => {
            // Mirror-only instance held right on the 96 px boundary with +/-2 px jitter.
            let px = if t_ticks < 60.0 {
                96.0 + (t_ticks * 0.7).sin() * 2.0
            } else if t_ticks < 160.0 {
                120.0
            } else {
                96.0 + (t_ticks * 0.7).sin() * 2.0
            };
            vec![(MIRROR, px)]
        }
        _ => {
            // Shadow-only instance crossing Far -> Mid -> Near -> Far.
            let px = if t_ticks < 80.0 {
                50.0
            } else if t_ticks < 150.0 {
                130.0
            } else if t_ticks < 210.0 {
                200.0
            } else {
                40.0
            };
            vec![(SHADOW, px)]
        }
    }
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "small tick counts and sample times stay exact"
)]
fn same_published_motion_gives_the_same_tiers_and_poses_at_another_draw_cadence() {
    use std::collections::BTreeMap;

    let rig = rig::rig_locomotion();
    let walk = rig.set().loops()[rig::WALK_LOOP].own_speed();

    let published = |instance: usize, tick: u64| {
        let t = tick as f32 * DT;
        let speed = match instance {
            0 => walk,
            1 => walk * 0.85,
            _ => walk * 1.4,
        };
        Published::new(Vec3::new(speed * t, 0.0, instance as f32 * 2.0), 0.0)
    };

    let run = |hz: f64| {
        let mut tiers = [
            TierState::default(),
            TierState::default(),
            TierState::default(),
        ];
        let mut bodies: [Body; 3] = std::array::from_fn(|i| {
            Body::new(&rig, 100 + i as u64, Mat4::IDENTITY, DT, 0, published(i, 0))
        });
        let mut playbacks: [Playback; 3] = std::array::from_fn(|i| {
            Playback::new(&rig, 100 + i as u64, Mat4::IDENTITY, DT, 0, published(i, 0))
        });
        let mut mids = [MidPose::default(), MidPose::default(), MidPose::default()];
        let mut pose = Pose::default();
        let mut advanced_to = 0_u64;
        for (i, state) in tiers.iter_mut().enumerate() {
            state.advance(cadence_view_sizes(i, 0.0));
        }

        let mut out: BTreeMap<(usize, u64, u32), (Tier, CadenceSample)> = BTreeMap::new();
        let mut seen_tiers = [false; 3];
        let mut t = 0.0_f64;
        let mut probe = 0_u64;
        let end_seconds = 250.0 * f64::from(DT);

        let advance_to_tick = |target: u64,
                               advanced_to: &mut u64,
                               tiers: &mut [TierState; 3],
                               bodies: &mut [Body; 3],
                               playbacks: &mut [Playback; 3]| {
            while *advanced_to < target {
                *advanced_to += 1;
                for i in 0..3 {
                    let p = published(i, *advanced_to);
                    tiers[i].advance(cadence_view_sizes(i, *advanced_to as f32));
                    bodies[i].advance(&rig, p);
                    playbacks[i].advance(&rig, p);
                }
            }
        };

        while t < end_seconds {
            let ticks = t / f64::from(DT);
            let tick = ticks.floor() as u64;
            let alpha = (ticks - ticks.floor()) as f32;
            while probe <= tick {
                advance_to_tick(
                    probe + 1,
                    &mut advanced_to,
                    &mut tiers,
                    &mut bodies,
                    &mut playbacks,
                );
                for alpha in [0.0_f32, 0.35, 0.9] {
                    for i in 0..3 {
                        let tier = tiers[i].sample(cadence_view_sizes(i, probe as f32 + alpha));
                        seen_tiers[tier as usize] = true;
                        let sample = match tier {
                            Tier::Near => {
                                bodies[i].pose(&rig, alpha, &mut pose);
                                CadenceSample::Near(pose.model.clone())
                            }
                            Tier::Mid => {
                                let phase = playbacks[i].sample(&rig, alpha);
                                mids[i].interpolate(&rig, phase, &mut pose);
                                CadenceSample::Mid(pose.model.clone())
                            }
                            Tier::Far => {
                                let before = loop_poses_evaluated();
                                let phase = playbacks[i].sample(&rig, alpha);
                                assert_eq!(loop_poses_evaluated(), before);
                                CadenceSample::Far(phase.clip, phase.phase.to_bits())
                            }
                        };
                        out.insert((i, probe, alpha.to_bits()), (tier, sample));
                    }
                }
                probe += 6;
            }
            advance_to_tick(
                tick + 1,
                &mut advanced_to,
                &mut tiers,
                &mut bodies,
                &mut playbacks,
            );
            for i in 0..3 {
                let tier = tiers[i].sample(cadence_view_sizes(i, tick as f32 + alpha));
                match tier {
                    Tier::Near => {
                        bodies[i].pose(&rig, alpha, &mut pose);
                    }
                    Tier::Mid => {
                        let phase = playbacks[i].sample(&rig, alpha);
                        mids[i].interpolate(&rig, phase, &mut pose);
                    }
                    Tier::Far => {
                        let before = loop_poses_evaluated();
                        let _ = playbacks[i].sample(&rig, alpha);
                        assert_eq!(loop_poses_evaluated(), before);
                    }
                }
            }
            t += 1.0 / hz;
        }
        assert!(
            seen_tiers.into_iter().all(|s| s),
            "all three tiers exercised"
        );
        out
    };

    let hz60 = run(60.0);
    let hz23 = run(23.0);
    let hz120 = run(120.0);
    assert!(hz60.len() > 200);
    let mut compared = 0;
    for (key, value) in &hz60 {
        if let Some(other) = hz23.get(key) {
            assert_eq!(other, value, "60 Hz vs 23 Hz mismatch at {key:?}");
            compared += 1;
        }
        if let Some(other) = hz120.get(key) {
            assert_eq!(other, value, "60 Hz vs 120 Hz mismatch at {key:?}");
        }
    }
    assert!(compared > 200);

    // Instance 0 latched Mid after tick 40 and Near after tick 140 on both cadences.
    assert_eq!(hz60[&(0, 42, 0.35_f32.to_bits())].0, Tier::Mid);
    assert_eq!(hz23[&(0, 42, 0.35_f32.to_bits())].0, Tier::Mid);
    assert_eq!(hz60[&(0, 144, 0.35_f32.to_bits())].0, Tier::Near);
    assert_eq!(hz23[&(0, 144, 0.35_f32.to_bits())].0, Tier::Near);
    // Instance 1 held at 96 +/- 2 px stays Far until 120 px, then holds Mid on return.
    assert_eq!(hz60[&(1, 54, 0.35_f32.to_bits())].0, Tier::Far);
    assert_eq!(hz60[&(1, 168, 0.35_f32.to_bits())].0, Tier::Mid);
}
