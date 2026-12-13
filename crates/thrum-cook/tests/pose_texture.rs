//! Check the mapped texture against independent local-space sampling.
use crate::locomotion_set::{Kitchen, source};
use glam::{Mat4, Quat, Vec3};
use thrum_asset::animation::{LoopRole, MAX_JOINTS, MAX_POSE_ROWS};

#[test]
fn every_row_and_half_step_including_loop_seams_and_once_endpoints() {
    for name in ["roe", "walker"] {
        let rig = source(&format!("assets/{name}.thanim"));
        let (kitchen, report) = Kitchen::with_rig(
            &source(&format!("assets/{name}.thloco")),
            &serde_json::to_vec(&rig).unwrap(),
        );
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        let (set, skeleton) = kitchen.published();
        let texture = set.pose_texture().unwrap();
        let n = set.joint_count();
        assert!(!set.activities().is_empty() || set.set_count() > 1);
        let mut model = vec![Mat4::IDENTITY; n];
        for (index, clip) in set.loops().iter().enumerate() {
            let frames = set.frames(index);
            let count = clip.frames as usize;
            for row in 0..count {
                let next = if clip.role() == LoopRole::Once {
                    (row + 1).min(count - 1)
                } else {
                    (row + 1) % count
                };
                for (t, tolerance) in [(0.0, 0.00001), (0.5, 0.005)] {
                    for (i, joint) in skeleton.joints().iter().enumerate() {
                        let a = frames[row * n + i];
                        let b = frames[next * n + i];
                        let local = Mat4::from_scale_rotation_translation(
                            Vec3::from(a.scale).lerp(b.scale.into(), t),
                            Quat::from_array(a.rotation)
                                .normalize()
                                .lerp(Quat::from_array(b.rotation).normalize(), t)
                                .normalize(),
                            Vec3::from(a.translation).lerp(b.translation.into(), t),
                        );
                        model[i] = if i == 0 {
                            local
                        } else {
                            model[joint.parent as usize] * local
                        };
                        let expected = model[i] * Mat4::from_cols_array_2d(&joint.inverse_bind);
                        let fetch = |r: usize| {
                            Mat4::from_cols_array_2d(&texture[(clip.first as usize + r) * n + i])
                        };
                        let actual = fetch(row) * (1.0 - t) + fetch(next) * t;
                        assert!(
                            actual.abs_diff_eq(expected, tolerance),
                            "{name} {} row {row} joint {i} fraction {t} {:?}",
                            clip.name(),
                            actual - expected
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn refuses_binding_and_row_overflow_without_replacing_the_texture() {
    let mut set = source("assets/roe.thloco");
    let (mut kitchen, report) = Kitchen::new(&set);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let good = kitchen.published().0;
    let original = set["clips"]["walk"]["joints"][0].take();
    set["clips"]["walk"]["joints"][0] = "foreign".into();
    let report = kitchen.replace(&set);
    assert!(
        report
            .failed
            .iter()
            .any(|(_, why)| why.contains("walk") && why.contains("binding"))
    );
    assert_eq!(good.pose_texture(), kitchen.published().0.pose_texture());
    set["clips"]["walk"]["joints"][0] = original;
    let idle = &mut set["clips"]["idle"]["poses"];
    *idle = serde_json::Value::Array(vec![idle[0].clone(); MAX_POSE_ROWS + 1]);
    let report = kitchen.replace(&set);
    assert!(
        report
            .failed
            .iter()
            .any(|(_, why)| why.contains("rows") && why.contains("pose texture")),
        "{:?}",
        report.failed
    );
    assert_eq!(good.pose_texture(), kitchen.published().0.pose_texture());
}

#[test]
fn refuses_too_many_joints_by_name() {
    let mut rig = source("assets/roe.thanim");
    let joints = rig["joints"].as_array_mut().unwrap();
    while joints.len() <= MAX_JOINTS {
        let mut joint = joints[1].clone();
        joint["name"] = format!("extra{}", joints.len()).into();
        joints.push(joint);
    }
    let (_, report) = Kitchen::with_rig(
        &source("assets/roe.thloco"),
        &serde_json::to_vec(&rig).unwrap(),
    );
    assert!(
        report
            .failed
            .iter()
            .any(|(name, why)| name == "roe/locomotion"
                && why.contains("joints")
                && why.contains("pose texture")),
        "{:?}",
        report.failed
    );
}
