//! Each member of each bucket drawn on its own.

use super::{BucketRoute, MeshArena};
use crate::{
    error::RenderError,
    pick::{PickPass, Thing},
};

impl BucketRoute {
    /// Draw as [`Self::draw`] does in the forward pass, with a query for each row. `view` is a view
    /// group over the whole member list, and `slot_of` names the logical slot of a physical row, or
    /// none for one that cannot be on the pixel.
    pub(in crate::synthetic) fn draw_picked(
        &self,
        picked: &mut PickPass<'_, '_>,
        (view_group, view_offset): (&wgpu::BindGroup, u32),
        arena: &MeshArena,
        (orthographic, dry): (bool, bool),
        materials: Option<(
            &super::super::mesh_rows::material::RowMaterials,
            &wgpu::BindGroup,
        )>,
        slot_of: impl Fn(u32) -> Option<u32>,
    ) -> Result<(), RenderError> {
        use super::super::mesh_rows::material::RowMaterial;

        let pipelines = if dry {
            self.dry_forward.as_ref()
        } else {
            Some(&self.forward)
        }
        .ok_or(RenderError::GraphPassMismatch)?;
        let buffers = arena.buffers().ok_or(RenderError::GraphPassMismatch)?;
        picked
            .pass()
            .set_index_buffer(buffers.indices.slice(..), wgpu::IndexFormat::Uint32);
        for segment in self.segments() {
            let (indices, base) = &self.ranges[segment.key.mesh.row() as usize];
            if let Some((materials, default)) = materials {
                let binding = match materials.select(segment.key.mesh) {
                    RowMaterial::Loading => continue,
                    RowMaterial::Default => default,
                    RowMaterial::Bound(group) => group,
                };
                picked.pass().set_bind_group(2, binding, &[]);
            }
            let pipeline = &pipelines[segment.key.class.index()][usize::from(orthographic)];
            picked.pass().set_pipeline(pipeline);
            picked
                .pass()
                .set_bind_group(0, view_group, &[view_offset, segment.start * 4]);
            let members = &self.buckets.members()[segment.start as usize..];
            for (place, &row) in (0..segment.len).zip(members) {
                let Some(slot) = slot_of(row) else {
                    continue;
                };
                picked.thing(Thing::Instance(slot), |pass| {
                    pass.draw_indexed(indices.clone(), *base, place..place + 1);
                });
            }
        }
        Ok(())
    }
}
