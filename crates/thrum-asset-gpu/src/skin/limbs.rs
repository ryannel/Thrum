//! How far a skin moves between two poses, from the joints alone.

use glam::{Mat4, Vec3};
use thrum_asset::animation::SkinVertex;

/// For each joint, a ball round the vertices it moves, in the space the skin was bound in.
pub(crate) struct Limbs(Vec<(Vec3, f32)>);

impl Limbs {
    pub(crate) fn of(vertices: &[SkinVertex]) -> Self {
        let mut boxes = Vec::new();
        for vertex in vertices {
            let at = Vec3::from(vertex.position);
            for (joint, _) in vertex
                .joints
                .into_iter()
                .zip(vertex.weights)
                .filter(|&(_, weight)| weight > 0.0)
            {
                let joint = joint as usize;
                if boxes.len() <= joint {
                    boxes.resize(joint + 1, (Vec3::INFINITY, Vec3::NEG_INFINITY));
                }
                let (low, high) = &mut boxes[joint];
                *low = low.min(at);
                *high = high.max(at);
            }
        }
        Self(
            boxes
                .into_iter()
                .map(|(low, high)| {
                    if low.cmple(high).all() {
                        ((low + high) / 2.0, (high - low).length() / 2.0)
                    } else {
                        (Vec3::ZERO, -1.0)
                    }
                })
                .collect(),
        )
    }

    /// At least as far as any vertex moved between two poses, each a matrix for every joint from
    /// the space the skin was bound in to the world.
    pub(crate) fn moved(
        &self,
        before: impl Iterator<Item = Mat4>,
        now: impl Iterator<Item = Mat4>,
    ) -> f32 {
        self.0
            .iter()
            .zip(before.zip(now))
            .filter(|((_, radius), _)| *radius >= 0.0)
            .map(|(&(centre, radius), (before, now))| {
                let by = now - before;
                let turned = [by.x_axis, by.y_axis, by.z_axis]
                    .map(|axis| axis.truncate().length_squared())
                    .iter()
                    .sum::<f32>()
                    .sqrt();
                by.transform_point3(centre).length() + turned * radius
            })
            .fold(0.0, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limb_moves_as_far_as_its_farthest_vertex() {
        // An arm a metre long that hangs from its joint at 1.5 m.
        let limbs = Limbs(vec![(Vec3::new(0.0, 1.0, 0.0), 0.5), (Vec3::ZERO, -1.0)]);
        let swing = |angle: f32| {
            let joint = Vec3::new(0.0, 1.5, 0.0);
            Mat4::from_translation(joint)
                * Mat4::from_rotation_x(angle)
                * Mat4::from_translation(-joint)
        };
        let far = Mat4::from_translation(Vec3::splat(9.0));
        let moved = |a: Mat4, b: Mat4| limbs.moved([a, far].into_iter(), [b, a].into_iter());
        assert_eq!(
            moved(swing(0.3), swing(0.3)),
            0.0,
            "an unused joint counts for nothing"
        );
        let hand = Vec3::new(0.0, 0.5, 0.0);
        let truth = swing(0.3)
            .transform_point3(hand)
            .distance(swing(0.4).transform_point3(hand));
        let bound = moved(swing(0.3), swing(0.4));
        assert!(bound >= truth && bound < 1.5 * truth, "{bound} for {truth}");
    }
}
