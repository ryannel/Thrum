//! Two-bone limb reach applied after clip sampling: places an effector (a hoof or foot tip) on
//! a ground plane and optionally pins it to a held contact point.

use glam::{Mat4, Quat, Vec3};

use super::SkinnedProduct;

/// Largest correction a reach may apply to an effector, in model units. Bounds the pose change
/// so a skin's conservative clip radius plus this margin still covers the reached pose.
pub const MAX_REACH_CORRECTION: f32 = 0.3;

/// Largest drop of the whole pose that lets short limbs reach, in model units. Included in
/// [`MAX_REACH_CORRECTION`]'s bound margin.
pub const MAX_BODY_DROP: f32 = 0.12;

/// Limb reaches applied to one pose; later requests are ignored.
pub const MAX_REACHES: usize = 8;

/// One limb placement request, in the space of the matrices it is applied to.
///
/// The limb is the effector joint, its parent (kept rigid in world orientation) and the two
/// joints above that, which bend as a two-bone chain in their current bend plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimbReach {
    /// Effector joint in palette order, such as a hoof tip.
    pub effector: u16,
    /// Ground plane `(n, d)` with unit normal `n` and `n · p + d = 0`. The effector keeps the
    /// clip's height above model ground (`y = 0`) as its height above this plane.
    pub ground: [f32; 4],
    /// Held contact point the effector is drawn towards by `pin_weight`.
    pub pin: [f32; 3],
    /// Weight in `[0, 1]` of `pin` over the ground-placed clip position.
    pub pin_weight: f32,
}

impl LimbReach {
    /// Bit pattern used to key a cached pose.
    #[must_use]
    pub fn key(&self) -> [u32; 9] {
        [
            u32::from(self.effector),
            self.ground[0].to_bits(),
            self.ground[1].to_bits(),
            self.ground[2].to_bits(),
            self.ground[3].to_bits(),
            self.pin[0].to_bits(),
            self.pin[1].to_bits(),
            self.pin[2].to_bits(),
            self.pin_weight.to_bits(),
        ]
    }

    /// Express this request in the space reached by `transform` (rigid with uniform scale).
    #[must_use]
    pub fn transformed(&self, transform: Mat4) -> Self {
        let normal = Vec3::new(self.ground[0], self.ground[1], self.ground[2]);
        let point = normal * -self.ground[3];
        let new_point = transform.transform_point3(point);
        let new_normal = transform.transform_vector3(normal).normalize_or_zero();
        Self {
            effector: self.effector,
            ground: [
                new_normal.x,
                new_normal.y,
                new_normal.z,
                -new_normal.dot(new_point),
            ],
            pin: transform.transform_point3(Vec3::from(self.pin)).to_array(),
            pin_weight: self.pin_weight,
        }
    }
}

impl SkinnedProduct {
    /// Apply limb reaches to a sampled model-space pose and refresh its palette.
    ///
    /// Requests whose effector has fewer than three ancestors, or that are not finite, are
    /// ignored. Each correction is limited to [`MAX_REACH_CORRECTION`].
    pub fn reach(&self, reaches: &[LimbReach], global: &mut [Mat4], palette: &mut [Mat4]) {
        let joints = self.skeleton.joints();
        if global.len() != joints.len() || palette.len() != joints.len() {
            return;
        }
        // Targets come from the sampled pose, before any drop.
        let mut chains = [None; MAX_REACHES];
        for (slot, reach) in chains.iter_mut().zip(reaches) {
            *slot = self
                .reach_chain(reach, global)
                .map(|(a, b, c, target)| (a, b, c, usize::from(reach.effector), target));
        }
        // Lower the whole pose by the largest shortfall of a limb that cannot reach its target,
        // as a body settles onto bent legs, before bending each limb.
        let pos = |m: &Mat4| m.w_axis.truncate();
        let mut drop = 0.0_f32;
        for &(a, b, c, effector, target) in chains.iter().flatten() {
            let length = pos(&global[b]).distance(pos(&global[a]))
                + pos(&global[c]).distance(pos(&global[b]));
            let target_c = target - (pos(&global[effector]) - pos(&global[c]));
            drop = drop.max((target_c.distance(pos(&global[a])) - length * 0.98).max(0.0));
        }
        let drop = drop.min(MAX_BODY_DROP);
        let mut touched = drop > 0.0;
        if touched {
            let down = Mat4::from_translation(Vec3::new(0.0, -drop, 0.0));
            for world in global.iter_mut() {
                *world = down * *world;
            }
        }
        for &(a, b, c, effector, target) in chains.iter().flatten() {
            let e = pos(&global[effector]);
            if target.distance_squared(e) < 1e-10 {
                continue;
            }
            let pa = pos(&global[a]);
            let pb = pos(&global[b]);
            let pc = pos(&global[c]);
            // The lower segment (C to effector) keeps its world orientation.
            let target_c = target - (e - pc);
            let l1 = pb.distance(pa);
            let l2 = pc.distance(pb);
            let to_target = target_c - pa;
            let reach_len = to_target.length();
            if l1 < 1e-5 || l2 < 1e-5 || reach_len < 1e-5 {
                continue;
            }
            let dir = to_target / reach_len;
            let d = reach_len.clamp((l1 - l2).abs() + 1e-4, (l1 + l2) * 0.9995);
            let bend = {
                let knee = pb - pa;
                let off_axis = knee - dir * knee.dot(dir);
                if off_axis.length_squared() > 1e-10 {
                    off_axis.normalize()
                } else {
                    dir.any_orthonormal_vector()
                }
            };
            let cos_a = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
            let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();
            let new_b = pa + dir * (l1 * cos_a) + bend * (l1 * sin_a);
            let lower_rotation = Quat::from_mat4(&global[c]).normalize();

            let r1 = Quat::from_rotation_arc((pb - pa).normalize(), (new_b - pa).normalize());
            rotate_subtree(joints, global, a, pa, r1);
            let pc1 = pos(&global[c]);
            let r2 = Quat::from_rotation_arc(
                (pc1 - new_b).normalize(),
                (pa + dir * d - new_b).normalize(),
            );
            rotate_subtree(joints, global, b, new_b, r2);
            let now = Quat::from_mat4(&global[c]).normalize();
            let r3 = lower_rotation * now.inverse();
            let pivot = pos(&global[c]);
            rotate_subtree(joints, global, c, pivot, r3);
            touched = true;
        }
        if touched {
            for ((world, joint), out) in global.iter().zip(joints).zip(palette.iter_mut()) {
                *out = *world * Mat4::from_cols_array_2d(&joint.inverse_bind);
            }
        }
    }
}

impl SkinnedProduct {
    /// The two bending joints, the rigid lower joint and the clamped target of one reach.
    fn reach_chain(
        &self,
        reach: &LimbReach,
        global: &[Mat4],
    ) -> Option<(usize, usize, usize, Vec3)> {
        let joints = self.skeleton.joints();
        let effector = usize::from(reach.effector);
        if effector >= joints.len()
            || !reach.ground.iter().chain(&reach.pin).all(|v| v.is_finite())
            || !reach.pin_weight.is_finite()
        {
            return None;
        }
        let parent = |index: usize| -> Option<usize> {
            let p = joints[index].parent as usize;
            (p < index).then_some(p)
        };
        let c = parent(effector)?;
        let b = parent(c)?;
        let a = parent(b)?;
        let e = global[effector].w_axis.truncate();
        let normal = Vec3::new(reach.ground[0], reach.ground[1], reach.ground[2]);
        if normal.length_squared() < 0.5 {
            return None;
        }
        // The clip's height above model ground (`y = 0`) becomes the height above the plane.
        let placed = e + normal * (e.y - (normal.dot(e) + reach.ground[3]));
        let weight = reach.pin_weight.clamp(0.0, 1.0);
        let mut target = placed.lerp(Vec3::from(reach.pin), weight);
        let correction = target - e;
        if correction.length() > MAX_REACH_CORRECTION {
            target = e + correction.normalize() * MAX_REACH_CORRECTION;
        }
        Some((a, b, c, target))
    }
}

fn rotate_subtree(
    joints: &[super::Joint],
    global: &mut [Mat4],
    root: usize,
    pivot: Vec3,
    rotation: Quat,
) {
    if !rotation.is_finite() {
        return;
    }
    let about =
        Mat4::from_translation(pivot) * Mat4::from_quat(rotation) * Mat4::from_translation(-pivot);
    // Palettes are limited to `MAX_JOINTS`, so one 256-bit mask marks the subtree.
    let mut inside = [0_u64; super::MAX_JOINTS / 64];
    let mark = |mask: &mut [u64; super::MAX_JOINTS / 64], i: usize| mask[i / 64] |= 1 << (i % 64);
    let has = |mask: &[u64; super::MAX_JOINTS / 64], i: usize| mask[i / 64] & (1 << (i % 64)) != 0;
    mark(&mut inside, root);
    for index in root..joints.len().min(super::MAX_JOINTS) {
        let parent = joints[index].parent as usize;
        if index != root && parent < index && has(&inside, parent) {
            mark(&mut inside, index);
        }
        if has(&inside, index) {
            global[index] = about * global[index];
        }
    }
}
