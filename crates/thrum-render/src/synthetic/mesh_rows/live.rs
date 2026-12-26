//! Host-owned allocation, bounded recording and submit-only retirement.

use std::{collections::VecDeque, sync::Arc};

use super::{
    MeshRowError, MeshRowGeometry, MeshRowStatus, MeshRows, Publication, ROW_WRITE_BYTES,
    shelf::LiveShelf, space::Space,
};
use crate::synthetic::mesh_arena::{
    ArenaBuffers, ArenaLimits, MeshArena, MeshId, MeshRow, VERTEX_BYTES,
};
use crate::synthetic::raytrace::{MeshStructure, RayShape};

pub(super) struct Replacement {
    pub(super) id: MeshId,
    pub(super) geometry: MeshRowGeometry,
    pub(super) row: MeshRow,
    old: Option<MeshRow>,
    ray: Option<MeshStructure>,
    build_ray: bool,
    shape: Option<RayShape>,
}

impl Replacement {
    /// The geometry of the mesh `id`, whose first vertex and first index have these places in the arena.
    pub(super) fn new(
        id: MeshId,
        geometry: MeshRowGeometry,
        [base_vertex, first_index]: [u32; 2],
    ) -> Result<Self, MeshRowError> {
        let [vertex_count, index_count] = geometry.counts()?;
        Ok(Self {
            id,
            row: MeshRow {
                first_index,
                index_count,
                base_vertex,
                vertex_count,
                bounds: geometry.bounds,
                cast_width: geometry.cast_width,
            },
            geometry,
            old: None,
            ray: None,
            build_ray: false,
            shape: None,
        })
    }

    /// Write all of it and have its row draw it from this recording on.
    pub(super) fn show(
        &mut self,
        arena: &mut MeshArena,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<(), MeshRowError> {
        let buffers = arena.buffers().ok_or(MeshRowError::Capacity)?.clone();
        write_geometry(queue, &buffers, self, 0, u64::MAX)?;
        self.switch_in(arena, device)
    }

    /// Have its row draw what was written.
    fn switch_in(
        &mut self,
        arena: &mut MeshArena,
        device: &wgpu::Device,
    ) -> Result<(), MeshRowError> {
        arena.switch(self.id, self.row)?;
        if arena.ray_demand() {
            let structure = ray_structure(arena, device, self)?;
            arena.install_mesh_structure(self.id, structure);
        }
        if arena.ray_shapes().is_some() {
            arena.install_ray_shape(self.id, ray_shape(self));
        }
        Ok(())
    }
}

fn geometry_bytes(geometry: &MeshRowGeometry) -> u64 {
    (geometry.vertices.len() + geometry.indices.len()) as u64
}

/// Queue at most `budget` bytes of one row's vertices, then indices, after the
/// `skip` bytes already written, and return how many.
fn write_geometry(
    queue: &wgpu::Queue,
    buffers: &ArenaBuffers,
    replacement: &Replacement,
    skip: u64,
    budget: u64,
) -> Result<u64, MeshRowError> {
    let (geometry, row) = (&replacement.geometry, replacement.row);
    let mut offset = 0;
    let mut written = 0;
    for (bytes, buffer, destination) in [
        (
            &geometry.vertices,
            &buffers.vertices,
            u64::from(row.base_vertex) * VERTEX_BYTES,
        ),
        (
            &geometry.indices,
            &buffers.indices,
            u64::from(row.first_index) * 4,
        ),
    ] {
        let start = skip.saturating_sub(offset).min(bytes.len() as u64);
        let count = (bytes.len() as u64 - start).min(budget - written);
        if count != 0 {
            let range = usize::try_from(start).map_err(|_| MeshRowError::Capacity)?
                ..usize::try_from(start + count).map_err(|_| MeshRowError::Capacity)?;
            queue.write_buffer(buffer, destination + start, &bytes[range]);
            written += count;
        }
        offset += bytes.len() as u64;
    }
    Ok(written)
}

/// The row's ray structure, made once and built by the frame that needs it.
fn ray_structure(
    arena: &MeshArena,
    device: &wgpu::Device,
    replacement: &mut Replacement,
) -> Result<MeshStructure, MeshRowError> {
    if let Some(structure) = &replacement.ray {
        return Ok(structure.clone());
    }
    let mesh = &replacement.geometry.mesh;
    let normals = arena.ray_hit_normals().then(|| {
        let positions: Vec<[f32; 3]> = mesh.vertices.iter().map(|vertex| vertex.position).collect();
        crate::synthetic::raytrace::RayNormals::from_triangles(&positions, &mesh.indices)
    });
    let structure = MeshStructure::new_with_normals(device, replacement.row, normals)
        .map_err(|_| MeshRowError::Capacity)?;
    Ok(replacement.ray.insert(structure).clone())
}

/// The row's shape for a shader's rays, made once.
fn ray_shape(replacement: &mut Replacement) -> RayShape {
    let mesh = &replacement.geometry.mesh;
    let shape = replacement.shape.get_or_insert_with(|| {
        let positions: Vec<_> = mesh.vertices.iter().map(|vertex| vertex.position).collect();
        RayShape::from_triangles(&positions, &mesh.indices)
    });
    shape.clone()
}

pub(in crate::synthetic) struct LiveRows {
    current: Vec<Arc<crate::synthetic::SyntheticMesh>>,
    updates: MeshRows,
    vertices: Space,
    indices: Space,
    limits: ArenaLimits,
    generation: Option<u64>,
    serial: Option<u64>,
    rows: Vec<Replacement>,
    cursor: u64,
    recorded: u64,
    switching: bool,
    additions: Additions,
    shelf: Option<LiveShelf>,
}

/// Meshes on their way into spare rows, first come first served. Nothing drew
/// those rows before, so each switches in with the write that completes it.
#[derive(Default)]
struct Additions {
    /// One per queued mesh, or `None` for one the arena had no room for.
    rows: VecDeque<Option<Replacement>>,
    /// Bytes of the first mesh that earlier frames submitted.
    cursor: u64,
    /// This recording's bytes, and how many meshes from the front it finished.
    recorded: u64,
    finished: usize,
    /// Bytes of the first unfinished mesh, once this recording is submitted.
    next_cursor: u64,
}

impl LiveRows {
    pub(in crate::synthetic) fn same_reader(&self, other: &Self) -> bool {
        self.updates == other.updates
    }

    pub(in crate::synthetic) fn same_geometry(&self, other: &Self) -> bool {
        self.same_reader(other)
            && self.current.len() == other.current.len()
            && self
                .current
                .iter()
                .zip(&other.current)
                .all(|(a, b)| Arc::ptr_eq(a, b))
    }

    pub(in crate::synthetic) fn observe(&self, arena: &MeshArena, elapsed: std::time::Duration) {
        if let Some(mut state) = self.updates.state() {
            let report = &mut state.report;
            let written = self.recorded + self.additions.recorded;
            report.last_write_bytes = written;
            report.max_write_bytes = report.max_write_bytes.max(written);
            report.high_water = [self.vertices.end, self.indices.end];
            report.reserved_bytes = arena
                .buffers()
                .map_or(0, |gpu| gpu.vertices.size() + gpu.indices.size());
            let times = if written == 0 {
                &mut report.steady_times
            } else {
                &mut report.write_times
            };
            if times.len() < 1024 {
                times.push(elapsed);
            }
        }
    }
    pub(in crate::synthetic) fn new(updates: MeshRows, arena: &mut MeshArena) -> Self {
        updates.fix_places(arena.selected_count());
        let (vertices, indices, limits) = arena.extents();
        let shelf = LiveShelf::new(&updates, [vertices, indices]);
        let [vertices, indices] = shelf.as_ref().map_or([vertices, indices], LiveShelf::end);
        Self {
            current: arena.take_geometry(),
            updates,
            vertices: Space::up_to(vertices),
            indices: Space::up_to(indices),
            shelf,
            limits,
            generation: None,
            serial: None,
            rows: Vec::new(),
            cursor: 0,
            recorded: 0,
            switching: false,
            additions: Additions::default(),
        }
    }

    pub(super) fn reader(&self) -> &MeshRows {
        &self.updates
    }

    pub(super) fn switching(&self) -> bool {
        self.switching
    }

    /// The rows of the arena that this recording gave other geometry.
    pub(super) fn switched(&self) -> std::collections::BTreeSet<MeshId> {
        let published = self.rows.iter().filter(|_| self.switching);
        published.chain(self.arrived()).map(|row| row.id).collect()
    }

    /// The meshes that this recording was the first to draw, or to draw again in another's place.
    fn arrived(&self) -> impl Iterator<Item = &Replacement> {
        let added = self.additions.rows.iter().take(self.additions.finished);
        let shelved = self.shelf.iter().flat_map(LiveShelf::written);
        added.flatten().chain(shelved)
    }

    fn retire(&mut self, row: MeshRow) {
        self.vertices.release(row.base_vertex, row.vertex_count);
        self.indices.release(row.first_index, row.index_count);
    }

    fn abandon(&mut self) {
        for replacement in std::mem::take(&mut self.rows) {
            self.retire(replacement.row);
        }
        self.cursor = 0;
        self.recorded = 0;
    }

    fn allocate(
        &mut self,
        arena: &MeshArena,
        index: usize,
        geometry: MeshRowGeometry,
    ) -> Result<Replacement, MeshRowError> {
        let id = MeshId::selected(index)?;
        if arena.row(id).is_none() {
            return Err(MeshRowError::UnknownMesh);
        }
        let [vertex_count, index_count] = geometry.counts()?;
        let base_vertex = self.vertices.take(vertex_count, self.limits.vertices)?;
        let first_index = match self.indices.take(index_count, self.limits.indices) {
            Ok(index) => index,
            Err(error) => {
                self.vertices.release(base_vertex, vertex_count);
                return Err(error);
            }
        };
        Replacement::new(id, geometry, [base_vertex, first_index])
    }

    /// Take space for a new publication's changed rows. A refusal names its row
    /// and releases whatever the publication had taken.
    pub(super) fn admit(&mut self, arena: &MeshArena, publication: &mut Publication) -> bool {
        self.abandon();
        self.serial = Some(publication.serial);
        self.generation = Some(publication.generation);
        for (index, geometry) in &publication.rows {
            if self
                .current
                .get(*index)
                .is_some_and(|current| Arc::ptr_eq(current, &geometry.mesh))
            {
                continue;
            }
            let reason = match self.allocate(arena, *index, geometry.clone()) {
                Ok(row) => {
                    self.rows.push(row);
                    continue;
                }
                Err(error) => error,
            };
            self.abandon();
            publication.status = MeshRowStatus::Refused {
                row: *index,
                reason,
            };
            return false;
        }
        true
    }

    /// Record this frame's writes and switches, and return whether a published
    /// replacement switched: what a row already drew has changed.
    pub(in crate::synthetic) fn record(
        &mut self,
        arena: &mut MeshArena,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<bool, MeshRowError> {
        let switched = self.record_publication(arena, device, queue)?;
        self.record_additions(arena, device, queue)?;
        if let Some(shelf) = &mut self.shelf {
            shelf.record(&self.updates, arena, device, queue)?;
        }
        Ok(switched)
    }

    /// Write added meshes within what the publication left of this frame's
    /// bytes. A discarded frame's additions are written again by the next.
    fn record_additions(
        &mut self,
        arena: &mut MeshArena,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<(), MeshRowError> {
        self.additions.recorded = 0;
        self.additions.finished = 0;
        self.additions.next_cursor = 0;
        let updates = self.updates.clone();
        let mut state = updates.state().ok_or(MeshRowError::UnknownMesh)?;
        let first = state.current.len();
        for place in self.additions.rows.len()..state.added.len() {
            let added = &mut state.added[place];
            let row = self
                .allocate(arena, first + place, added.geometry.clone())
                .ok();
            added.refused = row.is_none();
            self.additions.rows.push_back(row);
        }
        drop(state);
        let buffers = arena.buffers().ok_or(MeshRowError::Capacity)?.clone();
        let mut submitted = self.additions.cursor;
        for addition in &mut self.additions.rows {
            if let Some(addition) = addition {
                let budget = ROW_WRITE_BYTES - self.recorded - self.additions.recorded;
                let written = write_geometry(queue, &buffers, addition, submitted, budget)?;
                self.additions.recorded += written;
                if submitted + written < geometry_bytes(&addition.geometry) {
                    self.additions.next_cursor = submitted + written;
                    break;
                }
                addition.switch_in(arena, device)?;
            }
            submitted = 0;
            self.additions.finished += 1;
        }
        Ok(())
    }

    /// Replay discarded writes. Cursor and retirement change only in submitted.
    fn record_publication(
        &mut self,
        arena: &mut MeshArena,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<bool, MeshRowError> {
        self.recorded = 0;
        self.switching = false;
        for row in &mut self.rows {
            row.build_ray = false;
        }
        let updates = self.updates.clone();
        let mut state = updates.state().ok_or(MeshRowError::UnknownMesh)?;
        let Some(publication) = state.pending.as_mut() else {
            self.abandon();
            self.generation = None;
            return Ok(false);
        };
        if publication.status == MeshRowStatus::Committed {
            return Ok(false);
        }
        if self.serial != Some(publication.serial) && !self.admit(arena, publication) {
            return Ok(false);
        }
        if matches!(publication.status, MeshRowStatus::Refused { .. }) {
            return Ok(false);
        }
        if publication.offered {
            for replacement in &mut self.rows {
                let old = arena.switch(replacement.id, replacement.row)?;
                replacement.old.get_or_insert(old);
                if let Some(structure) = replacement.ray.take() {
                    arena.install_mesh_structure(replacement.id, structure);
                }
                if arena.ray_shapes().is_some() {
                    arena.install_ray_shape(replacement.id, ray_shape(replacement));
                }
            }
            self.switching = true;
            return Ok(true);
        }
        let buffers = arena.buffers().ok_or(MeshRowError::Capacity)?;
        let mut offset = 0;
        for replacement in &mut self.rows {
            let before = self.cursor.saturating_sub(offset);
            let budget = ROW_WRITE_BYTES - self.recorded;
            self.recorded += write_geometry(queue, buffers, replacement, before, budget)?;
            offset += geometry_bytes(&replacement.geometry);
            if self.cursor < offset && self.cursor + self.recorded >= offset {
                if arena.ray_demand() {
                    ray_structure(arena, device, replacement)?;
                    replacement.build_ray = true;
                }
                if arena.ray_shapes().is_some() {
                    ray_shape(replacement);
                }
            }
        }
        Ok(false)
    }

    pub(in crate::synthetic) fn pending_ray_builds(&self) -> impl Iterator<Item = &MeshStructure> {
        self.rows
            .iter()
            .filter(|row| row.build_ray)
            .chain(self.arrived())
            .filter_map(|row| row.ray.as_ref())
    }

    pub(in crate::synthetic) fn submitted(&mut self) {
        self.submitted_publication();
        self.submitted_additions();
        if let Some(shelf) = &mut self.shelf {
            shelf.submitted();
        }
    }

    fn submitted_additions(&mut self) {
        let updates = self.updates.clone();
        let Some(mut state) = updates.state() else {
            return;
        };
        state.report.submitted_bytes += std::mem::take(&mut self.additions.recorded);
        for _ in 0..std::mem::take(&mut self.additions.finished) {
            self.additions.rows.pop_front();
            let Some(added) = state.added.pop_front() else {
                break;
            };
            // A refused mesh keeps its place, empty, so later indices hold.
            let mesh = if added.refused {
                let row = state.current.len();
                state.refused.push(row);
                Arc::new(crate::synthetic::SyntheticMesh {
                    vertices: Vec::new(),
                    indices: Vec::new(),
                })
            } else {
                added.geometry.mesh
            };
            state.current.push(Arc::clone(&mesh));
            self.current.push(mesh);
        }
        self.additions.cursor = std::mem::take(&mut self.additions.next_cursor);
    }

    fn submitted_publication(&mut self) {
        let updates = self.updates.clone();
        let Some(mut state) = updates.state() else {
            return;
        };
        if state
            .pending
            .as_ref()
            .is_some_and(|p| Some(p.serial) == self.serial)
        {
            state.report.submitted_bytes += self.recorded;
        }
        let Some(publication) = state
            .pending
            .as_mut()
            .filter(|p| Some(p.serial) == self.serial)
        else {
            return;
        };
        if self.switching {
            publication.status = MeshRowStatus::Committed;
            let changes = publication.rows.clone();
            let identity = publication.identity;
            publication.base_colours = None;
            state.identity = identity;
            state.report.generation = self.generation;
            for row in std::mem::take(&mut self.rows) {
                if let Some(old) = row.old {
                    self.retire(old);
                }
            }
            for (index, geometry) in changes {
                state.refused.retain(|&row| row != index);
                state.current[index] = Arc::clone(&geometry.mesh);
                self.current[index] = Arc::clone(&geometry.mesh);
            }
        } else if publication.status == MeshRowStatus::Writing {
            self.cursor += std::mem::take(&mut self.recorded);
            let total: u64 = self
                .rows
                .iter()
                .map(|r| (r.geometry.vertices.len() + r.geometry.indices.len()) as u64)
                .sum();
            if self.cursor == total {
                publication.status = MeshRowStatus::Ready;
            }
        }
        self.switching = false;
    }
}
