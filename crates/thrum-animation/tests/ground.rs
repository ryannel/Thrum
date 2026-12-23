//! ANIMATION WP2.3: planted feet meet the ground a height and normal query gives, the hips lower
//! to keep them in reach, and a four-footed body pitches and rolls to the ground's plane.
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use thrum_animation::{
    Animator, FOOT_TILT_LIMIT, Ground, GroundHit, MAX_DROP_SHARE, Pose, Published, ROLL_SHARE,
    STRAIGHT_SHARE,
};

use crate::rig::{self, DT, Route, SEGMENT, foot, hold, ramp};

/// On flat ground at the clips' own height the layer moves no entry of a joint's model matrix
/// further than this: two millimetres, or two milliradians of a unit column. A foot lands within
/// rounding of where it would on no ground, under a thousandth of a millimetre, and the knee of a
/// leg at full reach turns that into a millimetre.
const FLAT_TOLERANCE: f32 = 2e-3;
/// A held foot lands this close above the ground under it: the clips find contact within 5 mm
/// of a foot's lowest height.
const SOLE_TOLERANCE: f32 = 6e-3;
/// A drawn sole goes no further into the ground than this, in metres: a hoof lifting from the foot
/// of a riser may graze its face by this much, as may a tilted sole on a slope.
const SWING_DEPTH: f32 = 0.01;
/// A held sole goes no further into the ground than this, in metres: rounding on a plane, and on
/// ground steeper than the foot tilts, the sole's downhill edge.
const SOLE_DEPTH: f32 = 2e-3;
/// A held foot is drawn within this distance of where it landed, in metres.
const HOLD_TOLERANCE: f32 = 1e-3;
/// A planted foot's up axis is within this angle of the ground's limited normal, in radians.
const TILT_TOLERANCE: f32 = 0.03;
/// The body's pitch settles within this angle of the slope, in radians.
const PITCH_TOLERANCE: f32 = 0.03;
/// From one tick to the next a drawn foot moves at most this much more or less than it does on
/// the same route over flat ground, in metres. A snap at a step's edge is the step's height.
const FOOT_JUMP: f32 = 0.035;
/// A step taller than a swinging foot is lifted, and within the kinematic move's step height.
const STEP: f32 = 0.12;

/// Ground as a function of world `(x, z)`: its height and its unit normal.
#[derive(Clone, Copy)]
pub(crate) enum Terrain {
    /// Level at this height.
    Flat(f32),
    /// Rising along +x at this angle, in radians.
    Slope(f32),
    /// Rising along -z (the body's left when it faces +x) at this angle.
    Across(f32),
    /// Level, then this much higher from x = 0.
    Step(f32),
    /// Level, then falling along +x at this angle from x = 0: a bank's lip and face.
    Bank(f32),
    /// Level, with ground this much lower under x < -0.2, z > 0: under the left fore foot of a
    /// body standing at the origin facing -x.
    Hole(f32),
}

impl Terrain {
    /// How far `point` is inside the ground: the shortest way out, which past a step's riser
    /// may be sideways through the riser's face rather than up.
    pub(crate) fn depth(self, point: Vec3) -> f32 {
        let up = self.at(point.x, point.z).height - point.y;
        match self {
            Self::Step(h) if up > 0.0 && (h > 0.0) == (point.x >= 0.0) => up.min(point.x.abs()),
            _ => up,
        }
    }

    pub(crate) fn at(self, x: f32, z: f32) -> GroundHit {
        let level = |height| GroundHit {
            height,
            normal: Vec3::Y,
        };
        let sloped = |height, d: Vec3| GroundHit {
            height,
            normal: d.normalize(),
        };
        match self {
            Self::Flat(h) => level(h),
            Self::Slope(a) => sloped(x * a.tan(), Vec3::new(-a.sin(), a.cos(), 0.0)),
            Self::Across(a) => sloped(-z * a.tan(), Vec3::new(0.0, a.cos(), a.sin())),
            Self::Step(h) => level(if x >= 0.0 { h } else { 0.0 }),
            Self::Bank(a) => {
                if x <= 0.0 {
                    level(0.0)
                } else {
                    sloped(-x * a.tan(), Vec3::new(a.sin(), a.cos(), 0.0))
                }
            }
            Self::Hole(depth) => level(if x < -0.2 && z > 0.0 { -depth } else { 0.0 }),
        }
    }
}

impl Ground for Terrain {
    fn probe(&self, x: f32, z: f32, top: f32) -> Option<GroundHit> {
        Some(self.at(x, z)).filter(|hit| hit.height <= top)
    }
}

/// `route` moved onto `terrain`: each committed position stands on the ground under it, as a
/// kinematic move that follows the ground commits it.
pub(crate) fn on(route: &Route, terrain: Terrain) -> Route {
    Route {
        at: route
            .at
            .iter()
            .map(|p| {
                let mut q = *p;
                q.position.y = terrain.at(p.position.x, p.position.z).height;
                q
            })
            .collect(),
    }
}

fn grounded(
    route: &Route,
    terrain: Terrain,
    entity: u64,
) -> Animator<impl Fn(u64) -> Published + use<>> {
    rig::animator(route, entity).on_ground(Arc::new(terrain))
}

/// A walk from standing at `start` facing +x, a quickening, a slowing and a stop.
fn walk_from(start: f32) -> Route {
    let mut route = Route::new(
        hold(0.5, 0.0, 0.0)
            .chain(ramp(1.0, (0.0, 0.0), (0.5, 0.0)))
            .chain(hold(3.0, 0.5, 0.0))
            .chain(ramp(1.0, (0.5, 0.0), (0.0, 0.0)))
            .chain(hold(1.0, 0.0, 0.0)),
    );
    for p in &mut route.at {
        p.position.x += start;
    }
    route
}

pub(crate) fn up_of(rotation: Quat) -> Vec3 {
    rotation * Vec3::Y
}

#[test]
fn on_flat_ground_where_the_move_stands_the_body_the_layer_returns_the_pose_it_was_given() {
    let route = Route::new(
        hold(0.5, 0.0, 0.0)
            .chain(ramp(1.0, (0.0, 0.0), (0.45, 0.0)))
            .chain(ramp(1.5, (0.45, 0.0), (1.4, 0.0)))
            .chain(ramp(1.0, (1.4, 0.0), (0.5, 0.0)))
            .chain(hold(1.5, 0.5, 0.7))
            .chain(ramp(1.0, (0.5, 0.0), (0.0, 0.0)))
            .chain(hold(1.5, 0.0, 0.8))
            .chain(hold(1.0, 0.0, -0.8)),
    );
    let mut plain = rig::animator(&route, 21);
    // The ground a committed move stands the body on: at its origin, the floor its clips stand
    // their soles on, with each foot joint `SOLE` above it.
    assert!((rig::locomotion().grounds()[0] - rig::SOLE).abs() < 1e-3);
    let mut layered = grounded(&route, Terrain::Flat(0.0), 21);
    let (mut a, mut b) = (Pose::default(), Pose::default());
    let mut worst: f32 = 0.0;
    for tick in 0..route.ticks() - 1 {
        for alpha in [0.0, 0.5] {
            plain.sample(tick, alpha, &mut a);
            let (_, report) = layered.sample(tick, alpha, &mut b);
            assert!(report.ground_queries > 0 || alpha > 0.0 || tick == 0);
            for (x, y) in a.model.iter().zip(&b.model) {
                worst = worst.max(
                    (*x - *y)
                        .abs()
                        .to_cols_array()
                        .into_iter()
                        .fold(0.0, f32::max),
                );
            }
        }
    }
    assert!(worst < FLAT_TOLERANCE, "the layer moved a joint by {worst}");
}

/// Walk `route` over `terrain` and check every planted foot at every tick and several fractions:
/// it sits on the ground under it, turned to the ground's limited normal, and is drawn where it
/// landed. Returns how many held-foot samples were checked.
fn planted_feet_meet(name: &str, route: &Route, terrain: Terrain) -> usize {
    let mut animator = grounded(route, terrain, 7);
    let mut pose = Pose::default();
    let mut checked = 0;
    for tick in 1..route.ticks() - 1 {
        let body = animator.at(tick);
        let held: Vec<Option<(Vec3, Quat)>> = (0..4).map(|leg| body.held(leg)).collect();
        for (leg, h) in held.iter().enumerate() {
            let Some((position, rotation)) = *h else {
                continue;
            };
            // The sole, `SOLE` under the foot joint along the foot's up, meets the ground: not
            // the joint, which would bury a hoof by its own height.
            let sole = position - up_of(rotation) * rig::SOLE;
            let under = terrain.at(sole.x, sole.z);
            let above = sole.y - under.height;
            assert!(
                (-SOLE_DEPTH..SOLE_TOLERANCE).contains(&above),
                "{name}, tick {tick}: leg {leg}'s sole held {above} m above the ground"
            );
            let normal = limited(under.normal);
            let off = up_of(rotation).angle_between(normal);
            assert!(
                off < TILT_TOLERANCE,
                "{name}, tick {tick}: leg {leg} is {off} rad off the ground"
            );
        }
        for alpha in [0.0, 0.4, 0.8] {
            let (at, _) = animator.sample(tick, alpha, &mut pose);
            assert!(pose.model.iter().all(Mat4::is_finite));
            // No drawn sole, planted or swinging, goes into the ground: not past a riser's edge,
            // and not by a hoof's height on any ground.
            for leg in 0..4 {
                let sole = rig::world(at, &pose, foot(leg)) - Vec3::Y * rig::SOLE;
                let depth = terrain.depth(sole);
                assert!(
                    depth < SWING_DEPTH,
                    "{name}, tick {tick} alpha {alpha}: leg {leg}'s sole {depth} m into the ground"
                );
            }
            for (leg, h) in held.iter().enumerate() {
                let Some((position, _)) = *h else { continue };
                let shown = rig::world(at, &pose, foot(leg));
                let error = shown.distance(position);
                assert!(
                    error < HOLD_TOLERANCE,
                    "{name}, tick {tick} alpha {alpha}: leg {leg} moved {error} m from where it landed"
                );
                checked += 1;
            }
        }
    }
    checked
}

pub(crate) fn limited(normal: Vec3) -> Vec3 {
    let angle = normal.angle_between(Vec3::Y);
    if angle <= FOOT_TILT_LIMIT {
        normal
    } else {
        Quat::from_rotation_arc(Vec3::Y, normal)
            .slerp(Quat::IDENTITY, 1.0 - FOOT_TILT_LIMIT / angle)
            * Vec3::Y
    }
}

#[test]
fn on_a_slope_a_side_slope_a_step_and_a_bank_edge_each_planted_foot_sits_on_the_ground() {
    for (name, route, terrain) in [
        ("slope up", walk_from(-1.0), Terrain::Slope(0.3)),
        ("slope down", walk_from(-1.0), Terrain::Slope(-0.3)),
        ("side slope", walk_from(-1.0), Terrain::Across(0.3)),
        (
            "steep slope past the foot's limit",
            walk_from(-1.0),
            Terrain::Slope(0.7),
        ),
        ("step up", walk_from(-1.2), Terrain::Step(STEP)),
        ("step down", walk_from(-1.2), Terrain::Step(-STEP)),
        ("bank edge", walk_from(-1.2), Terrain::Bank(0.5)),
    ] {
        let route = on(&route, terrain);
        let checked = planted_feet_meet(name, &route, terrain);
        assert!(checked > 400, "{name}: only {checked} held-foot samples");
    }
}

/// The centre of the legs' top joints in world space, which the body's pitch and roll turn
/// about, and the body's pitch (nose up positive) and roll (left side up positive), at `tick`.
fn body_at(animator: &mut Animator<impl Fn(u64) -> Published>, tick: u64) -> (Vec3, f32, f32) {
    let mut pose = Pose::default();
    let (at, _) = animator.sample(tick, 0.0, &mut pose);
    let world = at.world(Mat4::IDENTITY);
    let rotation = pose.model_rotation(0);
    let forward = rotation * Vec3::X;
    let left = rotation * Vec3::NEG_Z;
    let tops = [4, 7, 10, 13]
        .map(|j| world.transform_point3(pose.model_position(j)))
        .into_iter()
        .sum::<Vec3>()
        / 4.0;
    (tops, forward.y.asin(), left.y.asin())
}

#[test]
fn a_four_footed_body_pitches_on_a_slope_taken_head_on_and_rolls_on_one_taken_across() {
    let standing = Route::new(hold(2.0, 0.0, 0.0));
    for (terrain, pitch, roll) in [
        (Terrain::Slope(0.25), 0.25, 0.0),
        (Terrain::Slope(-0.25), -0.25, 0.0),
        (Terrain::Across(0.2), 0.0, ROLL_SHARE * 0.2),
        (Terrain::Across(-0.2), 0.0, -ROLL_SHARE * 0.2),
        (Terrain::Flat(0.0), 0.0, 0.0),
    ] {
        let route = on(&standing, terrain);
        let mut animator = grounded(&route, terrain, 3);
        let (_, got_pitch, got_roll) = body_at(&mut animator, route.ticks() - 2);
        assert!(
            (got_pitch - pitch).abs() < PITCH_TOLERANCE,
            "pitch {got_pitch} on a ground of pitch {pitch}"
        );
        assert!(
            (got_roll - roll).abs() < PITCH_TOLERANCE,
            "roll {got_roll} on a ground of roll {roll}"
        );
    }
}

#[test]
fn a_target_beyond_reach_lowers_the_hips_and_past_their_limit_the_foot_lets_go() {
    // Standing at the origin facing -x puts the left fore foot over the hole.
    let standing = Route {
        at: vec![Published::new(Vec3::ZERO, std::f32::consts::PI); 120],
    };
    let (level_body, _, _) = body_at(&mut grounded(&standing, Terrain::Flat(0.0), 4), 100);
    let reach = 2.0 * SEGMENT;
    // Lower than the leg reaches: the hips come down and the foot reaches the ground.
    let hole = Terrain::Hole(0.3);
    let mut animator = grounded(&standing, hole, 4);
    let (lowered, _, _) = body_at(&mut animator, 100);
    assert!(
        lowered.y < level_body.y - 0.02,
        "the hips stayed at {} beside {}",
        lowered.y,
        level_body.y
    );
    assert!(level_body.y - lowered.y <= MAX_DROP_SHARE * reach + 1e-4);
    let body = animator.at(100);
    let (held, _) = body.held(0).expect("the foot over the hole is held");
    let sole = held.y - rig::SOLE;
    assert!((sole + 0.3).abs() < SOLE_TOLERANCE, "sole held at {sole}");
    // Far lower: the hips stop at their limit, the leg stops short of straight and lets go.
    let pit = Terrain::Hole(1.5);
    let mut animator = grounded(&standing, pit, 4);
    let mut pose = Pose::default();
    for tick in 1..110 {
        let (at, _) = animator.sample(tick, 0.5, &mut pose);
        assert!(pose.model.iter().all(Mat4::is_finite), "tick {tick}");
        let top = rig::world(at, &pose, 4);
        let shown = rig::world(at, &pose, foot(0));
        assert!(
            top.distance(shown) <= reach * STRAIGHT_SHARE + 1e-4,
            "tick {tick}: the leg is straighter than it may be"
        );
    }
    let (deepest, _, _) = body_at(&mut animator, 100);
    assert!(level_body.y - deepest.y <= MAX_DROP_SHARE * reach + 1e-4);
    assert!(
        animator.at(100).held(0).is_none(),
        "a foot out of reach is not held"
    );
}

#[test]
fn the_entitys_committed_transform_is_the_same_after_the_layer() {
    let terrain = Terrain::Step(STEP);
    let route = on(&walk_from(-1.2), terrain);
    let mut animator = grounded(&route, terrain, 9);
    let mut pose = Pose::default();
    for tick in 0..route.ticks() - 1 {
        for alpha in [0.0, 0.5] {
            let (at, _) = animator.sample(tick, alpha, &mut pose);
            let index = usize::try_from(tick).expect("a short route");
            let (a, b) = (route.at[index], route.at[index + 1]);
            assert_eq!(at.position, a.position.lerp(b.position, alpha));
            assert_eq!(animator.at(tick + 1).committed(), b);
        }
    }
}

#[test]
fn at_a_steps_edge_each_foots_correction_is_continuous_from_one_tick_to_the_next() {
    fn feet(animator: &mut Animator<impl Fn(u64) -> Published>, tick: u64) -> [Vec3; 4] {
        let mut pose = Pose::default();
        let (at, _) = animator.sample(tick, 0.0, &mut pose);
        std::array::from_fn(|leg| rig::world(at, &pose, foot(leg)))
    }
    for terrain in [
        Terrain::Step(STEP),
        Terrain::Step(-STEP),
        Terrain::Bank(0.5),
    ] {
        let planar = walk_from(-1.2);
        let route = on(&planar, terrain);
        let mut animator = grounded(&route, terrain, 11);
        let mut level = grounded(&planar, Terrain::Flat(0.0), 11);
        let mut worst = (0.0_f32, 0, 0);
        let (mut last, mut last_level) = (feet(&mut animator, 1), feet(&mut level, 1));
        for tick in 2..route.ticks() - 1 {
            let (now, now_level) = (feet(&mut animator, tick), feet(&mut level, tick));
            for leg in 0..4 {
                let change = (now[leg] - last[leg]) - (now_level[leg] - last_level[leg]);
                if change.length() > worst.0 {
                    worst = (change.length(), tick, leg);
                }
            }
            (last, last_level) = (now, now_level);
        }
        assert!(
            worst.0 < FOOT_JUMP,
            "leg {} jumped {} m against flat ground at tick {}",
            worst.2,
            worst.0,
            worst.1
        );
    }
}

#[test]
fn a_held_pause_on_the_ground_returns_the_same_pose() {
    let terrain = Terrain::Slope(0.25);
    let route = on(&walk_from(-1.0), terrain);
    let mut paused = grounded(&route, terrain, 6);
    let (mut a, mut b) = (Pose::default(), Pose::default());
    let (at, _) = paused.sample(150, 0.4, &mut a);
    for _ in 0..30 {
        let (again, _) = paused.sample(150, 0.4, &mut b);
        assert_eq!(again, at);
        assert_eq!(a.model, b.model, "a held pause holds the pose");
    }
}

#[test]
fn the_same_motion_and_ground_give_the_same_pose_at_another_draw_cadence() {
    let terrain = Terrain::Step(STEP);
    let route = on(&walk_from(-1.2), terrain);
    let seconds = route.ticks() as f64 * f64::from(DT) - 0.1;
    let run = |hz: f64| {
        let mut animator = grounded(&route, terrain, 12);
        let mut pose = Pose::default();
        let mut out = std::collections::BTreeMap::new();
        let mut t = 0.0;
        let mut probe = 0;
        while t < seconds {
            let ticks = t / f64::from(DT);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "small"
            )]
            let tick = ticks.floor() as u64;
            #[expect(clippy::cast_possible_truncation, reason = "a fraction")]
            animator.sample(tick, (ticks - ticks.floor()) as f32, &mut pose);
            while probe <= tick {
                for alpha in [0.0_f32, 0.5, 0.9] {
                    animator.sample(probe, alpha, &mut pose);
                    out.insert((probe, alpha.to_bits()), pose.model.clone());
                }
                probe += 5;
            }
            t += 1.0 / hz;
        }
        out
    };
    let fast = run(60.0);
    let slow = run(23.0);
    let mut shared = 0;
    for (key, model) in &fast {
        if let Some(other) = slow.get(key) {
            assert_eq!(
                other,
                model,
                "tick {} fraction {}",
                key.0,
                f32::from_bits(key.1)
            );
            shared += 1;
        }
    }
    assert!(shared > 100, "only {shared} shared samples");
}
