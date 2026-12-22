//! CPU preparation and the shared publication handshake for live mesh rows.

// Browser row publications hold WebGPU views on the same thread.
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc as ReaderRef, Mutex as ReaderCell, MutexGuard as ReaderGuard};
#[cfg(target_arch = "wasm32")]
use std::{
    cell::{RefCell as ReaderCell, RefMut as ReaderGuard},
    rc::Rc as ReaderRef,
};

use super::SyntheticMesh;
use super::mesh_arena::{ArenaLimits, check};
mod host;
mod live;
pub(super) mod material;
pub use super::mesh_arena::ArenaError as MeshRowError;
pub(super) use live::LiveRows;

/// Maximum geometry bytes written by the row route in one frame (1 MiB).
pub const ROW_WRITE_BYTES: u64 = 1 << 20;

/// Host observations of bounded row writes; timings are contended, not qualified.
#[derive(Clone, Debug, Default)]
pub struct MeshRowReport {
    /// Publication whose row switch most recently committed on this reader.
    pub generation: Option<u64>,
    /// Most recent recording's geometry bytes, including discarded recordings.
    pub last_write_bytes: u64,
    /// Largest recording, bounded by `ROW_WRITE_BYTES`.
    pub max_write_bytes: u64,
    /// Geometry bytes whose frames were submitted.
    pub submitted_bytes: u64,
    /// Render-thread recording time for frames with geometry writes.
    pub write_times: Vec<std::time::Duration>,
    /// Render-thread recording time for frames without geometry writes.
    pub steady_times: Vec<std::time::Duration>,
    /// Highest allocated vertex and index element endpoints.
    pub high_water: [u32; 2],
    /// Summed size of the two arena buffers the scene created.
    pub reserved_bytes: u64,
}

/// Validated, packed geometry, prepared before the render thread takes it.
#[derive(Clone, Debug)]
pub struct MeshRowGeometry {
    pub(super) mesh: Arc<SyntheticMesh>,
    pub(super) vertices: Arc<[u8]>,
    pub(super) indices: Arc<[u8]>,
    pub(super) bounds: [[f32; 3]; 2],
    pub(super) cast_width: f32,
}

impl MeshRowGeometry {
    /// Apply the arena's admission and pack one row on the caller's thread.
    /// # Errors
    /// Returns a named admission error without changing any row.
    pub fn new(mesh: SyntheticMesh, max_binding: u64) -> Result<Self, MeshRowError> {
        let bounds = check(&mesh.vertices, &mesh.indices)?;
        let limits = ArenaLimits::for_binding(max_binding);
        if mesh.vertices.len() as u64 > u64::from(limits.vertices)
            || mesh.indices.len() as u64 > u64::from(limits.indices)
        {
            return Err(MeshRowError::Capacity);
        }
        let vertices = bytemuck::cast_slice(&mesh.vertices).to_vec().into();
        let indices = bytemuck::cast_slice(&mesh.indices).to_vec().into();
        Ok(Self {
            cast_width: super::shadow::cast_width::measure(&mesh.vertices, &mesh.indices, bounds),
            mesh: Arc::new(mesh),
            vertices,
            indices,
            bounds,
        })
    }

    /// Geometry retained for initial preparation and device reconstruction.
    pub fn mesh(&self) -> &SyntheticMesh {
        &self.mesh
    }
}

#[cfg(test)]
mod tests;

/// A replacement's preparation as observed by the publication owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeshRowStatus {
    /// The host has not submitted every bounded write yet.
    Writing,
    /// All writes were submitted; the publication owner may offer the switch.
    Ready,
    /// The switch frame was submitted.
    Committed,
    /// Admission refused the whole replacement.
    Refused {
        /// Index in the scene's authored mesh selection.
        row: usize,
        /// Arena admission failure.
        reason: MeshRowError,
    },
}

#[derive(Debug)]
pub(super) struct Publication {
    pub(super) serial: u64,
    pub(super) generation: u64,
    pub(super) rows: Vec<(usize, MeshRowGeometry)>,
    pub(super) base_colours: Option<Vec<Option<wgpu::TextureView>>>,
    pub(super) base_colour_means: Option<Vec<Option<[f32; 3]>>>,
    pub(super) status: MeshRowStatus,
    pub(super) offered: bool,
    pub(super) identity: Option<RowPublicationIdentity>,
}

#[derive(Debug)]
pub(super) struct State {
    pub(super) next_publication: u64,
    pub(super) report: MeshRowReport,
    pub(super) binding_limit: Option<u64>,
    pub(super) current: Vec<Arc<SyntheticMesh>>,
    pub(super) base_colour_rows: Vec<bool>,
    pub(super) identity: Option<RowPublicationIdentity>,
    pub(super) pending: Option<Publication>,
}

/// Identity of the content publication shown by the row reader.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RowPublicationIdentity {
    /// Store instance identity.
    pub epoch: u32,
    /// Publication sequence within the store.
    pub generation: u64,
    /// Digest of the manifest this publication draws.
    pub manifest: [u8; 32],
}

/// Generic row reader connected by the game to a publication owner.
/// The frame host alone writes, switches and retires arena geometry.
#[derive(Clone, Debug)]
pub struct MeshRows(ReaderRef<ReaderCell<State>>);

impl PartialEq for MeshRows {
    fn eq(&self, other: &Self) -> bool {
        ReaderRef::ptr_eq(&self.0, &other.0)
    }
}

impl MeshRows {
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn state(&self) -> Option<ReaderGuard<'_, State>> {
        self.0.lock().ok()
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn state(&self) -> Option<ReaderGuard<'_, State>> {
        self.0.try_borrow_mut().ok()
    }

    /// Retain the prepared geometry's identity across device reconstruction.
    pub fn from_geometry(meshes: &[MeshRowGeometry]) -> Self {
        Self(ReaderRef::new(ReaderCell::new(State {
            next_publication: 0,
            report: MeshRowReport::default(),
            binding_limit: None,
            current: meshes
                .iter()
                .map(|geometry| Arc::clone(&geometry.mesh))
                .collect(),
            pending: None,
            base_colour_rows: Vec::new(),
            identity: None,
        })))
    }

    /// Start with the same admitted geometry used by the scene's selection.
    pub fn new(meshes: Vec<SyntheticMesh>) -> Self {
        Self(ReaderRef::new(ReaderCell::new(State {
            next_publication: 0,
            report: MeshRowReport::default(),
            binding_limit: None,
            current: meshes.into_iter().map(Arc::new).collect(),
            pending: None,
            base_colour_rows: Vec::new(),
            identity: None,
        })))
    }

    /// Declare the bytes to reserve for each of the arena's two buffers, for a
    /// game that expects larger edits than the default takes. By default each
    /// buffer is twice the bytes its initial rows occupy plus 16 MiB. Either is
    /// held to whole vertices and indices and to the device's storage-binding limit.
    /// Set before preparation: initial rows, and a replacement alongside the
    /// row it replaces, must fit.
    #[must_use]
    pub fn with_binding_limit(self, bytes: u64) -> Self {
        if let Some(mut state) = self.state() {
            state.binding_limit = Some(bytes);
        }
        self
    }

    /// Declare which selected rows need a base-colour view before they can draw.
    /// Call before attaching this reader to a scene.
    ///
    /// # Errors
    /// Refuses a layout that does not cover the reader's selected rows.
    pub fn declare_base_colours(&self, rows: Vec<bool>) -> Result<(), MeshRowError> {
        let mut state = self.state().ok_or(MeshRowError::UnknownMesh)?;
        if state.current.len() != rows.len() {
            return Err(MeshRowError::UnknownMesh);
        }
        state.base_colour_rows = rows;
        Ok(())
    }

    pub(super) fn base_colour_rows(&self) -> Vec<bool> {
        self.state()
            .map_or_else(Vec::new, |state| state.base_colour_rows.clone())
    }

    pub(super) fn identity(&self) -> Option<RowPublicationIdentity> {
        self.state()?.identity
    }

    /// Snapshot of the host's row-write observations.
    pub fn report(&self) -> MeshRowReport {
        self.state()
            .map_or_else(MeshRowReport::default, |state| state.report.clone())
    }

    /// The most recently submitted publication, without copying the write history.
    #[must_use]
    pub fn generation(&self) -> Option<u64> {
        self.state()?.report.generation
    }

    /// Queue geometry prepared by the publication owner. An offered publication
    /// is protected until its switch commits; the owner must defer newer work.
    /// # Errors
    /// Refuses unknown or repeated row indices and a protected publication.
    pub fn prepare(
        &self,
        generation: u64,
        rows: Vec<(usize, MeshRowGeometry)>,
    ) -> Result<(), MeshRowError> {
        self.prepare_publication(generation, rows, None, None)
    }

    /// Set optional linear mean RGB colours matching the latest pending publication's
    /// cooked base-colour views, for radiance-at-a-hit shading.
    pub fn set_pending_base_colour_means(&self, means: Vec<Option<[f32; 3]>>) {
        if let Some(mut state) = self.state()
            && let Some(pending) = state.pending.as_mut()
        {
            pending.base_colour_means = Some(means);
        }
    }

    /// Queue the geometry and device-local views of one content publication.
    ///
    /// # Errors
    /// Refuses an incompatible row selection or a protected publication.
    pub fn prepare_content(
        &self,
        identity: RowPublicationIdentity,
        rows: Vec<(usize, MeshRowGeometry)>,
        base_colours: Option<Vec<Option<wgpu::TextureView>>>,
    ) -> Result<(), MeshRowError> {
        let drawn_identity = base_colours.is_some().then_some(identity);
        self.prepare_publication(identity.generation, rows, base_colours, drawn_identity)
    }

    fn prepare_publication(
        &self,
        generation: u64,
        rows: Vec<(usize, MeshRowGeometry)>,
        base_colours: Option<Vec<Option<wgpu::TextureView>>>,
        identity: Option<RowPublicationIdentity>,
    ) -> Result<(), MeshRowError> {
        let mut state = self.state().ok_or(MeshRowError::UnknownMesh)?;
        let matches_layout = base_colours.as_ref().map_or_else(
            || !state.base_colour_rows.contains(&true),
            |views| {
                views.len() == state.base_colour_rows.len()
                    && views
                        .iter()
                        .zip(&state.base_colour_rows)
                        .all(|(view, bound)| view.is_some() == *bound)
            },
        );
        if !matches_layout {
            return Err(MeshRowError::UnknownMesh);
        }
        if state
            .pending
            .as_ref()
            .is_some_and(|p| p.offered && p.status != MeshRowStatus::Committed)
        {
            return Err(MeshRowError::Capacity);
        }
        let mut seen = std::collections::BTreeSet::new();
        if rows
            .iter()
            .any(|(row, _)| *row >= state.current.len() || !seen.insert(*row))
        {
            return Err(MeshRowError::UnknownMesh);
        }
        let serial = state
            .next_publication
            .checked_add(1)
            .ok_or(MeshRowError::Capacity)?;
        state.next_publication = serial;
        state.pending = Some(Publication {
            serial,
            generation,
            rows,
            base_colours,
            base_colour_means: None,
            identity,
            status: MeshRowStatus::Writing,
            offered: false,
        });
        Ok(())
    }

    /// Observe preparation for exactly this publication, never a prior one.
    pub fn status(&self, generation: u64) -> Option<MeshRowStatus> {
        let state = self.state()?;
        state
            .pending
            .as_ref()
            .filter(|p| p.generation == generation)
            .map(|p| p.status)
    }

    /// Fix the generation every reader will show in the next recorded frame.
    /// Returns false until the host has submitted every row write.
    pub fn offer(&self, generation: u64) -> bool {
        let Some(mut state) = self.state() else {
            return false;
        };
        let Some(p) = state
            .pending
            .as_mut()
            .filter(|p| p.generation == generation && p.status == MeshRowStatus::Ready)
        else {
            return false;
        };
        p.offered = true;
        true
    }

    /// Abandon an unoffered publication when any reader refuses it.
    pub fn cancel(&self, generation: u64) {
        if let Some(mut state) = self.state()
            && state
                .pending
                .as_ref()
                .is_some_and(|p| p.generation == generation && !p.offered)
        {
            state.pending = None;
        }
    }

    /// Drop the device-local publication when residency has to start empty,
    /// even if the device itself stays. Committed CPU geometry remains available.
    pub fn invalidate_device(&self) {
        if let Some(mut state) = self.state() {
            state.pending = None;
            state.identity = None;
        }
    }

    /// Discard preparation for the old draw route while retaining its drawn
    /// publication on this device.
    pub fn discard_preparation(&self) {
        if let Some(mut state) = self.state() {
            state.pending = None;
        }
    }
}
