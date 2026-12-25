//! A body that fell: every joint where the limb it goes with lies.
//!
//! The limbs are the cooked set's [`LimbRecord`](thrum_asset::animation::LimbRecord)s, each a round
//! bar found as the body stands, and whoever steps them says where each is now. A joint goes with
//! its own limb or with the nearest above it, as it stood to that.
use glam::{Mat4, Quat, Vec3};
use thrum_asset::animation::LimbRecord;

use crate::{Locomotion, Pose};

/// Where the middle of a limb is, and how its bar is turned, which lies along Y.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limb {
    /// Its middle in the world.
    pub at: Vec3,
    /// Its turn.
    pub turn: Quat,
}

/// How the joints of one model lie on its limbs.
#[derive(Clone, Debug)]
pub struct Fallen {
    /// For each joint the limb it goes with, and how it stands to that. A joint that the hips hang
    /// from goes with none and stays where it stands, as it does in every clip. If it lay down with
    /// them, whatever eases the body to another pose would swing them round it, through the air.
    joints: Vec<(Option<usize>, Mat4)>,
    count: usize,
}

/// The shortest turn from Y to a direction, as whoever steps the limbs turns their bars.
fn along(way: Vec3) -> Quat {
    let near = 1.0 + way.y;
    if near > 1e-4 {
        let across = Vec3::Y.cross(way);
        Quat::from_xyzw(across.x, across.y, across.z, near).normalize()
    } else {
        let axis = Vec3::Y.cross(Vec3::X);
        Quat::from_xyzw(axis.x, axis.y, axis.z, 0.0)
    }
}

/// Where a limb is on a body that stands at the origin.
#[must_use]
pub fn stands(limb: &LimbRecord) -> Limb {
    let [from, to] = [limb.from, limb.to].map(Vec3::from);
    Limb {
        at: 0.5 * (from + to),
        turn: along((to - from).normalize_or(Vec3::Y)),
    }
}

impl Fallen {
    /// For a model whose file is turned by `front` about the up axis to face as an entity does.
    /// None for one that has no limbs to fall with.
    #[must_use]
    pub fn new(locomotion: &Locomotion, front: f32) -> Option<Self> {
        let set = locomotion.set();
        let limbs = set.limbs();
        if limbs.is_empty() {
            return None;
        }
        let parents = locomotion.parents();
        let mut stood = Pose::default();
        crate::sample::sample(locomotion, set.idle().unwrap_or(0), 0.0, &mut stood);
        stood.globals(parents);
        let back: Vec<Mat4> = limbs
            .iter()
            .map(|limb| {
                let Limb { at, turn } = stands(limb);
                Mat4::from_rotation_translation(turn, at).inverse()
            })
            .collect();
        let turned = Mat4::from_rotation_y(front);
        let mut own: Vec<usize> = Vec::with_capacity(parents.len());
        for (joint, parent) in parents.iter().enumerate() {
            let limb = limbs.iter().position(|limb| limb.joint as usize == joint);
            own.push(limb.or(parent.map(|parent| own[parent])).unwrap_or(0));
        }
        let mut above = vec![false; parents.len()];
        let mut joint = limbs[0].joint as usize;
        while let Some(parent) = parents.get(joint).copied().flatten() {
            above[parent] = true;
            joint = parent;
        }
        let joints = own.iter().zip(&stood.model).zip(above);
        let joints = joints.map(|((&limb, stood), above)| {
            if above {
                (None, *stood)
            } else {
                (Some(limb), back[limb] * turned * *stood)
            }
        });
        Some(Self {
            joints: joints.collect(),
            count: limbs.len(),
        })
    }

    /// How many limbs [`pose`](Self::pose) asks for.
    #[must_use]
    pub fn limbs(&self) -> usize {
        self.count
    }

    /// Pose every joint where `limbs` have it, for a body `scale` times as large as its file, drawn
    /// from the model's own space by `drawn`.
    pub fn pose(
        &self,
        locomotion: &Locomotion,
        limbs: impl Fn(usize) -> Limb,
        (drawn, scale): (&Mat4, f32),
        pose: &mut Pose,
    ) {
        let parents = locomotion.parents();
        pose.resize(parents.len());
        let to_model = drawn.inverse();
        let limbs: Vec<Mat4> = (0..self.count)
            .map(|limb| {
                let Limb { at, turn } = limbs(limb);
                let size = Vec3::splat(scale);
                to_model * Mat4::from_scale_rotation_translation(size, turn, at)
            })
            .collect();
        for (joint, (limb, stands)) in self.joints.iter().enumerate() {
            let model = limb.map_or(*stands, |limb| limbs[limb] * *stands);
            pose.model[joint] = model;
            let local = parents[joint].map_or(model, |parent| pose.model[parent].inverse() * model);
            let (scale, turn, at) = local.to_scale_rotation_translation();
            pose.scales[joint] = scale;
            pose.rotations[joint] = turn.normalize();
            pose.translations[joint] = at;
        }
    }
}
