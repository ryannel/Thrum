use glam::{Mat4, Vec3};

use super::{Clip, Skeleton, Skin};

/// Triangle inequality on local translations and spectral norm bounds on local scales.
/// Unit rotations preserve length, normalized nonnegative weights make a convex combination.
/// Extrema of linearly interpolated translations/scales are bounded by the sample extrema.
pub(super) fn radius(skeleton: &Skeleton, skin: &Skin, clips: &[Clip]) -> f32 {
    let joints = skeleton.joints();
    let mut reach: Vec<_> = joints
        .iter()
        .map(|j| {
            (
                Vec3::from(j.rest.translation).length(),
                Vec3::from(j.rest.scale).max_element(),
            )
        })
        .collect();
    for clip in clips {
        for frame in clip.samples().chunks_exact(joints.len()) {
            for (joint, local) in reach.iter_mut().zip(frame) {
                joint.0 = joint.0.max(Vec3::from(local.translation).length());
                joint.1 = joint.1.max(Vec3::from(local.scale).max_element());
            }
        }
    }
    for (index, joint) in joints.iter().enumerate().skip(1) {
        let (offset, scale) = reach[joint.parent as usize];
        reach[index] = (offset + scale * reach[index].0, scale * reach[index].1);
    }
    let inverse: Vec<_> = joints
        .iter()
        .map(|j| Mat4::from_cols_array_2d(&j.inverse_bind))
        .collect();
    let mut radius = 0.0_f32;
    for vertex in skin.vertices() {
        for (&weight, joint) in vertex.weights.iter().zip(vertex.joints) {
            if weight > 0.0 {
                let i = joint as usize;
                let local = inverse[i].transform_point3(Vec3::from(vertex.position));
                radius = radius.max(reach[i].0 + reach[i].1 * local.length());
            }
        }
    }
    // Cover rounding in the bound and the weighted sum in the vertex shader.
    radius * 1.0001 + 0.00001
}
