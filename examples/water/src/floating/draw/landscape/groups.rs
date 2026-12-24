//! Keep the survey and silhouettes identical across the main, mirrored
//! and shadow views. Partition only indices once, then coalesce adjacent
//! visible ranges. Each view has its own clip volume.
use super::super::Vertex;
use super::{ShadowBounds, Vec3};
use std::ops::Range;

pub(super) struct Group {
    pub geometry: Range<u32>,
    pub instances: Range<u32>,
    pub bounds: ShadowBounds,
    /// Metres the tallest tip moves for one unit of bend. Zero for what stands still.
    pub sway: f32,
}

// Spatial ordering keeps a range local when the mesh builder
// visits trees and stones in deterministic scatter order.
pub(super) fn groups(vertices: &[Vertex], indices: &mut [u32]) -> Vec<Group> {
    let position = |i: u32| Vec3::from_array(vertices[i as usize].position);
    let (faces, []) = indices.as_chunks_mut::<3>() else {
        unreachable!("triangle list");
    };
    let mut groups = Vec::new();
    partition(faces, 0, &position, &mut groups);
    groups
}

fn partition(
    triangles: &mut [[u32; 3]],
    start: u32,
    at: &impl Fn(u32) -> Vec3,
    out: &mut Vec<Group>,
) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &corner in triangles.iter().flatten() {
        let p = at(corner);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let count = u32::try_from(triangles.len() * 3).expect("bounded shore");
    if triangles.len() <= 384 {
        let bounds = ShadowBounds::new(lo.to_array(), hi.to_array()).expect("finite shore");
        out.push(Group {
            geometry: start..start + count,
            instances: 0..1,
            bounds,
            sway: 0.0,
        });
        return;
    }
    let extent = hi - lo;
    let dim = if extent.x >= extent.y && extent.x >= extent.z {
        0
    } else if extent.y > extent.z {
        1
    } else {
        2
    };
    let centre = |t: &[u32; 3]| at(t[0])[dim] + at(t[1])[dim] + at(t[2])[dim];
    let mid = triangles.len() / 2;
    triangles.select_nth_unstable_by(mid, |a, b| centre(a).total_cmp(&centre(b)));
    let (a, b) = triangles.split_at_mut(mid);
    partition(a, start, at, out);
    partition(
        b,
        start + u32::try_from(3 * mid).expect("bounded shore"),
        at,
        out,
    );
}

pub(super) fn draw(
    groups: &[Group],
    pass: &mut wgpu::RenderPass<'_>,
    visible: impl Fn(&Group) -> bool,
) {
    let mut geometry = 0..0;
    let mut instances = 0..0;
    for g in groups.iter().filter(|g| visible(g)) {
        if g.instances == instances && geometry.end == g.geometry.start {
            geometry.end = g.geometry.end;
        } else if g.geometry == geometry && instances.end == g.instances.start {
            instances.end = g.instances.end;
        } else {
            if !geometry.is_empty() {
                pass.draw_indexed(geometry, 0, instances);
            }
            geometry = g.geometry.clone();
            instances = g.instances.clone();
        }
    }
    if !geometry.is_empty() {
        pass.draw_indexed(geometry, 0, instances);
    }
}
