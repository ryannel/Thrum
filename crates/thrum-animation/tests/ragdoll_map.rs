//! ANIMATION WP12.2: the ragdoll rig maps a pose to its shapes and back within 0.0001 units
//! and 0.01 degrees in bind pose and mid-stride, and reports each joint put outside its limits
//! by bone and by how far (with none for the bind pose).
#![expect(
    clippy::cast_possible_truncation,
    reason = "small fixture joint counts fit in u32"
)]
use std::collections::BTreeSet;
use std::sync::Arc;

use glam::{Mat3, Mat4, Quat, Vec3};
use thrum_animation::{RagdollError, RagdollMap};
use thrum_asset::animation::{
    Joint, JointTransform, ROOT_PARENT, RagdollBody, RagdollExclude, RagdollJoint,
    RagdollJointKind, RagdollParts, RagdollRig, RagdollShapeKind, Skeleton, pack_name,
};
use thrum_asset::{ContentHash, ProductBytes};

const POS_TOL: f32 = 1e-4;
const DEG_TOL: f32 = 0.01;

fn quat_angle_deg(a: Quat, b: Quat) -> f32 {
    let rel = (a.normalize().conjugate() * b.normalize()).normalize();
    (2.0 * rel.xyz().length().atan2(rel.w.abs())).to_degrees()
}

struct WalkerFixture {
    names: Vec<&'static str>,
    skeleton: Arc<Skeleton>,
    rig: Arc<RagdollRig>,
    map: RagdollMap,
}

fn basis(axis: Vec3, normal: Vec3) -> Quat {
    let x = axis.normalize();
    let z = x.cross(normal).normalize();
    let y = z.cross(x).normalize();
    Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize()
}

type BodySpec = (usize, f32, RagdollShapeKind, [f32; 3], [f32; 4]);
type JointSpec = (u32, u32, RagdollJointKind, Vec3, Vec3, [f32; 4]);

#[expect(
    clippy::too_many_lines,
    reason = "declarative fixture table for the 18-joint walker skeleton and its ragdoll"
)]
fn build_walker() -> WalkerFixture {
    let spec: &[(&'static str, Option<usize>, [f32; 3])] = &[
        ("root", None, [0.0, 0.0, 0.0]),
        ("pelvis", Some(0), [0.0, 0.95, 0.0]),
        ("spine", Some(1), [0.0, 0.12, 0.0]),
        ("chest", Some(2), [0.0, 0.24, 0.0]),
        ("neck", Some(3), [0.0, 0.22, 0.0]),
        ("head", Some(4), [0.0, 0.10, 0.0]),
        ("arm-left/upper", Some(3), [0.0, 0.17, -0.20]),
        ("arm-left/lower", Some(6), [0.0, -0.28, 0.0]),
        ("arm-left/hand", Some(7), [0.0, -0.25, 0.0]),
        ("arm-right/upper", Some(3), [0.0, 0.17, 0.20]),
        ("arm-right/lower", Some(9), [0.0, -0.28, 0.0]),
        ("arm-right/hand", Some(10), [0.0, -0.25, 0.0]),
        ("leg-left/thigh", Some(1), [0.0, -0.05, -0.10]),
        ("leg-left/shin", Some(12), [0.0, -0.42, 0.0]),
        ("leg-left/foot", Some(13), [0.0, -0.41, 0.0]),
        ("leg-right/thigh", Some(1), [0.0, -0.05, 0.10]),
        ("leg-right/shin", Some(15), [0.0, -0.42, 0.0]),
        ("leg-right/foot", Some(16), [0.0, -0.41, 0.0]),
    ];

    let mut names = Vec::with_capacity(spec.len());
    let mut joints = Vec::with_capacity(spec.len());
    let mut bind = Vec::with_capacity(spec.len());
    for &(name, parent, offset) in spec {
        let rest = JointTransform {
            translation: offset,
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        };
        let parent_world = parent.map_or(Mat4::IDENTITY, |p| bind[p]);
        let world = parent_world * rest.matrix();
        bind.push(world);
        names.push(name);
        joints.push(Joint {
            identity: *ContentHash::of(name.as_bytes()).as_bytes(),
            parent: parent.map_or(ROOT_PARENT, |p| p as u32),
            rest,
            inverse_bind: world.inverse().to_cols_array_2d(),
        });
    }
    let skeleton = Arc::new(
        Skeleton::open(ProductBytes::copy_from(&Skeleton::encode(&joints))).expect("open skeleton"),
    );

    let total_mass = 72.0_f32;
    let body_specs: &[BodySpec] = &[
        (
            1,
            0.14,
            RagdollShapeKind::Cuboid,
            [0.0, -0.01, 0.0],
            [0.11, 0.09, 0.16, 0.0],
        ),
        (
            2,
            0.13,
            RagdollShapeKind::Cuboid,
            [0.0, 0.10, 0.0],
            [0.11, 0.12, 0.15, 0.0],
        ),
        (
            3,
            0.17,
            RagdollShapeKind::Cuboid,
            [0.005, 0.08, 0.0],
            [0.12, 0.14, 0.19, 0.0],
        ),
        (
            4,
            0.025,
            RagdollShapeKind::Capsule,
            [0.0, 0.04, 0.0],
            [0.048, 0.025, 0.0, 0.0],
        ),
        (
            5,
            0.075,
            RagdollShapeKind::Sphere,
            [0.005, 0.11, 0.0],
            [0.11, 0.0, 0.0, 0.0],
        ),
        (
            6,
            0.03,
            RagdollShapeKind::Capsule,
            [0.0, -0.14, 0.0],
            [0.045, 0.105, 0.0, 0.0],
        ),
        (
            7,
            0.02,
            RagdollShapeKind::Capsule,
            [0.0, -0.125, 0.0],
            [0.037, 0.095, 0.0, 0.0],
        ),
        (
            8,
            0.01,
            RagdollShapeKind::Cuboid,
            [0.01, -0.06, 0.0],
            [0.03, 0.065, 0.035, 0.0],
        ),
        (
            9,
            0.03,
            RagdollShapeKind::Capsule,
            [0.0, -0.14, 0.0],
            [0.045, 0.105, 0.0, 0.0],
        ),
        (
            10,
            0.02,
            RagdollShapeKind::Capsule,
            [0.0, -0.125, 0.0],
            [0.037, 0.095, 0.0, 0.0],
        ),
        (
            11,
            0.01,
            RagdollShapeKind::Cuboid,
            [0.01, -0.06, 0.0],
            [0.03, 0.065, 0.035, 0.0],
        ),
        (
            12,
            0.10,
            RagdollShapeKind::Capsule,
            [0.0, -0.21, 0.0],
            [0.075, 0.145, 0.0, 0.0],
        ),
        (
            13,
            0.055,
            RagdollShapeKind::Capsule,
            [0.0, -0.205, 0.0],
            [0.055, 0.155, 0.0, 0.0],
        ),
        (
            14,
            0.015,
            RagdollShapeKind::Cuboid,
            [0.06, -0.03, 0.0],
            [0.125, 0.04, 0.052, 0.0],
        ),
        (
            15,
            0.10,
            RagdollShapeKind::Capsule,
            [0.0, -0.21, 0.0],
            [0.075, 0.145, 0.0, 0.0],
        ),
        (
            16,
            0.055,
            RagdollShapeKind::Capsule,
            [0.0, -0.205, 0.0],
            [0.055, 0.155, 0.0, 0.0],
        ),
        (
            17,
            0.015,
            RagdollShapeKind::Cuboid,
            [0.06, -0.03, 0.0],
            [0.125, 0.04, 0.052, 0.0],
        ),
    ];
    let share_sum: f64 = body_specs.iter().map(|b| f64::from(b.1)).sum();
    let bodies: Vec<RagdollBody> = body_specs
        .iter()
        .map(|&(j, share, kind, offset, params)| RagdollBody {
            name: pack_name(names[j]).expect("pack bone name"),
            joint: j as u32,
            shape_kind: kind.code(),
            mass: (f64::from(total_mass) * (f64::from(share) / share_sum)) as f32,
            reserved: 0,
            offset,
            reserved2: 0,
            rotation: [0.0, 0.0, 0.0, 1.0],
            params,
        })
        .collect();

    let joint_specs: &[JointSpec] = &[
        (
            0,
            1,
            RagdollJointKind::SwingTwist,
            Vec3::Y,
            Vec3::X,
            [0.5, 0.4, -0.5, 0.5],
        ),
        (
            1,
            2,
            RagdollJointKind::SwingTwist,
            Vec3::Y,
            Vec3::X,
            [0.5, 0.4, -0.5, 0.5],
        ),
        (
            2,
            3,
            RagdollJointKind::SwingTwist,
            Vec3::Y,
            Vec3::X,
            [0.6, 0.5, -0.7, 0.7],
        ),
        (
            3,
            4,
            RagdollJointKind::SwingTwist,
            Vec3::Y,
            Vec3::X,
            [0.6, 0.5, -0.8, 0.8],
        ),
        (
            2,
            5,
            RagdollJointKind::SwingTwist,
            -Vec3::Y,
            Vec3::X,
            [1.4, 1.4, -1.2, 1.2],
        ),
        (
            5,
            6,
            RagdollJointKind::Hinge,
            Vec3::Z,
            -Vec3::Y,
            [-0.05, 2.3, 0.0, 0.0],
        ),
        (
            6,
            7,
            RagdollJointKind::SwingTwist,
            -Vec3::Y,
            Vec3::X,
            [0.8, 0.6, -0.5, 0.5],
        ),
        (
            2,
            8,
            RagdollJointKind::SwingTwist,
            -Vec3::Y,
            Vec3::X,
            [1.4, 1.4, -1.2, 1.2],
        ),
        (
            8,
            9,
            RagdollJointKind::Hinge,
            Vec3::Z,
            -Vec3::Y,
            [-0.05, 2.3, 0.0, 0.0],
        ),
        (
            9,
            10,
            RagdollJointKind::SwingTwist,
            -Vec3::Y,
            Vec3::X,
            [0.8, 0.6, -0.5, 0.5],
        ),
        (
            0,
            11,
            RagdollJointKind::SwingTwist,
            -Vec3::Y,
            Vec3::X,
            [1.2, 0.9, -0.7, 0.7],
        ),
        (
            11,
            12,
            RagdollJointKind::Hinge,
            Vec3::Z,
            -Vec3::Y,
            [-2.3, 0.05, 0.0, 0.0],
        ),
        (
            12,
            13,
            RagdollJointKind::SwingTwist,
            -Vec3::Y,
            Vec3::X,
            [0.7, 0.4, -0.4, 0.4],
        ),
        (
            0,
            14,
            RagdollJointKind::SwingTwist,
            -Vec3::Y,
            Vec3::X,
            [1.2, 0.9, -0.7, 0.7],
        ),
        (
            14,
            15,
            RagdollJointKind::Hinge,
            Vec3::Z,
            -Vec3::Y,
            [-2.3, 0.05, 0.0, 0.0],
        ),
        (
            15,
            16,
            RagdollJointKind::SwingTwist,
            -Vec3::Y,
            Vec3::X,
            [0.7, 0.4, -0.4, 0.4],
        ),
    ];

    let mut rag_joints = Vec::with_capacity(joint_specs.len());
    let mut excludes = BTreeSet::new();
    for &(pb, cb, kind, axis, normal, limits) in joint_specs {
        let pj = bodies[pb as usize].joint as usize;
        let cj = bodies[cb as usize].joint as usize;
        let child_frame = basis(axis, normal);
        let world_anchor = bind[cj].transform_point3(Vec3::ZERO);
        let parent_anchor = bind[pj].inverse().transform_point3(world_anchor).to_array();
        rag_joints.push(RagdollJoint {
            parent_body: pb,
            child_body: cb,
            kind: kind.code(),
            reserved: 0,
            parent_anchor,
            reserved2: 0,
            parent_frame: child_frame.to_array(),
            child_anchor: [0.0, 0.0, 0.0],
            reserved3: 0,
            child_frame: child_frame.to_array(),
            limits,
        });
        excludes.insert(RagdollExclude {
            a: pb.min(cb),
            b: pb.max(cb),
        });
    }
    rag_joints.sort_by_key(|j| (j.parent_body, j.child_body));

    let parts = RagdollParts {
        binding: *skeleton.binding().as_bytes(),
        total_mass,
        bodies,
        joints: rag_joints,
        excludes: excludes.into_iter().collect(),
    };
    let rig = Arc::new(
        RagdollRig::open(ProductBytes::copy_from(&RagdollRig::encode(&parts)))
            .expect("open ragdoll rig"),
    );
    let map = RagdollMap::new(Arc::clone(&skeleton), Arc::clone(&rig)).expect("bind ragdoll map");
    WalkerFixture {
        names,
        skeleton,
        rig,
        map,
    }
}

fn bind_pose(skeleton: &Skeleton) -> Vec<JointTransform> {
    skeleton.joints().iter().map(|j| j.rest).collect()
}

fn mid_stride_pose(fixture: &WalkerFixture) -> Vec<JointTransform> {
    let mut pose = bind_pose(&fixture.skeleton);
    let idx = |name: &str| {
        fixture
            .names
            .iter()
            .position(|&n| n == name)
            .expect("bone in fixture")
    };
    let set_rot = |pose: &mut [JointTransform], name: &str, rot: Quat| {
        pose[idx(name)].rotation = rot.normalize().to_array();
    };
    pose[idx("pelvis")].translation = [0.0, 0.90, -0.02];
    set_rot(&mut pose, "spine", Quat::from_rotation_z(-0.04));
    set_rot(&mut pose, "chest", Quat::from_rotation_z(-0.06));
    set_rot(&mut pose, "neck", Quat::from_rotation_z(0.05));
    set_rot(&mut pose, "head", Quat::from_rotation_z(0.05));
    // Left arm forward, right arm back.
    set_rot(
        &mut pose,
        "arm-left/upper",
        Quat::from_rotation_x(-0.08) * Quat::from_rotation_z(0.32),
    );
    set_rot(&mut pose, "arm-left/lower", Quat::from_rotation_z(0.45));
    set_rot(
        &mut pose,
        "arm-right/upper",
        Quat::from_rotation_x(0.08) * Quat::from_rotation_z(-0.28),
    );
    set_rot(&mut pose, "arm-right/lower", Quat::from_rotation_z(0.25));
    // Right leg forward (thigh +Z, knee bent -Z), left leg pushing off behind.
    set_rot(&mut pose, "leg-right/thigh", Quat::from_rotation_z(0.42));
    set_rot(&mut pose, "leg-right/shin", Quat::from_rotation_z(-0.55));
    set_rot(&mut pose, "leg-right/foot", Quat::from_rotation_z(0.13));
    set_rot(&mut pose, "leg-left/thigh", Quat::from_rotation_z(-0.34));
    set_rot(&mut pose, "leg-left/shin", Quat::from_rotation_z(-0.22));
    set_rot(&mut pose, "leg-left/foot", Quat::from_rotation_z(0.32));
    pose
}

fn assert_round_trip(fixture: &WalkerFixture, root: Mat4, pose: &[JointTransform], label: &str) {
    let shapes = fixture
        .map
        .pose_to_shapes(root, pose)
        .expect("pose_to_shapes");
    assert_eq!(shapes.len(), fixture.rig.bodies().len());

    // Verify each shape follows its bone's world transform.
    let (s_root, q_root, p_root) = root.to_scale_rotation_translation();
    let q_root = q_root.normalize();
    let mut world = Vec::with_capacity(pose.len());
    for (j, local) in fixture.skeleton.joints().iter().zip(pose) {
        let (p_par, q_par, s_par) = if j.parent == ROOT_PARENT {
            (p_root, q_root, s_root)
        } else {
            world[j.parent as usize]
        };
        let p = p_par + q_par * (s_par * Vec3::from_array(local.translation));
        let q = (q_par * Quat::from_array(local.rotation).normalize()).normalize();
        let s = s_par * Vec3::from_array(local.scale);
        world.push((p, q, s));
    }
    for (body, shape) in fixture.rig.bodies().iter().zip(&shapes) {
        let (p_bone, q_bone, s_bone) = world[body.joint as usize];
        let expected_pos = p_bone + q_bone * (s_bone * body.offset_vec());
        let expected_rot = (q_bone * body.rotation_quat()).normalize();
        assert!(
            (shape.position - expected_pos).length() <= 1e-5,
            "{label}: shape '{}' position mismatch",
            body.name()
        );
        assert!(
            quat_angle_deg(shape.rotation, expected_rot) <= 1e-3,
            "{label}: shape '{}' rotation mismatch: {} deg",
            body.name(),
            quat_angle_deg(shape.rotation, expected_rot)
        );
    }

    // Recover bones from shapes and compare with the original pose.
    let recovered = fixture
        .map
        .shapes_to_pose(root, &shapes, pose)
        .expect("shapes_to_pose");
    for (j, (orig, rec)) in pose.iter().zip(&recovered).enumerate() {
        let dp = (Vec3::from_array(orig.translation) - Vec3::from_array(rec.translation)).length();
        let dq_deg = quat_angle_deg(
            Quat::from_array(orig.rotation),
            Quat::from_array(rec.rotation),
        );
        assert!(
            dp <= POS_TOL,
            "{label}: joint '{}' translation error {dp} > {POS_TOL}",
            fixture.names[j]
        );
        assert!(
            dq_deg <= DEG_TOL,
            "{label}: joint '{}' rotation error {dq_deg} deg > {DEG_TOL}",
            fixture.names[j]
        );
    }
}

#[test]
fn bind_pose_and_mid_stride_round_trip_through_shapes() {
    let fixture = build_walker();
    let bind = bind_pose(&fixture.skeleton);
    let stride = mid_stride_pose(&fixture);

    assert_round_trip(&fixture, Mat4::IDENTITY, &bind, "bind (identity root)");
    assert_round_trip(
        &fixture,
        Mat4::IDENTITY,
        &stride,
        "mid-stride (identity root)",
    );

    let placed =
        Mat4::from_rotation_translation(Quat::from_rotation_y(0.75), Vec3::new(3.2, 0.15, -1.8));
    assert_round_trip(&fixture, placed, &bind, "bind (placed root)");
    assert_round_trip(&fixture, placed, &stride, "mid-stride (placed root)");
}

#[test]
fn limit_violations_are_empty_in_bind_pose_and_reported_by_bone_and_excess() {
    let fixture = build_walker();
    let bind = bind_pose(&fixture.skeleton);
    let bind_violations = fixture.map.check_limits(&bind).expect("check bind limits");
    assert!(
        bind_violations.is_empty(),
        "bind pose must have no limit violations, got {bind_violations:?}"
    );

    let stride = mid_stride_pose(&fixture);
    let stride_violations = fixture
        .map
        .check_limits(&stride)
        .expect("check stride limits");
    assert!(
        stride_violations.is_empty(),
        "natural mid-stride pose must stay within limits, got {stride_violations:?}"
    );

    // Push three joints past their limits by known amounts.
    let mut over = bind;
    let idx = |name: &str| {
        fixture
            .names
            .iter()
            .position(|&n| n == name)
            .expect("bone in fixture")
    };
    // 1. Left knee hinge: upper limit is +0.05 rad; bend to +0.45 rad -> excess 0.40 rad.
    over[idx("leg-left/shin")].rotation = Quat::from_rotation_z(0.45).to_array();
    // 2. Right shoulder swing_twist: twist axis is -Y, twist limit [-1.2, 1.2]; twist by 2.0 rad -> excess 0.80 rad.
    over[idx("arm-right/upper")].rotation = Quat::from_rotation_y(-2.0).to_array();
    // 3. Head swing_twist: swing_y is 0.6 (about local +Z in bone frame? Let's swing about +X which is Z in joint frame: swing_z=0.5).
    // Joint frame for head: axis=+Y (+X_j), normal=+X -> Z_j = +Y x +X = -Z, Y_j = -Z x +Y = +X.
    // So rotation about +X is swing about Y_j (limit 0.6). Rotate by 1.1 rad -> excess 0.50 rad.
    over[idx("head")].rotation = Quat::from_rotation_x(1.1).to_array();

    let violations = fixture.map.check_limits(&over).expect("check over limits");
    assert_eq!(violations.len(), 3, "expected 3 violations: {violations:?}");

    let find = |bone: &str| {
        violations
            .iter()
            .find(|v| v.bone == bone)
            .unwrap_or_else(|| panic!("missing violation for '{bone}' in {violations:?}"))
    };
    assert!(
        (find("leg-left/shin").excess_radians - 0.40).abs() < 0.01,
        "{:?}",
        find("leg-left/shin")
    );
    assert!(
        (find("arm-right/upper").excess_radians - 0.80).abs() < 0.01,
        "{:?}",
        find("arm-right/upper")
    );
    assert!(
        (find("head").excess_radians - 0.50).abs() < 0.01,
        "{:?}",
        find("head")
    );
}

#[test]
fn binding_mismatch_is_refused() {
    let fixture = build_walker();
    let other_joints = [Joint {
        identity: *ContentHash::of(b"other").as_bytes(),
        parent: ROOT_PARENT,
        rest: JointTransform::IDENTITY,
        inverse_bind: Mat4::IDENTITY.to_cols_array_2d(),
    }];
    let other = Arc::new(
        Skeleton::open(ProductBytes::copy_from(&Skeleton::encode(&other_joints)))
            .expect("open other skeleton"),
    );
    assert_eq!(
        RagdollMap::new(other, Arc::clone(&fixture.rig)).unwrap_err(),
        RagdollError::BindingMismatch
    );
}
