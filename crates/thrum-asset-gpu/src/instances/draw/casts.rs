//! What a list of copies tells the Sun's maps.

use glam::{Mat4, Vec4};
use thrum_render::contribution::CasterChanges;

use super::{Geometry, JOINT_ROWS, Row, Seen, State, Stood, Was};

/// Past this many posed copies the limbs of each are not measured. The maps near the camera are
/// drawn again in every picture of such a crowd, and the far ones ask only roughly how far it went.
const MEASURED: usize = 64;
/// How far a limb goes in one picture at the most, in radii of its skin.
const LIMB: f32 = 0.08;

impl State {
    /// Every copy that does not cast where the last submitted frame had it.
    pub(super) fn caster_changes(&self, changes: &mut CasterChanges) {
        let posed = |copy: &&Was| copy.cast.is_some() && matches!(copy.stood, Stood::Posed(_));
        let crowd = self.now.copies.values().filter(posed).count() > MEASURED;
        for (key, now) in &self.now.copies {
            let before = self.before.copies.get(key);
            let was = before.and_then(|before| before.cast);
            match (before, was, now.cast) {
                (Some(before), Some(was), Some(is))
                    if !self.astray && before.life == now.life && before.model == now.model =>
                {
                    changes.moved(was.union(is), self.moved(before, now, crowd));
                }
                (_, was, is) => {
                    for bounds in was.into_iter().chain(is) {
                        changes.replaced(bounds);
                    }
                }
            }
        }
        for (key, before) in &self.before.copies {
            if let Some(bounds) = before.cast
                && !self.now.copies.contains_key(key)
            {
                changes.replaced(bounds);
            }
        }
    }

    /// At least as far as any vertex of a copy moved, in metres.
    fn moved(&self, before: &Was, now: &Was, crowd: bool) -> f32 {
        let model = |was: &Was| affine(&was.transform);
        let (then, at) = (model(before), model(now));
        let Some([still, moving]) = self.shapes.get(now.model) else {
            return f32::INFINITY;
        };
        match (before.stood, now.stood) {
            (Stood::Rest, Stood::Rest) => {
                if before.transform == now.transform {
                    return 0.0;
                }
                let Some(Geometry::Still(mesh)) = still.as_ref().map(|shape| &shape.geometry)
                else {
                    return f32::INFINITY;
                };
                mesh.caster_box.map_or(f32::INFINITY, |(low, high)| {
                    let by = at - then;
                    let (centre, half) = ((low + high) / 2.0, (high - low) / 2.0);
                    by.transform_point3(centre).length()
                        + (by.x_axis * half.x).length()
                        + (by.y_axis * half.y).length()
                        + (by.z_axis * half.z).length()
                })
            }
            (Stood::Posed(first), Stood::Posed(second)) => {
                let Some(Geometry::Moving(skin)) = moving.as_ref().map(|shape| &shape.geometry)
                else {
                    return f32::INFINITY;
                };
                if crowd {
                    let by = at - then;
                    let turned = by.x_axis.length() + by.y_axis.length() + by.z_axis.length();
                    let limb = LIMB * at.x_axis.length();
                    let radius = skin.product.radius();
                    return by.w_axis.truncate().length() + (turned + limb) * radius;
                }
                let joints = |seen: &Seen, first: u32, model: Mat4| {
                    let joints = seen.poses.get(first as usize..).unwrap_or(&[]);
                    let joints = joints.as_chunks::<JOINT_ROWS>().0.to_vec();
                    joints.into_iter().map(move |joint| model * affine(&joint))
                };
                skin.limbs.moved(
                    joints(&self.before, first, then),
                    joints(&self.now, second, at),
                )
            }
            _ => f32::INFINITY,
        }
    }
}

fn affine(rows: &[Row; 3]) -> Mat4 {
    let [x, y, z] = rows.map(Vec4::from_array);
    Mat4::from_cols(x, y, z, Vec4::W).transpose()
}
