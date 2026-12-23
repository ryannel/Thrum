//! ANIMATION WP13.2: the cooked 20-joint human rig posed by `thrum-animation` holds each planted
//! foot through a committed two-step walk, turns its head via the look chain to a target 30
//! degrees to one side within limits, and transitions from the chair-rise activity into the
//! standing idle with no joint jumping.
#![expect(
    clippy::cast_precision_loss,
    reason = "small tick counts converted to seconds"
)]
use std::f32::consts::FRAC_PI_6;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use glam::{Mat4, Vec3};
use thrum_animation::{Body, Label, Locomotion, Pose, Published};
use thrum_asset::animation::{LocomotionSet, Skeleton};
use thrum_asset::{AssetStore, Profile};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

const DT: f32 = 1.0 / 60.0;

fn clearing(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/clearing")
        .join(relative)
}

fn cook_human_rig() -> (Arc<Skeleton>, Locomotion) {
    cook_rig("human")
}

pub(crate) fn cook_rig(name: &str) -> (Arc<Skeleton>, Locomotion) {
    let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let root =
        std::env::temp_dir().join(format!("thrum-anim-native-rig-{}-{id}", std::process::id()));
    drop(fs::remove_dir_all(&root));
    let source = root.join("src");
    let store_dir = root.join("store");
    fs::create_dir_all(&source).expect("create source dir");
    for extension in ["thanim", "thloco"] {
        let file = format!("{name}.{extension}");
        fs::copy(clearing(&format!("assets/{file}")), source.join(file)).expect("copy rig");
    }

    let mut cooker = Cooker::open(CookConfig {
        source,
        store: store_dir.clone(),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("open cooker");
    let report = cooker.cook_all().expect("cook clearing rig");
    assert!(report.failed.is_empty(), "cook failed: {:?}", report.failed);

    let store = AssetStore::new(&store_dir);
    let head = store.read_head().expect("head").expect("published head");
    let manifest = store.load_manifest(&head).expect("manifest");
    let skel_entry = manifest
        .resolve(&format!("{name}/skeleton"), &[Profile::Portable])
        .expect("rig skeleton");
    let skeleton = Arc::new(
        Skeleton::open(store.map(&skel_entry.product).expect("map skeleton")).expect("skeleton"),
    );
    let loco_entry = manifest
        .resolve(&format!("{name}/locomotion"), &[Profile::Portable])
        .expect("rig locomotion");
    let set = Arc::new(
        LocomotionSet::open(store.map(&loco_entry.product).expect("map locomotion"))
            .expect("locomotion set"),
    );
    let locomotion = Locomotion::new(set, &skeleton).expect("admit clearing locomotion");
    drop(fs::remove_dir_all(&root));
    (skeleton, locomotion)
}

#[test]
fn planted_feet_hold_world_position_through_two_steps() {
    let (_skeleton, locomotion) = cook_human_rig();
    let set = locomotion.set();
    let walk_loop = set
        .loops()
        .iter()
        .position(|l| l.name() == "walk")
        .expect("walk loop");
    let stride = set.loops()[walk_loop].cover;
    let speed = stride / set.loops()[walk_loop].duration;
    let legs = set.legs();
    assert_eq!(legs.len(), 2, "human rig has left and right legs");

    // Walk at nominal speed for 2.5 seconds (2.5 full cycles = 5 steps), checking planted feet
    // across a full two-step window once the start transition has settled.
    let mut body = Body::new(
        &locomotion,
        42,
        Mat4::IDENTITY,
        DT,
        0,
        Published::new(Vec3::ZERO, 0.0),
    );
    let mut pose = Pose::default();
    let mut anchors: [Option<Vec3>; 2] = [None, None];
    let mut held_ticks = [0_usize; 2];
    let mut max_drift = 0.0_f32;

    for tick in 1..=240 {
        let pos = Vec3::new(speed * (tick as f32) * DT, 0.0, 0.0);
        let published = Published::new(pos, 0.0);
        body.advance(&locomotion, published);
        let _report = body.pose(&locomotion, 1.0, &mut pose);
        pose.globals(locomotion.parents());

        // Check across two+ full steps after the initial idle -> walk transition has settled.
        if tick < 45 {
            continue;
        }
        let world = body.presented(1.0).world(Mat4::IDENTITY);
        let phase = body.phase();
        for (foot_idx, leg) in legs.iter().enumerate() {
            let contact = set.contact(walk_loop, foot_idx);
            let in_contact = contact.down(phase);
            let foot_world = world.transform_point3(pose.model_position(leg.foot() as usize));
            if in_contact {
                if let Some(anchor) = anchors[foot_idx] {
                    let drift = foot_world.distance(anchor);
                    max_drift = max_drift.max(drift);
                    assert!(
                        drift < 0.005,
                        "tick {tick} foot {} drifted {drift:.6} m from planted anchor (>= 5 mm)",
                        leg.name()
                    );
                    held_ticks[foot_idx] += 1;
                } else {
                    anchors[foot_idx] = Some(foot_world);
                }
            } else {
                anchors[foot_idx] = None;
            }
        }
    }

    assert!(
        held_ticks[0] >= 30 && held_ticks[1] >= 30,
        "expected both feet to hold planted across two steps, got {held_ticks:?} (max_drift={max_drift:.6} m)"
    );

    // Starting from standing idle with the clearing's entity (558), the first step lifts the
    // right foot cleanly off the floor (>= 60 mm) while the left foot holds planted.
    let mut start_body = Body::new(
        &locomotion,
        558,
        Mat4::IDENTITY,
        DT,
        0,
        Published::new(Vec3::ZERO, 0.0),
    );
    let mut max_right_lift = 0.0_f32;
    let mut left_anchor: Option<Vec3> = None;
    for tick in 1..=50 {
        let pos = Vec3::new(speed * (tick as f32) * DT, 0.0, 0.0);
        start_body.advance(&locomotion, Published::new(pos, 0.0));
        start_body.pose(&locomotion, 1.0, &mut pose);
        pose.globals(locomotion.parents());
        let world = start_body.presented(1.0).world(Mat4::IDENTITY);
        let lf = world.transform_point3(pose.model_position(legs[0].foot() as usize));
        let rf = world.transform_point3(pose.model_position(legs[1].foot() as usize));
        max_right_lift = max_right_lift.max(rf.y - 0.05);
        if let Some(anchor) = left_anchor {
            assert!(
                lf.distance(anchor) < 0.005,
                "tick {tick} left foot drifted {:.6} m during first step",
                lf.distance(anchor)
            );
        } else {
            left_anchor = Some(lf);
        }
    }
    assert!(
        max_right_lift >= 0.06,
        "first step right foot only lifted {:.1} mm (< 60 mm)",
        max_right_lift * 1000.0
    );
}

#[test]
fn look_chain_turns_head_to_target_30_degrees_to_one_side() {
    let (_skeleton, locomotion) = cook_human_rig();
    let look_chain = locomotion.set().look();
    assert_eq!(look_chain.len(), 2, "neck and head look chain");
    let neck_joint = look_chain[0].joint as usize;
    let head_joint = look_chain[1].joint as usize;

    // Target 30 degrees to the left (-Z for a body facing +X with +Y up), 3 m away at head height.
    let target_yaw = FRAC_PI_6;
    let target = Vec3::new(3.0 * target_yaw.cos(), 1.60, -3.0 * target_yaw.sin());

    let mut body = Body::new(
        &locomotion,
        7,
        Mat4::IDENTITY,
        DT,
        0,
        Published::new(Vec3::ZERO, 0.0),
    );
    let mut pose = Pose::default();
    for _ in 1..=120 {
        body.advance(
            &locomotion,
            Published::new(Vec3::ZERO, 0.0).looking_at(Some(target)),
        );
    }
    let _report = body.pose(&locomotion, 0.0, &mut pose);
    pose.globals(locomotion.parents());

    let head_pos = pose.model_position(head_joint);
    let head_fwd = pose.model_rotation(head_joint) * Vec3::X;
    let head_fwd_xz = Vec3::new(head_fwd.x, 0.0, head_fwd.z).normalize();
    let to_target = target - head_pos;
    let to_target_xz = Vec3::new(to_target.x, 0.0, to_target.z).normalize();
    let angle_err = head_fwd_xz.dot(to_target_xz).clamp(-1.0, 1.0).acos();
    assert!(
        angle_err < 0.02,
        "head missed 30-degree target by {:.3} deg ({angle_err:.4} rad)",
        angle_err.to_degrees()
    );

    // Verify neck and head each turned in the target direction and stayed within their limits.
    let neck_fwd = pose.model_rotation(neck_joint) * Vec3::X;
    let neck_yaw = (-neck_fwd.z).atan2(neck_fwd.x);
    let head_yaw = (-head_fwd.z).atan2(head_fwd.x);
    let head_rel_yaw = head_yaw - neck_yaw;
    assert!(
        neck_yaw > 0.05 && neck_yaw <= look_chain[0].limit + 1e-3,
        "neck yaw {neck_yaw:.4} outside (0.05, {}]",
        look_chain[0].limit
    );
    assert!(
        head_rel_yaw > 0.05 && head_rel_yaw <= look_chain[1].limit + 1e-3,
        "head relative yaw {head_rel_yaw:.4} outside (0.05, {}]",
        look_chain[1].limit
    );
}

#[test]
fn chair_rise_activity_ends_in_standing_idle_without_joint_jump() {
    let (_skeleton, locomotion) = cook_human_rig();
    let chair_rise = Label::new("chair-rise");
    let start = Published::new(Vec3::ZERO, 0.0).doing(Some(chair_rise));
    let mut body = Body::new(&locomotion, 99, Mat4::IDENTITY, DT, 0, start);

    let mut prev_pose = Pose::default();
    let mut curr_pose = Pose::default();
    body.pose(&locomotion, 0.0, &mut prev_pose);
    prev_pose.globals(locomotion.parents());
    let start_pelvis_y = prev_pose.model_position(1).y;

    let mut ended_tick = None;
    let mut max_transition_jump = 0.0_f32;
    let mut end_pelvis_y = start_pelvis_y;

    for tick in 1..=130 {
        let was_active = body.activity().is_some();
        body.advance(&locomotion, start);
        let is_active = body.activity().is_some();
        body.pose(&locomotion, 0.0, &mut curr_pose);
        curr_pose.globals(locomotion.parents());

        if was_active && !is_active {
            ended_tick = Some(tick);
            end_pelvis_y = curr_pose.model_position(1).y;
        }
        // Check joint continuity across the handoff from chair-rise's last frame to idle's first
        // and the ticks immediately following it.
        if let Some(et) = ended_tick
            && tick >= et
            && tick <= et + 10
        {
            for j in 0..locomotion.joint_count() {
                let jump = curr_pose
                    .model_position(j)
                    .distance(prev_pose.model_position(j));
                max_transition_jump = max_transition_jump.max(jump);
                assert!(
                    jump < 0.005,
                    "tick {tick} (end+{}) joint {j} jumped {jump:.6} m across chair-rise -> idle",
                    tick - et
                );
            }
        }
        std::mem::swap(&mut prev_pose, &mut curr_pose);
    }

    assert!(
        ended_tick.is_some(),
        "chair-rise once activity did not end into standing idle within 130 ticks"
    );
    assert!(
        end_pelvis_y - start_pelvis_y > 0.30,
        "expected pelvis lift > 0.30 m, got {start_pelvis_y:.4} -> {end_pelvis_y:.4}"
    );
    assert!(
        max_transition_jump < 0.005,
        "max transition jump {max_transition_jump:.6} m >= 5 mm"
    );
}
