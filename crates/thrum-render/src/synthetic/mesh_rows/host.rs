//! Row recording and ownership transfer at the frame host's publication barrier.

use std::collections::BTreeSet;

use super::super::{
    PreparedSynthetic, RenderError, camera_culling,
    mesh_arena::{MeshArena, MeshId},
};

impl PreparedSynthetic {
    pub(crate) fn record_mesh_rows(&mut self, queue: &wgpu::Queue) -> Result<bool, RenderError> {
        let Some(rows) = self.row_updates.as_mut() else {
            return Ok(false);
        };
        let start = crate::runtime::Instant::now();
        let switched = rows
            .record(&mut self.mesh_arena, self.capabilities.device(), queue)
            .map_err(RenderError::Arena)?;
        rows.observe(&self.mesh_arena, start.elapsed());
        if let Some(materials) = &mut self.row_materials {
            materials.record(
                rows,
                self.capabilities.device(),
                &self.surface.material_layout,
            );
        }
        // A colour-only switch still resets history, but its instance table
        // and visibility/caster geometry are already current.
        let switches = rows.switched();
        if !switches.is_empty() {
            self.refresh_mesh_rows(queue, &switches)?;
        }
        Ok(switched)
    }

    fn refresh_mesh_rows(
        &mut self,
        queue: &wgpu::Queue,
        switches: &BTreeSet<MeshId>,
    ) -> Result<(), RenderError> {
        let mut reshaped = Vec::new();
        if let (Some(shadow), Some(route)) = (&self.shadow, &self.bucket_route) {
            reshaped = route.slots_that_draw(switches);
            let rows = self.caster_rows();
            let mut kept = shadow.kept();
            for &slot in &reshaped {
                kept.note(slot, &rows, true);
            }
        }
        Self::refresh_mesh_records(
            &self.mesh_arena,
            queue,
            &mut self.bucket_route,
            &mut self.caster_boxes,
            self.visibility.as_ref(),
            self.caster_culling.as_ref().map(|(culling, _)| culling),
            &self.secondary,
        )?;
        self.instance_upload
            .refresh_cast_widths(queue, self.caster_boxes.as_deref());
        if let Some(shadow) = &self.shadow {
            let rows = self.caster_rows();
            let mut kept = shadow.kept();
            for &slot in &reshaped {
                kept.follow(slot, &rows);
            }
        }
        Ok(())
    }

    fn refresh_mesh_records(
        arena: &MeshArena,
        queue: &wgpu::Queue,
        route: &mut Option<super::super::mesh_route::BucketRoute>,
        boxes: &mut Option<Vec<super::super::CasterBox>>,
        visibility: Option<&crate::visibility::VisibilityPrepared>,
        caster_culling: Option<&super::super::CasterCulling>,
        secondary: &[super::super::secondary::SecondaryPrepared],
    ) -> Result<(), RenderError> {
        if let Some(route) = route {
            *boxes = Some(route.refresh_rows(arena)?);
        }
        let records = camera_culling::mesh_records(arena)?;
        if let Some(visibility) = visibility {
            visibility.update_meshes(queue, &records);
        }
        if let Some(culling) = caster_culling {
            culling.update_meshes(queue, &records);
        }
        for slot in secondary {
            slot.update_caster_meshes(queue, &records);
        }
        Ok(())
    }

    /// Bind the candidate against the accepted arena, keeping the arena and its
    /// upload cursor with the current owner until the publication barrier.
    pub(crate) fn stage_mesh_rows(
        &mut self,
        previous: &Self,
        queue: &wgpu::Queue,
    ) -> Result<bool, RenderError> {
        if self.key.device_generation != previous.key.device_generation
            || !self
                .row_updates
                .as_ref()
                .zip(previous.row_updates.as_ref())
                .is_some_and(|(next, old)| next.same_reader(old))
        {
            return Ok(false);
        }
        if let Some((next, old)) = self
            .row_materials
            .as_mut()
            .zip(previous.row_materials.as_ref())
        {
            next.inherit(
                old,
                self.capabilities.device(),
                &self.surface.material_layout,
            );
        }
        if !self.mesh_arena.traced_alike(&previous.mesh_arena) {
            return Ok(false);
        }
        Self::refresh_mesh_records(
            &previous.mesh_arena,
            queue,
            &mut self.bucket_route,
            &mut self.caster_boxes,
            self.visibility.as_ref(),
            self.caster_culling.as_ref().map(|(culling, _)| culling),
            &self.secondary,
        )?;
        self.instance_upload
            .refresh_cast_widths(queue, self.caster_boxes.as_deref());
        self.history.rebind_mesh_vertices(
            self.capabilities.device(),
            self.instance_upload.buffer(),
            &previous
                .mesh_arena
                .buffers()
                .ok_or(RenderError::MissingMeshBuffers)?
                .vertices,
        );
        Ok(true)
    }

    /// Transfer the borrowed arena and live row state after all checks pass.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn commit_mesh_rows(&mut self, previous: &mut Self) {
        std::mem::swap(&mut self.mesh_arena, &mut previous.mesh_arena);
        std::mem::swap(&mut self.row_updates, &mut previous.row_updates);
    }

    /// A different device cannot inherit buffers. Reject a recovery candidate
    /// whose CPU row snapshot predates a commit on the still-active host.
    pub(crate) fn has_current_mesh_rows(&self, previous: &Self) -> bool {
        match (&self.row_updates, &previous.row_updates) {
            (Some(next), Some(old)) => next.same_geometry(old),
            (None, None) => true,
            _ => false,
        }
    }

    /// A detached visual candidate can borrow the live arena on the same ray
    /// route. A different route needs its own up-to-date geometry snapshot.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn can_refresh_mesh_rows(&self, previous: &Self) -> bool {
        self.mesh_arena.traced_alike(&previous.mesh_arena) || self.has_current_mesh_rows(previous)
    }

    pub(crate) fn mesh_row_publication(&self) -> Option<super::RowPublicationIdentity> {
        self.row_updates.as_ref()?.reader().identity()
    }

    pub(crate) fn submit_mesh_rows(&mut self) {
        if let Some(materials) = &mut self.row_materials {
            materials.submitted();
        }
        if let Some(rows) = self.row_updates.as_mut() {
            rows.submitted();
        }
    }
}
