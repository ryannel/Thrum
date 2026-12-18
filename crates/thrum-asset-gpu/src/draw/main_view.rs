//! Which rigid placements the main view draws each frame, and which keep their motion history.
//!
//! The decision is CPU only: a few plane tests per placement, no allocation and no readback.
//! A placement outside the view keeps everything except its main-view work, so Sun shadows,
//! secondary views and ray instances still see it, and it returns with valid motion history.

use std::cell::Cell;

use glam::Vec3;
use thrum_render::contribution::ContributionFrame;

use crate::lod::ViewVolume;

/// Main-view state of one bound rigid placement.
#[derive(Debug)]
pub(crate) struct MainView {
    /// The placement is one level of a selectable surface.
    pub(crate) lod: bool,
    /// The placement casts Sun shadows, draws in secondary views and offers ray instances:
    /// every ungrouped placement and the finest level of each surface.
    pub(crate) auxiliary: bool,
    /// The placement is its surface's selected level; always true when ungrouped.
    pub(crate) selected: Cell<bool>,
    /// The main view draws the placement this frame.
    pub(crate) visible: Cell<bool>,
    /// The level was selected in the last frame that became the previous frame.
    pub(crate) accepted: Cell<bool>,
    /// Whether the instance buffer's history flag currently says "valid".
    pub(crate) history: Cell<bool>,
    triangles: u32,
    /// World-space box of the placed rest geometry, or `None` when it has none to test.
    bounds: Option<(Vec3, Vec3)>,
}

impl MainView {
    pub(crate) fn new(
        level: Option<usize>,
        index_count: u32,
        bounds: Option<(Vec3, Vec3)>,
    ) -> Self {
        let auxiliary = level.is_none_or(|level| level == 0);
        Self {
            lod: level.is_some(),
            auxiliary,
            selected: Cell::new(auxiliary),
            visible: Cell::new(auxiliary && index_count != 0),
            accepted: Cell::new(false),
            history: Cell::new(false),
            triangles: index_count / 3,
            bounds,
        }
    }

    /// Whether the placement's instance history is valid on a frame that continues the last one.
    /// Only a level swap changes topology; leaving or entering the view does not.
    pub(crate) fn history_valid(&self, continued: bool) -> bool {
        continued && (!self.lod || self.accepted.get())
    }
}

/// Main-view rigid work of one frame, counted from the placements it submits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RigidMainView {
    /// Selected rigid placements and surface levels submitted to the main view.
    pub(crate) submitted: usize,
    /// Selected rigid placements and surface levels left out because they miss the view.
    pub(crate) culled: usize,
    /// Triangles of the submitted placements, before meshlet culling.
    pub(crate) triangles: u64,
}

impl RigidMainView {
    /// Commit this frame's counts and its main-view meshlet cull dispatches.
    pub(crate) fn record(self, stats: &mut crate::CookedStats, cull_dispatches: usize) {
        stats.main_meshlet_cull_dispatches = cull_dispatches;
        stats.submitted_rigid_meshes = self.submitted;
        stats.culled_rigid_meshes = self.culled;
        stats.submitted_rigid_triangles = self.triangles;
    }
}

/// Test every ungrouped rigid placement against the main view. Surface members follow the
/// ground selection through [`select_surface`].
pub(crate) fn select<M: AsRef<MainView>>(
    meshes: &[M],
    frame: &ContributionFrame,
    culling: crate::RigidCulling,
) {
    let view = ViewVolume::new(frame);
    let bypassed = culling == crate::RigidCulling::Bypassed;
    for mesh in meshes.iter().map(AsRef::as_ref).filter(|mesh| !mesh.lod) {
        mesh.visible.set(
            mesh.triangles != 0
                && mesh
                    .bounds
                    .is_none_or(|(min, max)| bypassed || view.contains(min, max)),
        );
    }
}

/// Mark the chosen member of one surface selected, and drawn when the view admits the surface.
pub(crate) fn select_surface<M: AsRef<MainView>>(
    meshes: &[M],
    members: impl IntoIterator<Item = usize>,
    chosen: Option<usize>,
    inside: bool,
    culling: crate::RigidCulling,
) {
    let admitted = inside || culling == crate::RigidCulling::Bypassed;
    for index in members {
        let mesh = meshes[index].as_ref();
        let picked = Some(index) == chosen;
        mesh.selected.set(picked);
        mesh.visible.set(picked && admitted && mesh.triangles != 0);
    }
}

/// The submitted frame becomes the previous one. A surface member keeps its history while it
/// stays selected, whether or not the main view drew it.
pub(crate) fn accept<M: AsRef<MainView>>(meshes: &[M], members: impl IntoIterator<Item = usize>) {
    for index in members {
        let mesh = meshes[index].as_ref();
        mesh.accepted.set(mesh.selected.get());
    }
}

/// Main-view rigid work of the current selection.
pub(crate) fn count<M: AsRef<MainView>>(meshes: &[M]) -> RigidMainView {
    let mut count = RigidMainView::default();
    for mesh in meshes
        .iter()
        .map(AsRef::as_ref)
        .filter(|mesh| mesh.selected.get())
    {
        if mesh.visible.get() {
            count.submitted += 1;
            count.triangles += u64::from(mesh.triangles);
        } else {
            count.culled += 1;
        }
    }
    count
}

/// The sample of one surface: its selected member and what the main view submitted for it.
pub(crate) fn report<M: AsRef<MainView>>(
    meshes: &[M],
    surface: usize,
    members: impl IntoIterator<Item = (usize, usize)>,
    samples: &mut Vec<crate::MeshLodSample>,
) {
    for (level, index) in members {
        let mesh = meshes[index].as_ref();
        if mesh.selected.get() {
            let visible = mesh.visible.get();
            samples.push(crate::MeshLodSample {
                surface,
                level,
                visible,
                triangles: if visible { mesh.triangles } else { 0 },
                history_valid: visible && mesh.history.get(),
            });
        }
    }
}

impl AsRef<Self> for MainView {
    fn as_ref(&self) -> &Self {
        self
    }
}

#[cfg(test)]
mod tests;
