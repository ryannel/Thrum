//! ANIMATION WP1.7: planted feet hold where they landed, and each leg is solved to its foot.
use std::f32::consts::FRAC_PI_2;

use glam::{Mat4, Quat, Vec3};
use thrum_animation::{Locomotion, Pose, Published, STRAIGHT_SHARE, solve_leg};
use thrum_asset::animation::{JointTransform, Leg, pack_name};

use crate::rig::{
    self, DT, Route, SEGMENT, TROT_LOOP, TURN_LEFT, TURN_RIGHT, WALK_LOOP, foot, hold, ramp,
};

/// A held foot stays within this distance of where it landed, in metres.
const HOLD_TOLERANCE: f32 = 1e-3;
/// A held foot's heading stays within this angle of the one it landed with, in radians.
const HEADING_TOLERANCE: f32 = 0.01;
/// A solved foot reaches its target within this distance.
const REACH_TOLERANCE: f32 = 1e-4;
/// On a straight run at steady speed the layer moves no joint further than this: the slip a
/// clip sampled between its frames shows, which the layer removes.
const STRAIGHT_TOLERANCE: f32 = 5e-3;

fn heading(q: Quat) -> f32 {
    let f = q * Vec3::X;
    (-f.z).atan2(f.x)
}

/// Run `route`, and at each tick check every held foot through the interval that follows at
/// several fractions. Return how many held-foot samples were checked for each loop.
fn held_feet_stay(route: &Route) -> std::collections::BTreeMap<usize, usize> {
    let mut animator = rig::animator(route, 31);
    let locomotion = rig::locomotion();
    let mut pose = Pose::default();
    let mut checked = std::collections::BTreeMap::new();
    for tick in 1..route.ticks() - 1 {
        let body = animator.at(tick);
        let playing = body.playing();
        let phase = body.phase();
        let held: Vec<Option<(Vec3, Quat)>> = (0..4).map(|leg| body.held(leg)).collect();
        for (leg, h) in held.iter().enumerate() {
            let down = locomotion.set().contact(playing, leg).down(phase);
            if h.is_some() {
                assert!(down, "tick {tick}: leg {leg} held out of contact");
            }
        }
        for alpha in [0.0, 0.3, 0.7, 1.0] {
            let (at, _) = animator.sample(tick, alpha, &mut pose);
            assert!(pose.model.iter().all(Mat4::is_finite));
            for (leg, h) in held.iter().enumerate() {
                let Some((position, rotation)) = *h else {
                    continue;
                };
                let shown = rig::world(at, &pose, foot(leg));
                let error = shown.distance(position);
                assert!(
                    error < HOLD_TOLERANCE,
                    "tick {tick} alpha {alpha}: leg {leg} of loop {playing} moved {error} m"
                );
                let turned = at.rotation() * pose.model_rotation(foot(leg));
                let swivel = rig_wrap(heading(turned) - heading(rotation)).abs();
                assert!(
                    swivel < HEADING_TOLERANCE,
                    "tick {tick} alpha {alpha}: leg {leg} swivelled {swivel} rad"
                );
                *checked.entry(playing).or_insert(0) += 1;
            }
        }
    }
    checked
}

fn rig_wrap(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

#[test]
fn a_planted_foot_holds_through_a_run_a_change_of_speed_and_gait_an_arc_and_a_turn() {
    let route = Route::new(
        hold(0.5, 0.0, 0.0)
            .chain(ramp(1.0, (0.0, 0.0), (0.45, 0.0)))
            .chain(hold(1.5, 0.45, 0.0))
            .chain(ramp(1.5, (0.45, 0.0), (1.4, 0.0)))
            .chain(hold(1.0, 1.4, 0.0))
            .chain(ramp(1.0, (1.4, 0.0), (0.5, 0.0)))
            .chain(hold(2.0, 0.5, 0.7))
            .chain(ramp(1.0, (0.5, 0.0), (0.0, 0.0)))
            .chain(hold(1.5, 0.0, 0.8))
            .chain(hold(0.5, 0.0, 0.0))
            .chain(hold(1.5, 0.0, -0.8)),
    );
    let checked = held_feet_stay(&route);
    for (loop_index, name) in [
        (WALK_LOOP, "walk"),
        (TROT_LOOP, "trot"),
        (TURN_LEFT, "turn left"),
        (TURN_RIGHT, "turn right"),
    ] {
        assert!(
            checked.get(&loop_index).copied().unwrap_or(0) > 50,
            "too few held {name} samples: {checked:?}"
        );
    }
}

/// After a change of loop a foot in contact waits at most this many ticks to land: the length of
/// the change, at 60 ticks a second.
const MAX_UNHELD_TICKS: usize = 18;
/// The drawn foot moves no further than this over the floor while its contact is down, in metres:
/// a waiting foot lands before it has slid more than a fraction of this.
const CONTACT_SLIDE_TOLERANCE: f32 = 0.01;
/// A drawn foot this close to the floor is on it; higher, it is still finishing a step.
const ON_FLOOR: f32 = 1e-3;
/// A held foot is drawn within this distance of the floor's height, and no foot further under it,
/// in metres.
const FLOOR_TOLERANCE: f32 = 5e-3;

/// Run `route` for `entity` and, for each leg, follow every stretch of ticks where the playing
/// loop's contact holds it down, across changes of loop. Fail if the leg goes unheld for more than
/// `MAX_UNHELD_TICKS` in a row while down, if its drawn foot, while on the floor, moves over it by
/// more than `CONTACT_SLIDE_TOLERANCE` within one stretch, or if a held foot is drawn off the
/// floor or any foot under it. Returns (largest unheld run, largest slide).
fn every_foot_in_contact_is_held(route: &Route, entity: u64) -> (usize, f32) {
    let mut animator = rig::animator(route, entity);
    let locomotion = rig::locomotion();
    let mut pose = Pose::default();
    let mut start: [Option<Vec3>; 4] = [None; 4];
    let mut unheld = [0_usize; 4];
    let (mut worst_unheld, mut worst_slide) = (0, 0.0_f32);
    for tick in 1..route.ticks() - 1 {
        let body = animator.at(tick);
        let (playing, phase) = (body.playing(), body.phase());
        let held: Vec<bool> = (0..4).map(|leg| body.held(leg).is_some()).collect();
        // Drawn at the start of the interval after `tick`, where `tick`'s feet are shown.
        let (at, _) = animator.sample(tick, 0.0, &mut pose);
        for leg in 0..4 {
            // The sole, which the clips stand on the floor: the foot joint is `SOLE` above it.
            let shown = rig::world(at, &pose, foot(leg)) - Vec3::Y * rig::SOLE;
            assert!(
                shown.y > -FLOOR_TOLERANCE,
                "entity {entity} tick {tick}: leg {leg} of loop {playing} drawn {} m under the floor",
                -shown.y
            );
            if !locomotion.set().contact(playing, leg).down(phase) {
                start[leg] = None;
                unheld[leg] = 0;
                continue;
            }
            if shown.y > ON_FLOOR {
                start[leg] = None;
            }
            let first = if shown.y > ON_FLOOR {
                shown
            } else {
                *start[leg].get_or_insert(shown)
            };
            if held[leg] {
                assert!(
                    shown.y.abs() < FLOOR_TOLERANCE,
                    "entity {entity} tick {tick}: leg {leg} of loop {playing} held {} m off the floor",
                    shown.y
                );
            }
            let slide = Vec3::new(shown.x - first.x, 0.0, shown.z - first.z).length();
            worst_slide = worst_slide.max(slide);
            assert!(
                slide < CONTACT_SLIDE_TOLERANCE,
                "entity {entity} tick {tick}: leg {leg} of loop {playing} slid {slide} m in contact"
            );
            unheld[leg] = if held[leg] { 0 } else { unheld[leg] + 1 };
            worst_unheld = worst_unheld.max(unheld[leg]);
            assert!(
                unheld[leg] <= MAX_UNHELD_TICKS,
                "entity {entity} tick {tick}: leg {leg} of loop {playing} in contact and unheld \
                 for {} ticks",
                unheld[leg]
            );
        }
    }
    (worst_unheld, worst_slide)
}

#[test]
fn every_foot_in_contact_is_held_through_a_stop_and_each_turn_on_the_spot() {
    // Stop from a walk, stand, then turn on the spot each way with a stand between, from a trot
    // too; and a walk that stops straight into a turn. Several entities, so the feet are caught
    // at different points of their cycles at each change of loop.
    let routes = [
        Route::new(
            hold(1.0, 0.0, 0.0)
                .chain(ramp(1.0, (0.0, 0.0), (0.6, 0.0)))
                .chain(hold(2.0, 0.6, 0.0))
                .chain(ramp(1.0, (0.6, 0.0), (0.0, 0.0)))
                .chain(hold(1.0, 0.0, 0.0))
                .chain(hold(2.0, 0.0, 0.8))
                .chain(hold(1.0, 0.0, 0.0))
                .chain(hold(2.0, 0.0, -0.8))
                .chain(hold(0.5, 0.0, 0.0)),
        ),
        Route::new(
            hold(0.5, 0.0, 0.0)
                .chain(ramp(1.5, (0.0, 0.0), (1.4, 0.0)))
                .chain(hold(1.0, 1.4, 0.0))
                .chain(ramp(1.0, (1.4, 0.0), (0.0, 0.0)))
                .chain(hold(1.5, 0.0, -0.8))
                .chain(ramp(1.0, (0.0, 0.0), (0.5, 0.7)))
                .chain(ramp(0.5, (0.5, 0.7), (0.0, 0.0)))
                .chain(hold(1.5, 0.0, 0.8))
                .chain(hold(0.5, 0.0, 0.0)),
        ),
    ];
    for route in &routes {
        for entity in (1..=24).chain([99, 1234]) {
            let (unheld, slide) = every_foot_in_contact_is_held(route, entity);
            assert!(unheld <= MAX_UNHELD_TICKS && slide < CONTACT_SLIDE_TOLERANCE);
        }
    }
}

#[test]
fn a_foot_releases_at_the_end_of_its_contact() {
    let route = Route::new(hold(0.5, 0.0, 0.0).chain(hold(3.0, 0.45, 0.0)));
    let mut animator = rig::animator(&route, 8);
    let locomotion = rig::locomotion();
    let (mut releases, mut landings) = (0, 0);
    let mut was: Vec<bool> = vec![false; 4];
    for tick in 60..route.ticks() {
        let body = animator.at(tick);
        assert_eq!(body.playing(), WALK_LOOP);
        for (leg, was) in was.iter_mut().enumerate() {
            let down = locomotion.set().contact(WALK_LOOP, leg).down(body.phase());
            let held = body.held(leg).is_some();
            assert_eq!(held, down, "tick {tick} leg {leg}: held follows contact");
            releases += usize::from(*was && !held);
            landings += usize::from(!*was && held);
            *was = held;
        }
    }
    assert!(
        releases >= 8 && landings >= 8,
        "{releases} releases, {landings} landings"
    );
}

/// A pose of the rig at rest, its legs straight.
fn rest(locomotion: &Locomotion) -> Pose {
    let (joints, _) = rig::parts();
    let mut pose = Pose::default();
    for j in &joints {
        pose.rotations.push(Quat::IDENTITY);
        pose.translations.push(Vec3::from(j.rest.translation));
        pose.scales.push(Vec3::ONE);
        pose.model.push(Mat4::IDENTITY);
    }
    pose.globals(locomotion.parents());
    pose
}

fn bent(locomotion: &Locomotion, leg: &Leg) -> Pose {
    let mut pose = rest(locomotion);
    pose.rotations[leg.chain()[0] as usize] = Quat::from_rotation_z(-0.4);
    pose.rotations[leg.chain()[1] as usize] = Quat::from_rotation_z(0.8);
    pose.globals(locomotion.parents());
    pose
}

#[test]
fn a_two_bone_leg_reaches_any_target_within_its_reach() {
    let locomotion = rig::locomotion();
    let leg = locomotion.set().legs()[0];
    let hip = bent(&locomotion, &leg).model_position(leg.chain()[0] as usize);
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / (1_u64 << 24) as f32
    };
    for _ in 0..500 {
        // Anywhere below the hip between a fifth of the leg and nearly all of it.
        let direction = Vec3::new(next() - 0.5, -0.3 - next(), next() - 0.5).normalize();
        let distance = 2.0 * SEGMENT * (0.2 + 0.78 * next());
        let target = hip + direction * distance;
        let mut pose = bent(&locomotion, &leg);
        solve_leg(
            &mut pose,
            locomotion.parents(),
            &leg,
            target,
            Quat::IDENTITY,
        );
        let reached = pose.model_position(leg.foot() as usize);
        assert!(
            reached.distance(target) < REACH_TOLERANCE,
            "missed {target} by {}",
            reached.distance(target)
        );
        assert!(
            pose.model_rotation(leg.foot() as usize)
                .angle_between(Quat::IDENTITY)
                < 1e-3
        );
    }
}

#[test]
fn a_three_segment_hind_leg_reaches_its_target_with_its_hock_angle_kept() {
    // A rig whose hind leg has an upper, a lower and a cannon below its hock.
    let rest = [
        (None, Vec3::ZERO, "root"),
        (Some(0), Vec3::new(0.0, 0.9, 0.0), "body"),
        (Some(1), Vec3::new(-0.4, -0.1, 0.15), "hind/upper"),
        (Some(2), Vec3::new(0.0, -0.3, 0.0), "hind/lower"),
        (Some(3), Vec3::new(0.0, -0.3, 0.0), "hind/hock"),
        (Some(4), Vec3::new(0.0, -0.2, 0.0), "hind/foot"),
    ];
    let joints = rig::joints_of(&rest);
    let parents: Vec<Option<usize>> = rest.iter().map(|r| r.0).collect();
    let leg = Leg {
        name: pack_name("hind").expect("name"),
        joints: [2, 3, 4, 5],
        segments: 3,
    };
    let hock = Quat::from_rotation_z(-0.7);
    for target in [
        // Within the leg's reach of about 0.77 from its hip at (-0.4, 0.8, 0.15).
        Vec3::new(-0.3, 0.15, 0.15),
        Vec3::new(-0.5, 0.15, 0.2),
        Vec3::new(-0.4, 0.25, 0.05),
        Vec3::new(-0.2, 0.2, 0.25),
    ] {
        let mut pose = Pose::default();
        for (j, transform) in joints.iter().enumerate() {
            let JointTransform { translation, .. } = transform.rest;
            pose.translations.push(Vec3::from(translation));
            pose.rotations.push(match j {
                2 => Quat::from_rotation_z(0.5),
                3 => Quat::from_rotation_z(-0.5),
                4 => hock,
                _ => Quat::IDENTITY,
            });
            pose.scales.push(Vec3::ONE);
            pose.model.push(Mat4::IDENTITY);
        }
        pose.globals(&parents);
        solve_leg(&mut pose, &parents, &leg, target, Quat::IDENTITY);
        let reached = pose.model_position(5);
        assert!(
            reached.distance(target) < REACH_TOLERANCE,
            "missed {target} by {}",
            reached.distance(target)
        );
        assert!(
            pose.rotations[4].angle_between(hock) < 1e-5,
            "the hock angle is kept"
        );
    }
}

#[test]
fn a_lock_whose_leg_would_overreach_releases_and_the_leg_stops_short_of_straight() {
    let locomotion = rig::locomotion();
    let leg = locomotion.set().legs()[2];
    let mut pose = bent(&locomotion, &leg);
    let hip = pose.model_position(leg.chain()[0] as usize);
    let far = hip + Vec3::new(0.3, -1.0, 0.2).normalize() * 3.0;
    solve_leg(&mut pose, locomotion.parents(), &leg, far, Quat::IDENTITY);
    assert!(pose.model.iter().all(Mat4::is_finite));
    let length = pose.model_position(leg.foot() as usize).distance(hip);
    assert!(
        length <= 2.0 * SEGMENT * STRAIGHT_SHARE + 1e-4,
        "leg reaches {length}"
    );
    assert!(length > 2.0 * SEGMENT * 0.99, "leg points at the target");

    // In a run: walking, then the world carries the body a long way in one tick.
    let mut at = Published::new(Vec3::ZERO, 0.0);
    let mut body = thrum_animation::Body::new(&locomotion, 1, Mat4::IDENTITY, DT, 0, at);
    for _ in 0..90 {
        at.position.x += 0.45 * DT;
        body.advance(&locomotion, at);
    }
    let held: Vec<usize> = (0..4).filter(|&l| body.held(l).is_some()).collect();
    assert_ne!(held, Vec::<usize>::new(), "some foot is held");
    at.position.x += 0.9;
    body.advance(&locomotion, at);
    for &l in &held {
        if let Some((position, _)) = body.held(l) {
            // Only a foot whose new contact began this tick may be held after the jump.
            assert!(position.x > 0.8, "leg {l} kept a lock its leg cannot reach");
        }
    }
    let mut shown = Pose::default();
    for alpha in [0.0, 0.5, 1.0] {
        body.pose(&locomotion, alpha, &mut shown);
        assert!(shown.model.iter().all(Mat4::is_finite));
        for l in locomotion.set().legs() {
            let top = shown.model_position(l.chain()[0] as usize);
            let reach = shown.model_position(l.foot() as usize).distance(top);
            assert!(
                reach <= 2.0 * SEGMENT * STRAIGHT_SHARE + 1e-3,
                "a leg overreached: {reach}"
            );
        }
    }
}

#[test]
fn with_the_bend_and_lean_of_a_turn_every_planted_foot_stays_at_the_floors_height() {
    // A fast arc leans hard and bends to its limits.
    let route = Route::new(
        hold(0.5, 0.0, 0.0)
            .chain(ramp(1.5, (0.0, 0.0), (1.4, 0.0)))
            .chain(hold(3.0, 1.4, 1.2)),
    );
    let mut animator = rig::animator(&route, 17);
    let mut pose = Pose::default();
    let mut leaned = 0;
    for tick in 150..route.ticks() - 1 {
        let body = animator.at(tick);
        let held: Vec<(usize, Vec3)> = (0..4)
            .filter_map(|l| body.held(l).map(|(p, _)| (l, p)))
            .collect();
        let (at, _) = animator.sample(tick, 0.5, &mut pose);
        let root_roll = pose.rotations[0].to_euler(glam::EulerRot::XYZ).0.abs();
        leaned += usize::from(root_roll > 0.05);
        for (l, landed) in held {
            let y = rig::world(at, &pose, foot(l)).y;
            assert!(
                (y - landed.y).abs() < HOLD_TOLERANCE,
                "leg {l} at {y}, floor contact {}",
                landed.y
            );
            assert!(
                (landed.y - rig::SOLE).abs() < 0.01,
                "the foot landed on the floor"
            );
        }
    }
    assert!(leaned > 100, "the arc leans the body: {leaned}");
}

#[test]
fn on_a_straight_run_at_steady_speed_the_layer_only_removes_the_clips_own_slip() {
    for speed in [0.45, 1.4] {
        let route = Route::new(hold(0.5, speed, 0.0).chain(hold(3.0, speed, 0.0)));
        let mut animator = rig::animator(&route, 19);
        let locomotion = rig::locomotion();
        let (mut given, mut solved) = (Pose::default(), Pose::default());
        let mut largest_slip: f32 = 0.0;
        for tick in 120..route.ticks() - 1 {
            for alpha in [0.0, 0.5] {
                let (at, _) = animator.sample(tick, alpha, &mut solved);
                let body = animator.at(tick + 1);
                body.locomotion_pose(&locomotion, alpha, &mut given);
                // Joints outside the legs are untouched.
                for j in 0..4 {
                    let moved = given.model_position(j).distance(solved.model_position(j));
                    assert!(
                        moved < 1e-5,
                        "{speed} m/s tick {tick}: joint {j} moved {moved}"
                    );
                }
                // A held foot moves only by the slide the clip alone would show from where it
                // landed.
                for l in 0..4 {
                    let Some((held, _)) = body.held_before(l) else {
                        continue;
                    };
                    let slip = rig::world(at, &given, foot(l)).distance(held);
                    let moved = given
                        .model_position(foot(l))
                        .distance(solved.model_position(foot(l)));
                    assert!(
                        (moved - slip).abs() < 1e-4,
                        "{speed} m/s tick {tick}: foot {l} moved {moved} for a slip of {slip}"
                    );
                    largest_slip = largest_slip.max(slip);
                }
            }
        }
        assert!(
            largest_slip < STRAIGHT_TOLERANCE,
            "{speed} m/s: the clip slips {largest_slip}"
        );
    }
}

#[test]
fn the_entitys_committed_transform_is_the_same_after_the_layer() {
    let route = Route::new(
        hold(0.5, 0.0, 0.0)
            .chain(ramp(1.0, (0.0, 0.0), (1.2, 0.6)))
            .chain(hold(1.0, 0.0, -FRAC_PI_2)),
    );
    let mut animator = rig::animator(&route, 23);
    let source = route.source();
    let mut pose = Pose::default();
    for tick in 0..route.ticks() - 1 {
        for alpha in [0.0, 0.4, 1.0] {
            let (shown, _) = animator.sample(tick, alpha, &mut pose);
            let body = animator.at(tick + 1);
            assert_eq!(
                body.committed(),
                source(tick + 1),
                "the published transform is untouched"
            );
            let (a, b) = (source(tick), source(tick + 1));
            assert!(shown.position.distance(a.position.lerp(b.position, alpha)) < 1e-6);
            // The root joint never travels: the pose is drawn on the committed transform.
            let root = pose.model_position(0);
            assert!(
                root.x.abs() < 1e-6 && root.z.abs() < 1e-6,
                "root moved {root}"
            );
        }
    }
}

/// A foot this close to the floor reads as on it, held or not, in metres.
const NEAR_FLOOR: f32 = 0.01;
/// The furthest a foot that reads as on the floor may move over it as it lands or lifts, in metres:
/// a little more than this rig's own clips move one.
const NEAR_FLOOR_SLIDE: f32 = 0.035;

/// The furthest any foot moves over the floor in one stretch of drawn frames near it.
fn largest_slide_near_the_floor(route: &Route, entity: u64) -> (f32, String) {
    let mut animator = rig::animator(route, entity);
    let mut pose = Pose::default();
    let mut start: [Option<Vec3>; 4] = [None; 4];
    let mut was = [false; 4];
    let mut worst = (0.0, String::new());
    for tick in 1..route.ticks() - 1 {
        let body = animator.at(tick);
        let playing = body.playing();
        let held = [0, 1, 2, 3].map(|leg| body.held(leg).is_some());
        let (at, _) = animator.sample(tick, 0.0, &mut pose);
        for leg in 0..4 {
            let shown = rig::world(at, &pose, foot(leg)) - Vec3::Y * rig::SOLE;
            if shown.y > NEAR_FLOOR {
                start[leg] = None;
                continue;
            }
            // Each foot comes down on its hold and lifts off it: two stretches, measured apart.
            if held[leg] != was[leg] {
                start[leg] = Some(shown);
            }
            was[leg] = held[leg];
            let first = *start[leg].get_or_insert(shown);
            let slide = (shown - first).with_y(0.0).length();
            if slide > worst.0 {
                worst = (
                    slide,
                    format!(
                        "entity {entity} tick {tick}: leg {leg} of loop {playing}, held {}",
                        held[leg]
                    ),
                );
            }
        }
    }
    worst
}

#[test]
fn no_foot_near_the_floor_slides_through_any_change_of_gait_held_or_not() {
    // Set off, walk to trot, back to a walk, and stop; many entities, so each change catches the
    // feet all round their cycles, some of them just landed.
    let route = Route::new(
        hold(0.5, 0.0, 0.0)
            .chain(ramp(1.0, (0.0, 0.0), (0.6, 0.0)))
            .chain(hold(1.0, 0.6, 0.0))
            .chain(ramp(0.8, (0.6, 0.0), (1.4, 0.0)))
            .chain(hold(1.0, 1.4, 0.0))
            .chain(ramp(0.8, (1.4, 0.0), (0.6, 0.0)))
            .chain(hold(1.0, 0.6, 0.0))
            .chain(ramp(0.8, (0.6, 0.0), (0.0, 0.0)))
            .chain(hold(1.0, 0.0, 0.0)),
    );
    for entity in 1..=48 {
        let (slide, at) = largest_slide_near_the_floor(&route, entity);
        assert!(slide < NEAR_FLOOR_SLIDE, "{at}: a foot slides {slide} m");
    }
}

#[test]
fn a_foot_steps_under_a_body_that_turns_too_slowly_for_its_gait_to_step() {
    // Slower than a turn on the spot starts its own loop, so only the layer can move the feet.
    let route = Route::new(
        hold(0.5, 0.0, 0.0)
            .chain(hold(16.0, 0.0, 0.1))
            .chain(hold(0.5, 0.0, 0.0)),
    );
    let mut animator = rig::animator(&route, 1);
    let mut pose = Pose::default();
    let aside = |at: Published, pose: &Pose, leg: usize| {
        let shown = rig::world(at, pose, foot(leg));
        (at.rotation().inverse() * (shown - at.position)).z
    };
    let (mut stood, mut worst) = ([0.0; 4], 0.0_f32);
    for tick in 1..route.ticks() - 1 {
        let (at, _) = animator.sample(tick, 0.0, &mut pose);
        for (leg, stood) in stood.iter_mut().enumerate() {
            if tick == 20 {
                *stood = aside(at, &pose, leg);
            } else if tick > 20 {
                worst = worst.max((aside(at, &pose, leg) - *stood).abs());
            }
        }
    }
    // It steps at 0.15 of the leg's length, 12 cm for this rig; held, it would be left 50 cm.
    assert!(
        worst < 0.15 * 2.0 * SEGMENT + 0.01,
        "a foot was left {worst} m to one side"
    );
}
