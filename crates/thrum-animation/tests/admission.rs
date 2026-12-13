//! Rest geometry is checked when binding, animated geometry when posing.
use crate::{ground::Terrain, leg_solve::finite, rig};
use glam::{Mat4, Vec3};
use std::sync::Arc;
use thrum_animation::{Body, Locomotion, Pose};
use thrum_asset::{
    ProductBytes,
    animation::{LocomotionParts, LocomotionSet, Skeleton},
};

fn admit(parts: &LocomotionParts, skeleton: &Skeleton) -> Option<Locomotion> {
    let set = LocomotionSet::open(ProductBytes::copy_from(&LocomotionSet::encode(parts)))
        .expect("structural admission");
    Locomotion::new(Arc::new(set), skeleton).ok()
}

#[test]
fn binding_checks_each_chain_and_rest_length() {
    for three in [false, true] {
        let (joints, mut parts) = rig::parts();
        if three {
            parts.legs[0].segments = 3;
            parts.legs[0].joints = [2, 4, 5, 6];
        }
        let skeleton = rig::skeleton_of(&joints);
        assert!(admit(&parts, &skeleton).is_some());
        let leg = parts.legs[0];
        for wrong in [0, leg.joints[1]] {
            parts.legs[0].joints[0] = wrong;
            assert!(admit(&parts, &skeleton).is_none());
        }
        parts.legs[0] = leg;
        for ratio in [0.0, 1.0 / 2000.0] {
            let mut changed = joints.clone();
            let delta = Vec3::from(changed[5].rest.translation) * (ratio - 1.0);
            changed[5].rest.translation = (Vec3::from(joints[6].rest.translation) * ratio).into();
            for j in &mut changed[5..=6] {
                j.inverse_bind = (Mat4::from_cols_array_2d(&j.inverse_bind)
                    * Mat4::from_translation(-delta))
                .to_cols_array_2d();
            }
            let skeleton = rig::skeleton_of(&changed);
            parts.binding = *skeleton.binding().as_bytes();
            assert!(admit(&parts, &skeleton).is_none());
        }
    }
    drop(rig::rig_locomotion());
}

#[test]
fn a_collapsed_knee_or_placement_cannot_stop_a_grounded_route() {
    let (joints, mut parts) = rig::parts();
    let walk = parts.loops[rig::WALK_LOOP];
    for frame in walk.first..walk.first + walk.frames / 2 {
        parts.poses[frame as usize * joints.len() + 5].translation = [0.0; 3];
    }
    let locomotion = admit(&parts, &rig::skeleton_of(&joints)).expect("sound rest");
    let route = rig::Route::new(
        rig::hold(3.0, 0.5, 0.0)
            .chain(rig::hold(0.5, 0.0, 0.0))
            .chain(rig::hold(1.0, 0.0, 0.9)),
    );
    for base in [Mat4::IDENTITY, Mat4::from_scale(Vec3::ZERO)] {
        let source = route.source();
        let mut body = Body::on(
            &locomotion,
            1,
            base,
            rig::DT,
            0,
            source(0),
            Some(Arc::new(Terrain::Flat(0.0))),
        );
        let mut pose = Pose::default();
        let mut collapsed = false;
        for tick in 1..route.ticks() {
            body.advance(&locomotion, source(tick));
            body.pose(&locomotion, 1.0, &mut pose);
            finite(&pose);
            collapsed |= body.playing() == rig::WALK_LOOP && pose.translations[5] == Vec3::ZERO;
        }
        assert!(collapsed);
    }
}
