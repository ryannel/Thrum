//! A stop from the two-legged walk shown in the player battery.
use crate::native_rig::cook_rig;
use glam::{Mat4, Vec3};
use std::sync::Arc;
use thrum_animation::{Body, Ground, GroundHit, Label, Locomotion, Pose, Published};

const DT: f32 = 1.0 / 60.0;

#[derive(Clone, Copy)]
struct Slope(f32, f32);

impl Slope {
    fn height(self, x: f32, z: f32) -> f32 {
        self.0 * x + self.1 * z
    }

    fn normal(self) -> Vec3 {
        Vec3::new(-self.0, 1.0, -self.1).normalize()
    }

    fn stance(self, x: f32, crouch: bool) -> Published {
        Published::new(Vec3::new(x, self.height(x, 0.0), 0.0), 0.0)
            .in_stance(crouch.then(|| Label::new("crouched")))
    }
}

impl Ground for Slope {
    fn probe(&self, x: f32, z: f32, top: f32) -> Option<GroundHit> {
        let height = self.height(x, z);
        (height <= top).then_some(GroundHit {
            height,
            normal: self.normal(),
        })
    }
}

fn ankles(body: &Body, loc: &Locomotion, pose: &Pose, alpha: f32) -> [Vec3; 2] {
    let world = body.presented(alpha).world(Mat4::IDENTITY);
    [0, 1].map(|i| world.transform_point3(pose.model_position(loc.set().legs()[i].foot() as usize)))
}

fn standing(body: &Body, loc: &Locomotion) -> [Vec3; 2] {
    let mut clip = Pose::default();
    body.locomotion_pose(loc, 1.0, &mut clip);
    clip.globals(loc.parents());
    ankles(body, loc, &clip, 1.0)
}

#[test]
fn the_walker_loads_its_support_before_gathering_the_free_foot() {
    // The clearing's crouched stop. Separate the procedural transfer from
    // the sideways sway in the walk and the sinking hips in the idle clip.
    let (_, loc) = cook_rig("walker");
    let floor = Slope(0.0, 0.0);
    let at = |x| floor.stance(x, true);
    let mut body = Body::on(
        &loc,
        7,
        Mat4::IDENTITY,
        DT,
        0,
        at(0.0),
        Some(Arc::new(floor)),
    );
    let ease = |t: f32| {
        let u = t.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    let pelvis = |p: &Pose| {
        let [a, b] = [0, 1].map(|i| p.model_position(loc.set().legs()[i].chain()[0] as usize));
        (a + b) * 0.5
    };
    let mut x = 0.0;
    let mut steps = 0;
    let mut load = Vec3::ZERO;
    let mut last = Vec3::ZERO;
    for tick in 1_u16..=260 {
        let t = f32::from(tick) * DT;
        x += 0.64 * (ease((t - 0.1) / 0.36) - ease((t - 2.1) / 0.4)) * DT;
        let before = held(&body);
        body.advance(&loc, at(x));
        let pose = drawn(&body, &loc, 1.0);
        let mut raw = Pose::default();
        body.locomotion_pose(&loc, 1.0, &mut raw);
        raw.globals(loc.parents());
        let delta = pelvis(&pose) - pelvis(&raw);
        assert!(
            delta.distance(last) < 0.02,
            "hip step at {tick}: {last:?} to {delta:?}"
        );
        if tick == 150 {
            load = delta;
        }
        let support = held(&body);
        if tick > 150 && before == [true, true] && support != before {
            let i = usize::from(!support[0]);
            let foot = body.held(i).expect("one supporting foot").0;
            let toward = (foot - at(x).position - pelvis(&raw))
                .with_y(0.0)
                .normalize();
            if steps == 0 {
                assert!(
                    load.y < -0.006 && last.dot(toward) > 0.03,
                    "no weight over supporting leg {i} before takeoff at {tick}: brake {load:?}, shift {last:?}"
                );
                // The weight keeps travelling into the gather, never waiting
                // over the rear leg for a second stop after braking.
                assert!(
                    (last - load).dot(toward) > 0.04,
                    "brake {load:?}, takeoff {last:?}"
                );
            } else {
                assert!(
                    last.dot(toward) > 0.015,
                    "new support unloaded before step two at {tick}: {last:?}"
                );
            }
            steps += 1;
        }
        last = delta;
    }
    assert_eq!(steps, 2);
    assert!(last.length() < 0.0001, "persistent offset {last:?}");
}

#[test]
fn the_clearing_walker_finishes_its_step_and_changes_stance() {
    let (_, loc) = cook_rig("walker");
    let floor = Slope(0.0, 0.0);
    let mut body = Body::on(
        &loc,
        7,
        Mat4::IDENTITY,
        DT,
        0,
        floor.stance(0.0, true),
        Some(Arc::new(floor)),
    );
    let mut pose = Pose::default();
    for tick in 1_u16..=500 {
        let at = floor.stance(
            f32::from(tick.min(120)) * DT * 0.8,
            !(250..375).contains(&tick),
        );
        body.advance(&loc, at);
        assert_eq!(body.committed(), at);
        if tick > 120 {
            assert!(
                body.held(0).is_some() || body.held(1).is_some(),
                "no support at {tick}"
            );
        }
        if [240, 370, 499].contains(&tick) {
            body.pose(&loc, 1.0, &mut pose);
            pose.globals(loc.parents());
            let shown = ankles(&body, &loc, &pose, 1.0);
            let targets = standing(&body, &loc);
            for i in [0, 1] {
                assert!(
                    shown[i].distance(targets[i]) < 0.03,
                    "tick {tick}: leg {i} at {:?}, expected {:?}",
                    shown[i],
                    targets[i]
                );
            }
        }
    }
}

fn drawn(body: &Body, loc: &Locomotion, alpha: f32) -> Pose {
    let mut pose = Pose::default();
    body.pose(loc, alpha, &mut pose);
    pose.globals(loc.parents());
    pose
}

fn largest_joint_move(loc: &Locomotion, a: &Pose, b: &Pose) -> f32 {
    (0..loc.joint_count())
        .map(|i| a.model_position(i).distance(b.model_position(i)))
        .fold(0.0, f32::max)
}

fn held(body: &Body) -> [bool; 2] {
    [0, 1].map(|i| body.held(i).is_some())
}

fn check_stop(loc: &Locomotion, entity: u64, floor: Slope, crouch: bool) -> (bool, usize) {
    let mut body = Body::on(
        loc,
        entity,
        Mat4::IDENTITY,
        DT,
        0,
        floor.stance(0.0, crouch),
        Some(Arc::new(floor)),
    );
    let mut last = drawn(&body, loc, 1.0);
    let mut first = None;
    let mut steps = 0;
    let mut max_jump = 0.0_f32;
    let mut worst = 0.0_f32;
    let mut worst_join = 0.0_f32;
    for tick in 1_u16..=280 {
        let at = floor.stance(
            f32::from(tick.min(120)) * DT * if crouch { 0.5 } else { 0.9 },
            crouch,
        );
        let before = held(&body);
        body.advance(loc, at);
        let pose = drawn(&body, loc, 1.0);
        if tick > 120
            && loc.set().loops()[body.playing()].role() == thrum_asset::animation::LoopRole::Idle
        {
            first.get_or_insert(before == [true, true]);
            let support = held(&body);
            assert!(
                support.iter().any(|&v| v),
                "lost both feet at {tick} for {entity}"
            );
            if before == [true, true] && support != before {
                steps += 1;
                let lifted = usize::from(support[0]);
                let targets = standing(&body, loc);
                if !body.changing() {
                    let errors = [0, 1].map(|i| {
                        (targets[i] - body.held_before(i).expect("double support").0)
                            .with_y(0.0)
                            .length()
                    });
                    assert!(
                        errors[lifted] + 0.001 >= errors[1 - lifted],
                        "nearer leg first, {errors:?} leg {lifted}"
                    );
                }
            }
            max_jump = max_jump.max(largest_joint_move(loc, &last, &pose));
            let join = drawn(&body, loc, 0.0);
            let drift = largest_joint_move(loc, &last, &join);
            worst_join = worst_join.max(drift);
            for alpha in [0.5, 1.0] {
                let current = drawn(&body, loc, alpha);
                for (i, p) in ankles(&body, loc, &current, alpha).into_iter().enumerate() {
                    let under = floor.height(p.x, p.z) + loc.grounds()[i] / floor.normal().y;
                    worst = worst.max(under - p.y);
                    if let Some((point, _)) = body.held_before(i)
                        && body.held(i).is_some()
                    {
                        assert!(
                            p.distance(point) < 0.004,
                            "support slip at {tick} for {entity} {i}, {p:?} vs {point:?}"
                        );
                    }
                }
            }
            if tick > 235 {
                let targets = standing(&body, loc);
                for (i, p) in ankles(&body, loc, &pose, 1.0).into_iter().enumerate() {
                    let (lock, q) = body.held(i).expect("a settled foot");
                    assert!(
                        (lock - targets[i]).with_y(0.0).length() < 0.031,
                        "{i} placement at {tick} for {entity} {lock:?} vs {:?}",
                        targets[i]
                    );
                    assert!(
                        (p.y - floor.height(p.x, p.z) - loc.grounds()[i] / floor.normal().y).abs()
                            < 0.003
                    );
                    assert!((q * Vec3::Y).dot(floor.normal()) > 0.999);
                }
            }
        }
        last = pose;
    }
    assert!(
        max_jump < 0.060 && worst_join < 0.005 && worst < 0.003,
        "stop entity {entity}, double {first:?}, steps {steps}, joint {max_jump}, join {worst_join}, slope penetration {worst}"
    );
    assert!(steps <= 2);
    (first.expect("the rig came to a stop"), steps)
}

#[test]
fn stops_from_swing_and_double_support_hold_one_foot_through_every_landing() {
    let (_, loc) = cook_rig("walker");
    let mut double = false;
    let mut swing = false;
    let mut pair = false;
    for entity in 0..16 {
        let (both, steps) = check_stop(&loc, entity, Slope(0.0, 0.0), true);
        double |= both;
        swing |= !both;
        pair |= steps == 2;
    }
    assert!(double && swing && pair);
}

#[test]
fn each_sole_follows_the_slope_all_the_way_to_its_target() {
    let (_, loc) = cook_rig("walker");
    for slope in [Slope(0.23, 0.0), Slope(-0.23, 0.0), Slope(0.0, 0.24)] {
        for entity in [0, 7, 11] {
            check_stop(&loc, entity, slope, true);
        }
    }
}

#[test]
fn the_staggered_stance_is_the_goal_and_quiet_feet_do_not_shuffle() {
    let (_, loc) = cook_rig("human");
    for slope in [Slope(0.0, 0.0), Slope(0.18, 0.0), Slope(0.0, -0.19)] {
        let start = slope.stance(0.0, false);
        let mut body = Body::on(
            &loc,
            558,
            Mat4::IDENTITY,
            DT,
            0,
            start,
            Some(Arc::new(slope)),
        );
        let original = [body.held(0), body.held(1)];
        assert!(original.iter().all(Option::is_some));
        for tick in 1..=240 {
            let gaze = (80..150).contains(&tick).then(|| Label::new("gaze"));
            body.advance(&loc, start.doing(gaze));
            assert_eq!(
                original,
                [body.held(0), body.held(1)],
                "unwanted step at {tick}"
            );
        }
        let mut gathered = false;
        for tick in 1_u16..=290 {
            let p = slope.stance(0.95 * DT * f32::from(tick.min(97)), false);
            body.advance(&loc, p);
            if tick > 135 {
                gathered |= held(&body) != [true, true];
            }
            if tick > 230 {
                let pose = drawn(&body, &loc, 1.0);
                let mut raw = Pose::default();
                body.locomotion_pose(&loc, 1.0, &mut raw);
                raw.globals(loc.parents());
                assert!(
                    pose.model_rotation(0).angle_between(raw.model_rotation(0)) < 0.002,
                    "torso on slope"
                );
                assert!(pose.model_position(1).y <= raw.model_position(1).y + 1e-4);
                let [a, b] = ankles(&body, &loc, &pose, 1.0);
                assert!((a.x - b.x - 0.30).abs() < 0.027, "lost stagger {a:?} {b:?}");
                assert_eq!(held(&body), [true, true]);
            }
        }
        assert!(gathered);
    }
}

#[test]
fn a_change_of_stance_during_a_step_keeps_support_and_lands_softly() {
    let (_, loc) = cook_rig("walker");
    let slope = Slope(0.0, 0.18);
    for delay in 1..16 {
        let start = slope.stance(0.0, false);
        let mut body = Body::on(
            &loc,
            11,
            Mat4::IDENTITY,
            DT,
            0,
            start,
            Some(Arc::new(slope)),
        );
        let mut airborne = 0;
        let mut landed = false;
        let mut feet = ankles(&body, &loc, &drawn(&body, &loc, 1.0), 1.0);
        for tick in 1..=140 {
            let at = slope.stance(0.0, tick >= 20 && airborne < delay);
            let before = held(&body);
            body.advance(&loc, at);
            let after = held(&body);
            assert!(after.contains(&true));
            if after != [true, true] {
                airborne += 1;
            }
            let now = ankles(&body, &loc, &drawn(&body, &loc, 1.0), 1.0);
            for i in [0, 1] {
                let distance = now[i].distance(feet[i]);
                if before[i] && after[i] {
                    assert!(distance < 0.003, "sliding support at tick {tick}");
                } else if after[i] {
                    landed = true;
                    assert!(
                        distance < 0.008,
                        "late stance change, delay {delay}, final step {distance} at tick {tick}"
                    );
                }
            }
            feet = now;
        }
        assert!(landed && held(&body) == [true, true]);
        for (i, foot) in feet.into_iter().enumerate() {
            let error = foot - standing(&body, &loc)[i];
            assert!(error.with_y(0.0).length() < 0.028);
        }
    }
}

fn rig_with_turns() -> Locomotion {
    use crate::rig;
    use thrum_asset::{ProductBytes, animation::LocomotionSet};
    // Keep the existing pair with opposed contacts from the CPU turn fixture.
    let (joints, mut data) = rig::parts();
    data.legs.truncate(2);
    let (contacts, remainder) = data.contacts.as_chunks::<4>();
    assert_eq!(
        remainder.len(),
        0,
        "one contact for each of four legs per loop"
    );
    data.contacts = contacts.iter().flat_map(|x| [x[0], x[1]]).collect();
    let set = LocomotionSet::open(ProductBytes::copy_from(&LocomotionSet::encode(&data)))
        .expect("turn fixture");
    Locomotion::new(Arc::new(set), &rig::skeleton_of(&joints)).expect("turn rig")
}

#[test]
fn a_new_stride_or_turn_redirects_the_raised_foot_and_keeps_the_other_planted() {
    use thrum_asset::animation::LoopRole;
    let loc = rig_with_turns();
    let floor = Slope(0.0, 0.0);
    for (turn, delay) in (0..=12).flat_map(|delay| [(false, delay), (true, delay)]) {
        let mut body = Body::on(
            &loc,
            11,
            Mat4::IDENTITY,
            DT,
            0,
            floor.stance(0.0, false),
            Some(Arc::new(floor)),
        );
        let mut step = None;
        let mut moved = false;
        let mut prev = drawn(&body, &loc, 1.0);
        let mut prev_ankles = ankles(&body, &loc, &prev, 1.0);
        let mut prev_delta = [Vec3::ZERO; 2];
        let mut largest = 0.0_f32;
        for tick in 1_u16..=235 {
            let since = step.map_or(0, |(at, _)| tick.saturating_sub(at + delay));
            let dt = f32::from(since) * DT;
            let x = f32::from(tick.min(120)) * DT * 0.46;
            let mut at = floor.stance(x, false);
            if turn {
                at.yaw = dt * 0.8;
            } else {
                at.position.x += dt * 0.46;
            }
            let old = [body.held(0), body.held(1)];
            body.advance(&loc, at);
            let current = drawn(&body, &loc, 1.0);
            let feet = ankles(&body, &loc, &current, 1.0);
            let delta = [0, 1].map(|i| feet[i] - prev_ankles[i]);
            let support = held(&body);
            let role = loc.set().loops()[body.playing()].role();
            if tick > 120
                && role == LoopRole::Idle
                && old.iter().all(Option::is_some)
                && support != [true, true]
            {
                step.get_or_insert((tick, usize::from(support[0])));
            }
            if let Some((_, i)) = step {
                assert!(support.iter().any(|&v| v), "lost both feet at {tick}");
                let join = largest_joint_move(&loc, &prev, &drawn(&body, &loc, 0.0));
                assert!(
                    join < 0.005,
                    "turn {turn} delay {delay} discontinuity {join} at {tick}"
                );
                let change = largest_joint_move(&loc, &prev, &current);
                largest = largest.max(change);
                if role != LoopRole::Idle && !moved {
                    assert_eq!(
                        role,
                        if turn {
                            LoopRole::Turn
                        } else {
                            LoopRole::Travel
                        }
                    );
                    assert!(old[1 - i].is_some() && old[1 - i] == body.held(1 - i));
                    assert!(old[i].is_none() && body.held(i).is_none());
                    assert!(loc.set().contact(body.playing(), 1 - i).down(body.phase()));
                    assert!(!loc.set().contact(body.playing(), i).down(body.phase()));
                    let mut expected = prev_ankles[i] + prev_delta[i];
                    expected.y = expected.y.max(loc.grounds()[i]);
                    assert!(
                        feet[i].distance(expected) < 0.001,
                        "turn {turn} delay {delay}: expected {expected:?}, found {:?}",
                        feet[i]
                    );
                    if delay == 4 {
                        assert!(feet[i].y > loc.grounds()[i] + 0.005);
                    }
                    assert!(feet[i].y >= loc.grounds()[i] - 0.0001);
                    moved = true;
                }
            }
            prev = current;
            prev_ankles = feet;
            prev_delta = delta;
        }
        assert!(
            moved && largest < 0.06,
            "turn {turn} step {step:?}, largest joint motion {largest} m"
        );
    }
}

#[test]
fn the_raising_knee_keeps_its_bend_on_an_uphill_restart() {
    // The clearing's pause on the climb. At 12.305 s the loaded knee
    // turned inside out for three ticks when the gait caught up to the foot.
    let (_, loc) = cook_rig("walker");
    for floor in [Slope(0.7 / 3.0, 0.0), Slope(0.0, 0.0), Slope(-0.15, 0.0)] {
        uphill_restart(&loc, floor);
    }
}

fn uphill_restart(loc: &Locomotion, floor: Slope) {
    let ease = |t: f32| {
        let u = t.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    let mut body = Body::on(
        loc,
        7,
        Mat4::IDENTITY,
        DT,
        600,
        floor.stance(0.0, false),
        Some(Arc::new(floor)),
    );
    let mut x = 0.0;
    let mut min_bend = 1.0_f32;
    let mut largest = 0.0_f32;
    let mut widest = 0.0_f32;
    let mut last = drawn(&body, loc, 1.0);
    let mut redirected = false;
    for tick in 601_u16..=790 {
        let t = f32::from(tick) * DT;
        let speed =
            ease((t - 10.3) / 0.4) - ease((t - 11.45) / 0.2) + 1.02 * ease((t - 11.94) / 0.25);
        x += speed * DT;
        let before = held(&body);
        let old = body.playing();
        body.advance(loc, floor.stance(x, false));
        if tick > 716 && old != body.playing() && before[0] != before[1] {
            redirected = true;
        }
        let current = drawn(&body, loc, 1.0);
        if tick >= 715 {
            largest = largest.max(largest_joint_move(loc, &last, &current));
            for alpha in [0.25, 0.5, 0.75, 1.0] {
                let pose = drawn(&body, loc, alpha);
                let feet = ankles(&body, loc, &pose, alpha);
                widest = widest.max((feet[0].x - feet[1].x).abs());
                for l in loc.set().legs() {
                    let p = |i: usize| pose.model_position(l.chain()[i] as usize);
                    let normal = (p(0) - p(1)).cross(p(2) - p(1));
                    min_bend = min_bend.min(normal.z);
                }
            }
        }
        last = current;
    }
    assert!(redirected);
    assert!(
        min_bend > 0.0 && largest < 0.12 && widest < 0.75,
        "grade {}, min bend {min_bend}, largest step {largest}, widest stride {widest}",
        floor.0
    );
}

#[test]
fn the_same_ticks_and_a_held_pause_draw_identically_with_no_new_ground_probes() {
    use thrum_animation::{Animator, Support, ground_queries_made};
    let (_, loc) = cook_rig("walker");
    let loc = Arc::new(loc);
    let floor = Slope(-0.15, 0.1);
    let route = |tick: u64| {
        let n = u16::try_from(tick.min(120)).expect("walk is 120 ticks");
        let at = floor.stance(f32::from(n) * DT * 0.5, !(145..210).contains(&tick));
        match tick {
            262..=280 => at.supported(Support::Held),
            281..=300 => at.supported(Support::Air),
            _ => at,
        }
    };
    let run = || {
        Animator::new(Arc::clone(&loc), 7, Mat4::IDENTITY, DT, 0, route).on_ground(Arc::new(floor))
    };
    let (mut full, mut skipped) = (run(), run());
    let mut lifted = false;
    for tick in 1..=310 {
        let a = full.at(tick);
        let at = route(tick);
        assert_eq!(a.committed(), at);
        if at.support != Support::Ground {
            assert_eq!(held(a), [false, false]);
        }
        let count = ground_queries_made();
        let pose = drawn(a, &loc, 0.42);
        let pause = drawn(a, &loc, 0.42);
        assert_eq!(ground_queries_made(), count);
        assert_eq!(largest_joint_move(&loc, &pose, &pause), 0.0);
        if tick % 7 == 0 {
            let b = skipped.at(tick);
            assert_eq!(largest_joint_move(&loc, &pose, &drawn(b, &loc, 0.42)), 0.0);
            assert_eq!(held(a), held(b));
            lifted |= tick > 140 && tick < 200 && held(b) != [true, true];
        }
    }
    assert!(lifted);
    assert_eq!(
        largest_joint_move(
            &loc,
            &drawn(full.at(151), &loc, 0.8),
            &drawn(run().at(151), &loc, 0.8)
        ),
        0.0
    );
}

#[test]
fn a_four_legged_stop_keeps_the_hooves_where_the_stride_left_them() {
    let loc = crate::rig::locomotion();
    let floor = Slope(0.0, 0.0);
    let mut body = Body::on(
        &loc,
        7,
        Mat4::IDENTITY,
        DT,
        0,
        floor.stance(0.0, false),
        Some(Arc::new(floor)),
    );
    let mut locked = None;
    for tick in 1_u16..=620 {
        let at = floor.stance(f32::from(tick.min(140)) * DT * 0.7, false);
        body.advance(&loc, at);
        let points = [0, 1, 2, 3].map(|i| body.held(i));
        if tick > 140
            && loc.set().loops()[body.playing()].role() == thrum_asset::animation::LoopRole::Idle
            && points.iter().all(Option::is_some)
        {
            locked.get_or_insert(points);
        }
        if let Some(hooves) = locked {
            assert_eq!(points, hooves, "hooves moved at {tick}");
        }
        if tick == 220 {
            assert!(locked.is_some());
        }
    }
}

#[test]
fn the_deer_keeps_its_existing_overreach_step() {
    let (_, loc) = cook_rig("roe");
    let floor = Slope(0.0, 0.0);
    let mut body = Body::on(
        &loc,
        7,
        Mat4::IDENTITY,
        DT,
        0,
        floor.stance(0.0, false),
        Some(Arc::new(floor)),
    );
    let mut original = None;
    for tick in 1_u16..=620 {
        body.advance(
            &loc,
            floor.stance(f32::from(tick.min(140)) * DT * 0.7, false),
        );
        let mut points = [0, 1, 2, 3].map(|i| body.held(i));
        if tick == 174 {
            original = Some(points);
        }
        if let Some(ref mut locked) = original {
            // Same overreach release as before two-legged stops. The other three
            // feet hold even while this leg is outside its reach.
            if tick == 188 {
                locked[1] = points[1];
            }
            if (176..188).contains(&tick) {
                assert!(points[1].is_none());
                points[1] = locked[1];
            } else {
                assert!(points.iter().all(Option::is_some));
            }
            assert_eq!(points, *locked, "deer moved at {tick}");
        }
    }
}
