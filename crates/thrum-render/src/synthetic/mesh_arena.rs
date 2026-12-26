//! Synthetic mesh arena (G3c M3b).
//!
//! One vertex array and one index array hold every synthetic mesh. A
//! [`MeshId`] names a row giving the mesh's index range, base vertex and local
//! bounds. Identity rules:
//! - a `MeshId` never changes once allocated;
//! - preparation uploads the initial geometry. An opted-in live row route writes
//!   replacements into unused space, switches all readers tentatively through
//!   the frame host, and retires old space only when that frame is submitted;
//! - culling never touches the arena. Bucket draws and the culling table
//!   address rows by `MeshId`; logical slots keep their mesh through
//!   compaction and activity churn.
//!
//! Every mesh is checked before anything is written: a nonzero index count
//! that is a multiple of three, every index below the mesh's vertex count,
//! finite vertex data, and the arena's vertex and index limits. Local bounds
//! are computed from the vertices.

use std::ops::Range;

use super::raytrace::{MeshStructure, RayShape};

/// One mesh vertex in local space, packed as the 48 bytes the camera and
/// Sun caster shaders fetch.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MeshVertex {
    /// Local position.
    pub position: [f32; 3],
    /// Unit normal, transformed by the instance's normal basis.
    pub normal: [f32; 3],
    /// Material texture coordinate.
    pub uv: [f32; 2],
    /// Unit tangent and bitangent sign.
    pub tangent: [f32; 4],
}

/// Bytes per packed vertex in the storage buffer.
pub(super) const VERTEX_BYTES: u64 = VERTEX_STRIDE as u64;
const VERTEX_STRIDE: usize = size_of::<crate::records::MeshVertex>();
const INDEX_BYTES: u64 = 4;
/// Room each live buffer keeps for meshes that grow under editing.
const LIVE_GROWTH_BYTES: u64 = 16 << 20;

impl MeshVertex {
    fn finite(&self) -> bool {
        self.position
            .iter()
            .chain(&self.normal)
            .chain(&self.uv)
            .chain(&self.tangent)
            .all(|value| value.is_finite())
    }

    fn pack(&self, bytes: &mut Vec<u8>) {
        let record: crate::records::MeshVertex = bytemuck::cast(*self);
        bytes.extend_from_slice(bytemuck::bytes_of(&record));
    }
}

/// A stable mesh identity.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct MeshId(u32);

impl MeshId {
    /// The outward-wound cube, always row 0.
    pub(super) const CUBE: Self = Self(0);
    /// The cube with each triangle's winding reversed, for the orthographic
    /// diagnostic. It shares the cube's vertices (base vertex 0), so a draw
    /// selects it by index-buffer offset alone, as the fixture always has.
    pub(super) const CUBE_REVERSED: Self = Self(1);

    /// Rows before the scene's own meshes.
    const BUILT_IN: usize = 2;

    pub(super) fn row(self) -> u32 {
        self.0
    }

    /// The row at `index`, which the caller read from this arena.
    pub(super) fn at(index: usize) -> Self {
        Self(u32::try_from(index).unwrap_or(u32::MAX))
    }

    pub(super) fn selected(index: usize) -> Result<Self, ArenaError> {
        u32::try_from(index)
            .ok()
            .and_then(|v| v.checked_add(2))
            .map(Self)
            .ok_or(ArenaError::UnknownMesh)
    }
}

/// Where a mesh lives in the arena, in draw-argument terms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MeshRow {
    pub(super) first_index: u32,
    pub(super) index_count: u32,
    pub(super) base_vertex: u32,
    pub(super) vertex_count: u32,
    /// Local-space minimum and maximum corners.
    pub(super) bounds: [[f32; 3]; 2],
    pub(super) cast_width: f32,
}

impl MeshRow {
    fn vertices(&self) -> Range<usize> {
        self.base_vertex as usize..(self.base_vertex + self.vertex_count) as usize
    }

    fn indices(&self) -> Range<usize> {
        self.first_index as usize..(self.first_index + self.index_count) as usize
    }

    /// The draw's base vertex. Rows are admitted within `i32`, so this only
    /// fails on an arena built with limits past it.
    pub(super) fn draw_base_vertex(&self) -> Result<i32, ArenaError> {
        i32::try_from(self.base_vertex).map_err(|_| ArenaError::Capacity)
    }

    /// This row's byte range in the index buffer.
    pub(super) fn index_bytes(&self) -> Range<u64> {
        let range = self.indices();
        range.start as u64 * INDEX_BYTES..range.end as u64 * INDEX_BYTES
    }
}

pub use crate::error::ArenaError;

/// Vertex and index limits, in elements.
#[derive(Clone, Copy, Debug)]
pub(super) struct ArenaLimits {
    pub(super) vertices: u32,
    pub(super) indices: u32,
}

impl ArenaLimits {
    /// The largest arrays one storage binding of `max_binding` bytes holds.
    /// Vertices also stay within a draw's `i32` base vertex.
    pub(super) fn for_binding(max_binding: u64) -> Self {
        let clamp = |bytes: u64| u32::try_from(max_binding / bytes).unwrap_or(u32::MAX);
        Self {
            vertices: clamp(VERTEX_BYTES).min(i32::MAX.unsigned_abs()),
            indices: clamp(INDEX_BYTES),
        }
    }

    /// What a live arena holding these elements reserves when the game declares
    /// no capacity: room to replace every row at once at its present size, plus
    /// `LIVE_GROWTH_BYTES` and a shelf, in whole elements and never past this
    /// limit.
    fn live_reservation(self, vertices: usize, indices: usize, shelf: [u32; 2]) -> Self {
        let reserve = |count: usize, shelf: u32, element: u64, limit: u32| {
            let elements = (count as u64 * 2)
                .saturating_add(LIVE_GROWTH_BYTES / element)
                .saturating_add(u64::from(shelf));
            u32::try_from(elements).unwrap_or(u32::MAX).min(limit)
        };
        Self {
            vertices: reserve(vertices, shelf[0], VERTEX_BYTES, self.vertices),
            indices: reserve(indices, shelf[1], INDEX_BYTES, self.indices),
        }
    }

    /// Vertex and index buffer bytes at this limit.
    pub(super) fn bytes(self) -> [u64; 2] {
        [
            u64::from(self.vertices) * VERTEX_BYTES,
            u64::from(self.indices) * INDEX_BYTES,
        ]
    }
}

/// GPU copies of the arena. Replaced whole when the arena outgrows them.
#[derive(Clone)]
pub(super) struct ArenaBuffers {
    pub(super) vertices: wgpu::Buffer,
    pub(super) indices: wgpu::Buffer,
}

/// What an upload did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ArenaUpload {
    /// New buffers were created; bind groups that name them must be rebuilt.
    pub(super) reallocated: bool,
    pub(super) bytes: u64,
}

pub(super) struct MeshArena {
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
    rows: Vec<MeshRow>,
    limits: ArenaLimits,
    /// Element ranges written since the last upload.
    dirty_vertices: Vec<Range<usize>>,
    dirty_indices: Vec<Range<usize>>,
    gpu: Option<ArenaBuffers>,
    ray_meshes: Option<Vec<MeshStructure>>,
    ray_hit_normals: bool,
    /// Each row as a shader traces it, on a device whose hardware does not.
    ray_shapes: Option<Vec<RayShape>>,
    live: bool,
    live_geometry: Vec<std::sync::Arc<super::SyntheticMesh>>,
}

impl MeshArena {
    pub(super) fn tally(&self, tally: &mut crate::memory::MemoryTally) {
        if let Some(gpu) = &self.gpu {
            tally.buffer("vertices", &gpu.vertices);
            tally.buffer("indices", &gpu.indices);
        }
    }

    /// An arena holding the cube (row 0) and its reversed winding (row 1).
    pub(super) fn new(limits: ArenaLimits) -> Result<Self, ArenaError> {
        let mut arena = Self {
            vertices: Vec::new(),
            indices: Vec::new(),
            rows: Vec::new(),
            limits,
            dirty_vertices: Vec::new(),
            dirty_indices: Vec::new(),
            gpu: None,
            ray_meshes: None,
            ray_hit_normals: false,
            ray_shapes: None,
            live: false,
            live_geometry: Vec::new(),
        };
        let (vertices, indices) = cube();
        let cube = arena.insert(&vertices, &indices)?;
        let reversed: Vec<u32> = indices
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[a, b, c]| [a, c, b])
            .collect();
        let reversed = arena.insert_winding(cube, &reversed)?;
        debug_assert_eq!((cube, reversed), (MeshId::CUBE, MeshId::CUBE_REVERSED));
        Ok(arena)
    }

    pub(super) fn row(&self, mesh: MeshId) -> Option<&MeshRow> {
        self.rows.get(mesh.0 as usize)
    }

    pub(super) fn rows(&self) -> &[MeshRow] {
        &self.rows
    }

    pub(super) fn enable_ray_demand(&mut self, meshes: Vec<MeshStructure>) {
        self.ray_meshes = Some(meshes);
    }

    pub(super) fn enable_ray_hit_normals(&mut self) {
        self.ray_hit_normals = true;
    }

    pub(super) fn ray_hit_normals(&self) -> bool {
        self.ray_hit_normals
    }

    pub(super) fn row_normals(&self, row: MeshRow) -> super::raytrace::RayNormals {
        let (positions, indices) = self.row_triangles(&row);
        super::raytrace::RayNormals::from_triangles(&positions, indices)
    }

    fn row_triangles(&self, row: &MeshRow) -> (Vec<[f32; 3]>, &[u32]) {
        let vertices = &self.vertices[row.vertices()];
        (
            vertices.iter().map(|vertex| vertex.position).collect(),
            &self.indices[row.indices()],
        )
    }

    /// Keep each row's shape too, for a shader to trace.
    pub(super) fn enable_ray_shapes(&mut self) {
        let shapes = self.rows.iter().map(|row| {
            let (positions, indices) = self.row_triangles(row);
            RayShape::from_triangles(&positions, indices)
        });
        self.ray_shapes = Some(shapes.collect());
    }

    pub(super) fn ray_shapes(&self) -> Option<&[RayShape]> {
        self.ray_shapes.as_deref()
    }

    pub(super) fn install_ray_shape(&mut self, mesh: MeshId, shape: RayShape) {
        if let Some(shapes) = &mut self.ray_shapes {
            shapes[mesh.row() as usize] = shape;
        }
    }

    /// Whether another arena keeps its rows for the same rays, so that one may take the other's
    /// place.
    pub(super) fn traced_alike(&self, other: &Self) -> bool {
        self.ray_demand() == other.ray_demand()
            && self.ray_shapes.is_some() == other.ray_shapes.is_some()
    }

    pub(super) fn discard_ray_preparation(&mut self) {
        self.ray_meshes = None;
        self.ray_hit_normals = false;
        // The ordinary upload recreates both buffers and writes the full arena.
        self.gpu = None;
    }

    pub(super) fn ray_demand(&self) -> bool {
        self.ray_meshes.is_some()
    }

    pub(super) fn mesh_structures(&self) -> &[MeshStructure] {
        self.ray_meshes.as_deref().unwrap_or_default()
    }

    pub(super) fn install_mesh_structure(&mut self, mesh: MeshId, structure: MeshStructure) {
        if let Some(meshes) = &mut self.ray_meshes {
            meshes[mesh.row() as usize] = structure;
        }
    }

    /// Fix the capacity this arena's buffers are created at, once every initial
    /// row is in. A `declared` capacity is already its limit; otherwise the
    /// reservation follows the content. A shelf's vertices and indices stand
    /// right behind the content, and are reserved beside the rest.
    pub(super) fn enable_live(
        &mut self,
        declared: bool,
        shelf: [u32; 2],
    ) -> Result<(), ArenaError> {
        self.live = true;
        if !declared {
            self.limits =
                self.limits
                    .live_reservation(self.vertices.len(), self.indices.len(), shelf);
        }
        let fits = |held: usize, shelf: u32, limit: u32| {
            held as u64 + u64::from(shelf) <= u64::from(limit)
        };
        if fits(self.vertices.len(), shelf[0], self.limits.vertices)
            && fits(self.indices.len(), shelf[1], self.limits.indices)
        {
            Ok(())
        } else {
            Err(ArenaError::Capacity)
        }
    }

    /// Add a row that draws nothing until a mesh switches into it.
    pub(super) fn insert_empty(&mut self) -> MeshId {
        self.rows.push(MeshRow {
            first_index: 0,
            index_count: 0,
            base_vertex: 0,
            vertex_count: 0,
            bounds: [[0.0; 3]; 2],
            cast_width: 0.0,
        });
        MeshId::at(self.rows.len() - 1)
    }

    /// How many rows hold the scene's own meshes, after the two cubes.
    pub(super) fn selected_count(&self) -> usize {
        self.rows.len() - MeshId::BUILT_IN
    }

    pub(super) fn retain_geometry(&mut self, geometry: Vec<std::sync::Arc<super::SyntheticMesh>>) {
        self.live_geometry = geometry;
    }
    pub(super) fn take_geometry(&mut self) -> Vec<std::sync::Arc<super::SyntheticMesh>> {
        std::mem::take(&mut self.live_geometry)
    }

    pub(super) fn extents(&self) -> (u32, u32, ArenaLimits) {
        (
            u32::try_from(self.vertices.len()).unwrap_or(u32::MAX),
            u32::try_from(self.indices.len()).unwrap_or(u32::MAX),
            self.limits,
        )
    }

    pub(super) fn switch(
        &mut self,
        mesh: MeshId,
        replacement: MeshRow,
    ) -> Result<MeshRow, ArenaError> {
        let row = self
            .rows
            .get_mut(mesh.0 as usize)
            .ok_or(ArenaError::UnknownMesh)?;
        Ok(std::mem::replace(row, replacement))
    }

    /// Add a mesh at the end of the arena.
    pub(super) fn insert(
        &mut self,
        vertices: &[MeshVertex],
        indices: &[u32],
    ) -> Result<MeshId, ArenaError> {
        let bounds = check(vertices, indices)?;
        let id = MeshId(u32::try_from(self.rows.len()).map_err(|_| ArenaError::Capacity)?);
        let row = self.append(vertices, indices, bounds)?;
        self.rows.push(row);
        Ok(id)
    }

    /// Add an index range over an existing mesh's vertices.
    fn insert_winding(&mut self, of: MeshId, indices: &[u32]) -> Result<MeshId, ArenaError> {
        let base = *self.row(of).ok_or(ArenaError::UnknownMesh)?;
        let vertices = &self.vertices[base.vertices()];
        let bounds = check(vertices, indices)?;
        let id = MeshId(u32::try_from(self.rows.len()).map_err(|_| ArenaError::Capacity)?);
        let (_, index_count) = counts(vertices, indices)?;
        let first_index = u32::try_from(self.indices.len()).map_err(|_| ArenaError::Capacity)?;
        if first_index
            .checked_add(index_count)
            .is_none_or(|end| end > self.limits.indices)
        {
            return Err(ArenaError::Capacity);
        }
        let row = MeshRow {
            first_index,
            index_count,
            ..base
        };
        self.indices.extend_from_slice(indices);
        self.dirty_indices.push(row.indices());
        self.rows.push(MeshRow { bounds, ..row });
        Ok(id)
    }

    fn append(
        &mut self,
        vertices: &[MeshVertex],
        indices: &[u32],
        bounds: [[f32; 3]; 2],
    ) -> Result<MeshRow, ArenaError> {
        let (vertex_count, index_count) = counts(vertices, indices)?;
        let base_vertex = u32::try_from(self.vertices.len()).map_err(|_| ArenaError::Capacity)?;
        let first_index = u32::try_from(self.indices.len()).map_err(|_| ArenaError::Capacity)?;
        if base_vertex
            .checked_add(vertex_count)
            .is_none_or(|end| end > self.limits.vertices)
            || first_index
                .checked_add(index_count)
                .is_none_or(|end| end > self.limits.indices)
        {
            return Err(ArenaError::Capacity);
        }
        let row = MeshRow {
            first_index,
            index_count,
            base_vertex,
            vertex_count,
            bounds,
            cast_width: super::shadow::cast_width::measure(vertices, indices, bounds),
        };
        self.vertices.extend_from_slice(vertices);
        self.indices.extend_from_slice(indices);
        self.dirty_vertices.push(row.vertices());
        self.dirty_indices.push(row.indices());
        Ok(row)
    }

    pub(super) fn buffers(&self) -> Option<&ArenaBuffers> {
        self.gpu.as_ref()
    }

    /// Write what changed since the last upload, first creating larger
    /// buffers (at least doubling) when the arrays have outgrown them. A new
    /// buffer receives the whole arrays at unchanged offsets.
    pub(super) fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> ArenaUpload {
        let vertex_bytes = self.vertices.len() as u64 * VERTEX_BYTES;
        let index_bytes = self.indices.len() as u64 * INDEX_BYTES;
        let fits = self.gpu.as_ref().is_some_and(|gpu| {
            gpu.vertices.size() >= vertex_bytes && gpu.indices.size() >= index_bytes
        });
        let mut bytes = 0;
        if fits {
            for range in std::mem::take(&mut self.dirty_vertices) {
                bytes += self.write_vertices(queue, range);
            }
            for range in std::mem::take(&mut self.dirty_indices) {
                bytes += self.write_indices(queue, range);
            }
            return ArenaUpload {
                reallocated: false,
                bytes,
            };
        }
        let grown = |current: Option<u64>, needed: u64, limit: u64| {
            needed
                .max(current.map_or(0, |size| size * 2))
                .clamp(4, limit.max(4))
        };
        let current = self.gpu.as_ref();
        let [vertex_limit, index_limit] = self.limits.bytes();
        let [vertex_size, index_size] = if self.live {
            [vertex_limit, index_limit]
        } else {
            [
                grown(
                    current.map(|gpu| gpu.vertices.size()),
                    vertex_bytes,
                    vertex_limit,
                ),
                grown(
                    current.map(|gpu| gpu.indices.size()),
                    index_bytes,
                    index_limit,
                ),
            ]
        };
        let usage = wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST
            | wgpu::BufferUsages::COPY_SRC
            | if self.ray_demand() {
                wgpu::BufferUsages::BLAS_INPUT
            } else {
                wgpu::BufferUsages::empty()
            };
        self.gpu = Some(ArenaBuffers {
            vertices: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("synthetic mesh arena vertices"),
                size: vertex_size,
                usage,
                mapped_at_creation: false,
            }),
            indices: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("synthetic mesh arena indices"),
                size: index_size,
                usage: usage | wgpu::BufferUsages::INDEX,
                mapped_at_creation: false,
            }),
        });
        self.dirty_vertices.clear();
        self.dirty_indices.clear();
        bytes += self.write_vertices(queue, 0..self.vertices.len());
        bytes += self.write_indices(queue, 0..self.indices.len());
        ArenaUpload {
            reallocated: true,
            bytes,
        }
    }

    fn write_vertices(&self, queue: &wgpu::Queue, range: Range<usize>) -> u64 {
        let Some(gpu) = &self.gpu else { return 0 };
        let mut bytes = Vec::with_capacity(range.len() * VERTEX_STRIDE);
        for vertex in &self.vertices[range.clone()] {
            vertex.pack(&mut bytes);
        }
        queue.write_buffer(&gpu.vertices, range.start as u64 * VERTEX_BYTES, &bytes);
        bytes.len() as u64
    }

    fn write_indices(&self, queue: &wgpu::Queue, range: Range<usize>) -> u64 {
        let Some(gpu) = &self.gpu else { return 0 };
        // Index writes must be 4-byte multiples; u32 indices always are.
        let bytes: Vec<u8> = self.indices[range.clone()]
            .iter()
            .flat_map(|index| index.to_le_bytes())
            .collect();
        queue.write_buffer(&gpu.indices, range.start as u64 * INDEX_BYTES, &bytes);
        bytes.len() as u64
    }
}

fn counts(vertices: &[MeshVertex], indices: &[u32]) -> Result<(u32, u32), ArenaError> {
    Ok((
        u32::try_from(vertices.len()).map_err(|_| ArenaError::Capacity)?,
        u32::try_from(indices.len()).map_err(|_| ArenaError::Capacity)?,
    ))
}

/// Check a mesh and return its local bounds.
pub(super) fn check(vertices: &[MeshVertex], indices: &[u32]) -> Result<[[f32; 3]; 2], ArenaError> {
    if indices.is_empty() || !indices.len().is_multiple_of(3) {
        return Err(ArenaError::NotTriangles);
    }
    let (vertex_count, _) = counts(vertices, indices)?;
    if let Some(&index) = indices.iter().find(|&&index| index >= vertex_count) {
        return Err(ArenaError::IndexOutOfRange {
            index,
            vertex_count,
        });
    }
    if !vertices.iter().all(MeshVertex::finite) {
        return Err(ArenaError::NonFinite);
    }
    let mut bounds = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
    // Only referenced vertices bound the mesh.
    for &index in indices {
        let position = vertices[index as usize].position;
        if position
            .iter()
            .any(|value| value.abs() > super::MESH_COORDINATE_LIMIT)
        {
            return Err(ArenaError::CoordinateLimit);
        }
        for axis in 0..3 {
            bounds[0][axis] = bounds[0][axis].min(position[axis]);
            bounds[1][axis] = bounds[1][axis].max(position[axis]);
        }
    }
    Ok(bounds)
}

/// The unit cube `synthetic.wgsl` evaluates from `vertex_index`: four corners
/// per face, and the triangles of `CUBE_INDICES`.
fn cube() -> (Vec<MeshVertex>, Vec<u32>) {
    const NORMALS: [[f32; 3]; 6] = [
        [0.0, 0.0, -1.0],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
    ];
    const TANGENTS: [[f32; 3]; 6] = [
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [-1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        [1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
    ];
    const CORNERS: [[f32; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]];
    let mut vertices = Vec::with_capacity(24);
    for (n, t) in NORMALS.into_iter().zip(TANGENTS) {
        let b = [
            n[1] * t[2] - n[2] * t[1],
            n[2] * t[0] - n[0] * t[2],
            n[0] * t[1] - n[1] * t[0],
        ];
        for p in CORNERS {
            vertices.push(MeshVertex {
                position: std::array::from_fn(|axis| n[axis] + t[axis] * p[0] + b[axis] * p[1]),
                normal: n,
                uv: [p[0] * 0.5 + 0.5, p[1] * 0.5 + 0.5],
                tangent: [t[0], t[1], t[2], 1.0],
            });
        }
    }
    let indices = super::CUBE_INDICES
        .iter()
        .map(|&index| u32::from(index))
        .collect();
    (vertices, indices)
}

#[cfg(test)]
mod tests;
