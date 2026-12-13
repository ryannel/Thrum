//! A bad leg leaves the sampled pose alone.
use glam::{Mat4, Quat, Vec3};
use thrum_animation::{Pose, solve_leg};
use thrum_asset::animation::Leg;

pub(crate) fn finite(pose: &Pose) {
    assert!(pose.model.iter().all(|m| m.is_finite()));
    assert!(pose.rotations.iter().all(|q| q.is_finite()));
    assert!(
        pose.translations
            .iter()
            .chain(&pose.scales)
            .all(|v| v.is_finite())
    );
}

#[test]
fn unsolvable_legs_keep_their_sampled_rotations() {
    let parents = [None, Some(0), Some(1), Some(2)];
    for segments in [2, 3] {
        let leg = Leg {
            name: Default::default(),
            joints: [0, 1, 2, 3],
            segments,
        };
        let mut pose = Pose {
            rotations: vec![Quat::IDENTITY; 4],
            scales: vec![Vec3::ONE; 4],
            translations: vec![Vec3::Y; 4],
            model: vec![Mat4::IDENTITY; 4],
        };
        let mut check = |leg: Leg, joint: usize, offset: Vec3, target: Vec3| {
            pose.translations.fill(Vec3::Y);
            pose.translations[joint] = offset;
            pose.globals(&parents);
            solve_leg(
                &mut pose,
                &parents,
                &leg,
                target,
                Quat::from_rotation_x(0.5),
            );
            assert_eq!(pose.rotations, [Quat::IDENTITY; 4]);
            if offset.is_finite() {
                finite(&pose);
            }
        };
        check(leg, 1, Vec3::ZERO, Vec3::X);
        check(leg, segments as usize, Vec3::ZERO, Vec3::X);
        check(
            leg,
            1,
            Vec3::Y * (if segments == 2 { 1.0 } else { 2.0 } / 2000.0),
            Vec3::X,
        );
        check(
            Leg {
                joints: [0, 1, 1, 3],
                ..leg
            },
            1,
            Vec3::Y,
            Vec3::X,
        );
        check(leg, 1, Vec3::Y, Vec3::NAN);
        check(leg, 1, Vec3::Y, Vec3::INFINITY);
        check(leg, 1, Vec3::NAN, Vec3::X);
    }
}
