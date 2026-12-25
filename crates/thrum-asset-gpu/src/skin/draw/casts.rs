//! What a skin tells the Sun's maps: where the last submitted picture cast it, and how far it has
//! moved since.

use glam::{Mat4, Vec3};
use thrum_render::contribution::{CasterChanges, ShadowBounds, SunLayerKey};

use super::{Instance, PoseKey, far};

/// How far a limb travels in one cycle of a gait, in radii of the skin.
const STRIDE: f32 = 3.0;

/// A skin as the last submitted picture cast it.
#[derive(Default)]
pub(super) struct Cast {
    bounds: Option<ShadowBounds>,
    /// Whether the cascades had it, and not the height map alone.
    near: bool,
    model: Mat4,
    pose: Option<PoseKey>,
    palette: Vec<Mat4>,
    far: Option<far::Record>,
}

impl Instance {
    /// Whether this picture casts it into the main view's cascades.
    fn casts_near(&self) -> bool {
        !self.placement.tiers
            || self
                .requests
                .borrow()
                .casts_any(|key| matches!(key, SunLayerKey::Cascade { slot: None, .. }))
    }

    pub(crate) fn caster_changes(&self, changes: &mut CasterChanges) {
        let before = self.cast.borrow();
        let (was, now) = match (before.bounds, self.caster.get()) {
            (Some(was), Some(now)) if before.near == self.casts_near() => (was, now),
            (was, now) => {
                for bounds in was.into_iter().chain(now) {
                    changes.replaced(bounds);
                }
                return;
            }
        };
        let bounds = was.union(now);
        let poses = self.poses.borrow();
        let radius = self.resident.product.radius();
        let whole = |a: Mat4, b: Mat4| {
            let by = b - a;
            let turned = by.x_axis.length() + by.y_axis.length() + by.z_axis.length();
            by.w_axis.truncate().length() + turned * radius
        };
        match (before.far, self.far.get()) {
            (None, None) => {
                if before.pose == poses.current.key && before.model == poses.current_model {
                    return;
                }
                let world = |model: Mat4, palette: &[Mat4]| {
                    palette.iter().map(move |joint| model * *joint).collect()
                };
                let then: Vec<_> = world(before.model, &before.palette);
                let now: Vec<_> = world(poses.current_model, &poses.current.palette);
                let moved = self
                    .resident
                    .limbs()
                    .moved(then.into_iter(), now.into_iter());
                changes.moved(bounds, moved);
            }
            (Some(then), Some(now)) => {
                let model = |record: &far::Record| Mat4::from_cols_array_2d(&record.model);
                let phase = (now.phase - then.phase).abs().fract();
                let stride = if then.clip == now.clip {
                    phase.min(1.0 - phase) * STRIDE
                } else {
                    1.0
                };
                let scale = Vec3::from(now.model[0].first_chunk::<3>().map_or([1.0; 3], |x| *x));
                let moved = whole(model(&then), model(&now)) + stride * radius * scale.length();
                changes.moved(bounds, moved);
            }
            (None, Some(_)) | (Some(_), None) => changes.other_detail(bounds),
        }
    }

    pub(super) fn commit_cast(&self) {
        let mut cast = self.cast.borrow_mut();
        let cast = &mut *cast;
        cast.bounds = self.caster.get();
        if cast.bounds.is_none() {
            return;
        }
        cast.near = self.casts_near();
        cast.far = self.far.get();
        if cast.far.is_some() {
            return;
        }
        let poses = self.poses.borrow();
        if cast.pose != poses.current.key {
            cast.palette.clone_from(&poses.current.palette);
            cast.pose = poses.current.key;
        }
        cast.model = poses.current_model;
    }
}
