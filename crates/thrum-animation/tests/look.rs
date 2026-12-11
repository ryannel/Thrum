//! ANIMATION WP2.4: a look target turns the look chain, each joint by its share and within its
//! limit, and the turn approaches and returns continuously.
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use thrum_animation::{Animator, Locomotion, Pose, Published};
use thrum_asset::ProductBytes;
use thrum_asset::animation::LocomotionSet;

use crate::rig::{self, HEAD, NECK, Route, hold, look_chain, skeleton_of};

/// The head faces a target in reach within this angle once the turn has settled, in radians:
/// the turn is aimed from the head's place before it turns, which moves a little as the neck does.
const FACING_TOLERANCE: f32 = 0.05;
/// A joint's turn is within this of its share, or of its limit, in radians.
const SHARE_TOLERANCE: f32 = 0.01;
/// The head turns at most this far from one tick to the next, in radians: a quick swing of the
/// head from one side to the other is about 0.13, and a snap is the whole swing of nearly 3.
const TICK_TURN: f32 = 0.15;

/// Standing at the origin facing +x for `seconds`, watching `target(tick)`.
fn standing(seconds: f32, target: impl Fn(u64) -> Option<Vec3> + 'static) -> Route {
    let mut route = Route::new(hold(seconds, 0.0, 0.0));
    for (tick, p) in route.at.iter_mut().enumerate() {
        *p = p.looking_at(target(tick as u64));
    }
    route
}

fn animator_with(
    locomotion: Arc<Locomotion>,
    route: &Route,
) -> Animator<impl Fn(u64) -> Published + use<>> {
    Animator::new(locomotion, 5, Mat4::IDENTITY, rig::DT, 0, route.source())
}

/// Heading about up of a model rotation's forward axis.
fn heading(rotation: Quat) -> f32 {
    let f = rotation * Vec3::X;
    (-f.z).atan2(f.x)
}

fn elevation(rotation: Quat) -> f32 {
    (rotation * Vec3::X).y.asin()
}

/// Each look joint's turn about up and about its side, beyond the pose with no target, at `tick`.
fn turns(route: &Route, tick: u64) -> ([f32; 2], [f32; 2], Pose) {
    let mut watching = rig::animator(route, 5);
    let blank = Route {
        at: route.at.iter().map(|p| p.looking_at(None)).collect(),
    };
    let mut plain = rig::animator(&blank, 5);
    let (mut a, mut b) = (Pose::default(), Pose::default());
    watching.sample(tick, 0.0, &mut a);
    plain.sample(tick, 0.0, &mut b);
    let mut yaw = [0.0; 2];
    let mut pitch = [0.0; 2];
    let mut before = (0.0, 0.0);
    for (k, joint) in [NECK, HEAD].into_iter().enumerate() {
        let j = joint as usize;
        let total = (
            rig_wrap(heading(a.model_rotation(j)) - heading(b.model_rotation(j))),
            elevation(a.model_rotation(j)) - elevation(b.model_rotation(j)),
        );
        yaw[k] = total.0 - before.0;
        pitch[k] = total.1 - before.1;
        before = total;
    }
    (yaw, pitch, a)
}

fn rig_wrap(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

#[test]
fn ahead_to_each_side_above_and_behind_each_joint_takes_its_share_within_its_limit() {
    let chain = look_chain();
    let reach: f32 = chain.iter().map(|j| j.limit).sum();
    // The head stands near (0.65, 1.0, 0) in model space.
    for (name, target, facing) in [
        ("ahead", Vec3::new(6.0, 1.0, 0.0), true),
        ("left", Vec3::new(4.0, 1.0, -3.0), true),
        ("right", Vec3::new(4.0, 1.0, 3.0), true),
        ("above", Vec3::new(5.0, 4.0, 0.0), true),
        ("far left", Vec3::new(0.65, 1.0, -6.0), false),
        ("behind", Vec3::new(-6.0, 1.0, 0.3), false),
    ] {
        let route = standing(3.0, move |_| Some(target));
        let tick = route.ticks() - 2;
        let (yaw, pitch, pose) = turns(&route, tick);
        for (k, joint) in chain.iter().enumerate() {
            assert!(
                yaw[k].abs() <= joint.limit + SHARE_TOLERANCE
                    && pitch[k].abs() <= joint.limit + SHARE_TOLERANCE,
                "{name}: joint {k} turned {} and {} past its limit {}",
                yaw[k],
                pitch[k],
                joint.limit
            );
        }
        let total = yaw[0] + yaw[1];
        if total.abs() + SHARE_TOLERANCE < reach
            && yaw[0].abs() + SHARE_TOLERANCE < chain[0].limit
            && yaw[1].abs() + SHARE_TOLERANCE < chain[1].limit
        {
            // Neither joint at its limit: each takes its share of the turn.
            let share = chain[0].share / (chain[0].share + chain[1].share);
            assert!(
                (yaw[0] - share * total).abs() < SHARE_TOLERANCE,
                "{name}: the neck took {} of {total}",
                yaw[0]
            );
        }
        let head = pose.model_position(HEAD as usize);
        let rotation = pose.model_rotation(HEAD as usize);
        let wanted = (-(target.z - head.z)).atan2(target.x - head.x);
        let off = rig_wrap(heading(rotation) - wanted).abs();
        if facing {
            let lift = (target.y - head.y).atan2((target - head).with_y(0.0).length());
            assert!(
                off < FACING_TOLERANCE,
                "{name}: the head is {off} rad off the target"
            );
            assert!(
                (elevation(rotation) - lift).abs() < FACING_TOLERANCE + 0.1,
                "{name}: the head's elevation {} beside {lift}",
                elevation(rotation)
            );
        } else {
            // Out of reach: every joint stops at its limit, turned towards the target's side.
            for (k, joint) in chain.iter().enumerate() {
                assert!(
                    (yaw[k].abs() - joint.limit).abs() < SHARE_TOLERANCE,
                    "{name}: joint {k} turned {} short of its limit {}",
                    yaw[k],
                    joint.limit
                );
            }
            assert!(
                off > FACING_TOLERANCE,
                "{name}: an unreachable target is faced"
            );
        }
    }
}

#[test]
fn the_approach_to_a_new_target_and_the_return_when_it_is_removed_are_continuous() {
    // A target appears to the left, moves round behind the body to the right, then goes.
    let route = standing(7.0, |tick| {
        let t = tick as f32 * rig::DT;
        if !(0.5..5.0).contains(&t) {
            return None;
        }
        let angle = 0.8 + (t - 0.5) * 0.9;
        Some(Vec3::new(4.0 * angle.cos(), 1.0, -4.0 * angle.sin()))
    });
    let mut animator = rig::animator(&route, 5);
    let mut pose = Pose::default();
    let mut last: Option<f32> = None;
    let mut turned: f32 = 0.0;
    for tick in 0..route.ticks() - 1 {
        for alpha in [0.0, 0.5] {
            animator.sample(tick, alpha, &mut pose);
            let now = heading(pose.model_rotation(HEAD as usize));
            if let Some(last) = last {
                let step = rig_wrap(now - last).abs();
                assert!(
                    step < TICK_TURN / 2.0 + 1e-3,
                    "tick {tick}: the head turned {step} rad"
                );
            }
            turned = turned.max(now.abs());
            last = Some(now);
        }
    }
    assert!(turned > 1.0, "the head never turned far: {turned}");
    let rest = heading(pose.model_rotation(HEAD as usize));
    assert!(rest.abs() < 0.02, "the head has not eased back: {rest}");
}

#[test]
fn a_skeleton_with_no_look_chain_is_posed_as_if_it_had_no_target() {
    let (joints, mut parts) = rig::parts();
    parts.look.clear();
    let set = LocomotionSet::open(ProductBytes::copy_from(&LocomotionSet::encode(&parts)))
        .expect("set opens");
    let locomotion =
        Arc::new(Locomotion::new(Arc::new(set), &skeleton_of(&joints)).expect("set binds"));
    let watching = standing(2.0, |_| Some(Vec3::new(1.0, 1.0, -4.0)));
    let blank = standing(2.0, |_| None);
    let mut a = animator_with(Arc::clone(&locomotion), &watching);
    let mut b = animator_with(locomotion, &blank);
    let (mut pa, mut pb) = (Pose::default(), Pose::default());
    for tick in 0..watching.ticks() - 1 {
        a.sample(tick, 0.5, &mut pa);
        b.sample(tick, 0.5, &mut pb);
        assert_eq!(pa.model, pb.model, "tick {tick}");
    }
}
