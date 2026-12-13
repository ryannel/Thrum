//! Exercise the full admission and posing path for every single-word corruption.
use crate::{ground::Terrain, rig};
use glam::{Mat4, Vec3};
use std::sync::Arc;
use thrum_animation::{Body, Label, Locomotion, Pose, Published};
use thrum_asset::{
    ProductBytes,
    animation::{LocomotionSet, Skeleton},
    layout::{ContainerHeader, Section},
};

fn fixture() -> (Skeleton, Vec<u8>) {
    let (joints, mut parts) = rig::rig_parts();
    // Share one frame among the five clips so every word can be tried in the CPU tier.
    parts.poses.truncate(joints.len());
    parts.matrices = vec![Mat4::IDENTITY.to_cols_array_2d(); joints.len()];
    let keep = [0, 1, 3, rig::CROUCH_IDLE, rig::GET_UP];
    parts.loops = keep.map(|i| parts.loops[i]).to_vec();
    parts.links = keep.map(|i| parts.links[i]).to_vec();
    parts.contacts = keep
        .iter()
        .flat_map(|&i| parts.contacts[4 * i..4 * i + 2].iter().copied())
        .collect();
    for clip in &mut parts.loops {
        clip.first = 0;
        clip.frames = 1;
    }
    parts.matching.clear();
    parts.stances[0].idle = 3;
    parts.activities = vec![parts.activities[2]];
    parts.activities[0].clip = 4;
    parts.legs.truncate(2);
    parts.legs[1].segments = 3;
    parts.legs[1].joints = [2, 7, 8, 9];
    (rig::skeleton_of(&joints), LocomotionSet::encode(&parts))
}

fn exercise(skeleton: &Skeleton, bytes: &[u8]) -> Option<[usize; 4]> {
    const STEP: f32 = 0.8;
    let set = LocomotionSet::open(ProductBytes::copy_from(bytes)).ok()?;
    let locomotion = Locomotion::new(Arc::new(set), skeleton).ok()?;
    let origin = Published::new(Vec3::ZERO, 0.0);
    let walk = Published::new(Vec3::X * (0.5 * STEP), 0.0);
    let turn = Published::new(walk.position, STEP);
    let mut body = Body::on(
        &locomotion,
        1,
        Mat4::IDENTITY,
        STEP,
        0,
        origin,
        Some(Arc::new(Terrain::Flat(0.0))),
    );
    let mut pose = Pose::default();
    Some(
        [walk, walk, turn, turn.doing(Some(Label::new("get-up")))].map(|at| {
            body.advance(&locomotion, at.looking_at(Some(Vec3::X)));
            body.pose(&locomotion, 1.0, &mut pose);
            body.playing()
        }),
    )
}

#[test]
fn every_word_and_section_cut_is_refused_or_poses() {
    let (skeleton, mut bytes) = fixture();
    assert_eq!(exercise(&skeleton, &bytes), Some([1, 0, 2, 4]));
    let mut admitted = 0;
    let mut tried = 0;
    for offset in (0..bytes.len()).step_by(4) {
        let original: [u8; 4] = bytes[offset..offset + 4].try_into().expect("word");
        for word in [
            0,
            1,
            u32::MAX,
            f32::NAN.to_bits(),
            f32::INFINITY.to_bits(),
            (-1.0f32).to_bits(),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
            let posed = exercise(&skeleton, &bytes).is_some();
            admitted += usize::from(posed && original != word.to_le_bytes());
            tried += 1;
        }
        bytes[offset..offset + 4].copy_from_slice(&original);
    }
    let count = u32::from_le_bytes(bytes[12..16].try_into().expect("section count"));
    assert_eq!(count, 13);
    for i in 0..count as usize {
        let offset = size_of::<ContainerHeader>() + i * size_of::<Section>() + 8;
        let start = usize::try_from(u64::from_le_bytes(
            bytes[offset..offset + 8]
                .try_into()
                .expect("section offset"),
        ))
        .expect("fixture fits in memory");
        for cut in start - 1..=start + 1 {
            assert!(exercise(&skeleton, &bytes[..cut]).is_none());
        }
    }
    println!(
        "{admitted} changed sets admitted and posed across {tried} word trials, {} cuts refused",
        count * 3
    );
    assert!(admitted > 0);
}
