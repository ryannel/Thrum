//! History confidence for a still planar mirror in the main view.
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3, Vec4};
use thrum_render::contribution::ContributionFrame;

use super::super::{BODY_CAPACITY, OpticsBodies};
use crate::underwater::history::HullHistory;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct History {
    // The projected hull count and whether water motion agrees with the mirror.
    state: [u32; 4],
    hulls: [[f32; 4]; BODY_CAPACITY],
}

impl History {
    pub(super) fn project(
        frame: &ContributionFrame,
        opaque: &OpticsBodies,
        level: f32,
        mirror_extent: [u32; 2],
    ) -> Self {
        let mut history = Self::zeroed();
        history.state[1] = 1;
        let mut hulls = [HullHistory::zeroed(); BODY_CAPACITY];
        let count = opaque.copy_hull_history(&mut hulls);
        let view_proj = Mat4::from_cols_array_2d(&frame.view_proj);
        let extent = Vec2::new(frame.render_extent[0] as f32, frame.render_extent[1] as f32);
        let mirror = Vec2::new(mirror_extent[0] as f32, mirror_extent[1] as f32);
        // Include the mirror's bilinear footprint and the main reconstruction taps.
        let pad = 2.0 * super::VIEW_MARGIN * extent / mirror + 1.0;
        for hull in &hulls[..count as usize] {
            if let Some(rect) = project_hull(view_proj, extent, pad, level, hull) {
                history.hulls[history.state[0] as usize] = rect;
                history.state[0] += 1;
            }
        }
        history
    }
}

fn project_hull(
    view_proj: Mat4,
    extent: Vec2,
    pad: Vec2,
    level: f32,
    hull: &HullHistory,
) -> Option<[f32; 4]> {
    let low = Vec4::from_array(hull.low).truncate();
    let high = Vec4::from_array(hull.high).truncate();
    let before = Mat4::from_cols_array_2d(&hull.before_from_world);
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    let mut behind = false;
    for corner in 0..8 {
        let point = Vec3::from_array(std::array::from_fn(|axis| {
            if corner & (1 << axis) == 0 {
                low[axis]
            } else {
                high[axis]
            }
        }));
        for mut point in [point, before.transform_point3(point)] {
            // The virtual geometry below the plane is what the main camera sees.
            point.y = 2.0 * level - point.y;
            let clip = view_proj * point.extend(1.0);
            if clip.w <= 0.0 {
                behind = true;
            } else {
                let pixel =
                    (clip.truncate().truncate() / clip.w * Vec2::new(0.5, -0.5) + 0.5) * extent;
                min = min.min(pixel);
                max = max.max(pixel);
            }
        }
    }
    if !min.is_finite() {
        return None;
    }
    // A crossing of the eye plane has no finite conservative rectangle.
    if behind {
        return Some([0.0, 0.0, extent.x, extent.y]);
    }
    min = (min - pad).max(Vec2::ZERO);
    max = (max + pad).min(extent);
    min.cmplt(max).all().then_some([min.x, min.y, max.x, max.y])
}

#[cfg(test)]
mod tests {
    use super::super::{MirrorInputs, STATE_BYTES, records};
    use super::*;
    use thrum_render::contribution::SecondaryView;

    #[test]
    fn history_input_layout_matches_shader() {
        let source = SecondaryView::record_wgsl().to_owned() + &records();
        let module = wgpu::naga::front::wgsl::parse_str(&source).expect("mirror records WGSL");
        let layout = |name| {
            let (_, ty) = module
                .types
                .iter()
                .find(|(_, ty)| ty.name.as_deref() == Some(name))
                .expect("mirror record");
            let wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else {
                panic!("mirror record must be a struct");
            };
            (
                u64::from(*span),
                members
                    .iter()
                    .map(|member| member.offset as usize)
                    .collect::<Vec<_>>(),
            )
        };
        let (size, offsets) = layout("WaterMirrors");
        assert_eq!(size, STATE_BYTES);
        assert_eq!(
            offsets,
            [
                std::mem::offset_of!(MirrorInputs, levels),
                std::mem::offset_of!(MirrorInputs, hollows),
                std::mem::offset_of!(MirrorInputs, history),
                size_of::<MirrorInputs>(),
            ]
        );
        let (size, offsets) = layout("MirrorHistory");
        assert_eq!(size, size_of::<History>() as u64);
        assert_eq!(
            offsets,
            [
                std::mem::offset_of!(History, state),
                std::mem::offset_of!(History, hulls),
            ]
        );
    }
}
