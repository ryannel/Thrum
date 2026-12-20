//! Per-view admission of banded geometry instances, and the instance runs each Sun pass draws.
//!
//! A band admits a plant by its projected size from the 3D radial distance to the eye (WP21), the
//! same for a camera-visible plant and a Sun-only caster outside the frustum, so a centimetre
//! step or a turn of the head never switches a caster on or off. Band hysteresis is retained for
//! every admitted plant, Sun-only casters included, apart from what was drawn in the view.

use std::ops::Range;

use thrum_render::contribution::{SecondaryShadowCascade, ShadowBounds, SunLayerKey};

use super::{Caster, Instance, caster_runs, geometry_casts};
use crate::foliage::{FoliageDetailBand, FoliageInstance, RadialView, plant_phase};

/// What a Sun pass's light volume answers about a staged caster.
pub(in crate::draw) trait CasterVolume {
    /// Conservatively whether `bounds` reaches the volume.
    fn overlaps(&self, bounds: ShadowBounds) -> bool;
    /// World width of the volume's narrower lateral axis.
    fn lateral_width_m(&self) -> f32;
    /// One of the main camera's own cascades, which only that camera's receivers sample.
    fn main_camera_cascade(&self) -> bool;
}

impl CasterVolume for SecondaryShadowCascade {
    fn overlaps(&self, bounds: ShadowBounds) -> bool {
        Self::overlaps(self, bounds)
    }

    fn lateral_width_m(&self) -> f32 {
        Self::lateral_width_m(self)
    }

    fn main_camera_cascade(&self) -> bool {
        matches!(self.key, SunLayerKey::Cascade { slot: None, .. })
    }
}

/// The plants of one geometry batch as staging reads them.
#[derive(Clone, Copy)]
pub(super) struct BandedPlants<'a> {
    pub(super) plants: &'a [FoliageInstance],
    /// Tight world box of each plant at rest, when its mesh has one.
    pub(super) boxes: &'a [Option<ShadowBounds>],
    pub(super) band: FoliageDetailBand,
    pub(super) casts_shadows: bool,
}

/// One requested view as staging sees it.
#[derive(Clone, Copy)]
pub(super) struct StageView {
    /// Raster world-to-clip matrix, for culling.
    pub(super) view_proj: [[f32; 4]; 4],
    /// Eye and focal scale for projected size; `None` when the view's inputs are invalid, which
    /// no band admits.
    pub(super) radial: Option<RadialView>,
    pub(super) bypass_culling: bool,
    /// Horizontal wind displacement bound added to every box, in metres.
    pub(super) pad: f32,
}

/// Per-plant state of one view, retained between submitted frames.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PlantHistory {
    /// The band admitted the plant, camera-visible or as a Sun-only caster: its hysteresis.
    pub(super) admitted: Vec<bool>,
    /// The plant was drawn in the view, so its C07 screen correspondence holds.
    pub(super) drawn: Vec<bool>,
}

impl PlantHistory {
    pub(super) fn new(plants: usize) -> Self {
        Self {
            admitted: vec![false; plants],
            drawn: vec![false; plants],
        }
    }

    pub(super) fn clear(&mut self) {
        self.admitted.fill(false);
        self.drawn.fill(false);
    }

    /// Commit `pending` as this frame's submitted state.
    pub(super) fn commit(&mut self, pending: &Self) {
        self.admitted.copy_from_slice(&pending.admitted);
        self.drawn.copy_from_slice(&pending.drawn);
    }
}

/// Instances a banded batch stages for the main view: camera-visible plants first, then
/// Sun-only casters, with one caster box for each.
pub(super) struct MainSelection {
    pub(super) instances: Vec<Instance>,
    pub(super) casters: Vec<Caster>,
    /// Length of the camera-visible prefix of `instances`.
    pub(super) visible: u32,
}

impl StageView {
    /// Whether a cell with these wind-expanded bounds is drawn in the view at all.
    pub(super) fn sees_cell(self, cell: Option<ShadowBounds>) -> bool {
        self.bypass_culling || cell.is_none_or(|bounds| bounds.overlaps_clip(self.view_proj))
    }
}

impl BandedPlants<'_> {
    fn pivot(&self, plant: &FoliageInstance) -> [f32; 3] {
        [
            plant.root[0],
            plant.root[1] + self.band.crown_pivot_y_m * plant.scale,
            plant.root[2],
        ]
    }

    fn padded_box(&self, i: usize, pad: f32) -> Option<ShadowBounds> {
        self.boxes[i].and_then(|b| b.expanded([pad, 0.0, pad]))
    }

    /// Whether the band admits plant `i` in `view`.
    fn admits(&self, i: usize, view: StageView, was_active: bool) -> bool {
        let plant = &self.plants[i];
        view.radial
            .and_then(|radial| {
                radial.projected_px(self.pivot(plant), self.band.crown_height_m, plant.scale)
            })
            .is_some_and(|px| self.band.admits(px, was_active))
    }

    /// Select main-view instances. `retained` is the submitted state of the previous frame, and
    /// `pending` receives this frame's: every admitted plant, and which of them are drawn.
    pub(super) fn select_main(
        &self,
        view: StageView,
        cell_visible: bool,
        history: bool,
        retained: &PlantHistory,
        pending: &mut PlantHistory,
    ) -> MainSelection {
        pending.clear();
        let mut instances = Vec::with_capacity(self.plants.len());
        let mut casters = Vec::new();
        let mut sun_only = Vec::new();
        let mut sun_only_casters = Vec::new();
        for (i, plant) in self.plants.iter().enumerate() {
            let plant_box = self.padded_box(i, view.pad);
            let in_view = cell_visible
                && (view.bypass_culling
                    || plant_box.is_none_or(|b| b.overlaps_clip(view.view_proj)));
            if !in_view && !self.casts_shadows {
                continue;
            }
            if !self.admits(i, view, retained.admitted[i]) {
                continue;
            }
            pending.admitted[i] = true;
            let instance = Instance {
                model: plant.placement().transform,
                phase: plant_phase(plant.id),
                history_flag: if in_view && retained.drawn[i] && history {
                    1.0
                } else {
                    0.0
                },
            };
            let caster = Caster::new(plant_box, self.band.crown_height_m * plant.scale);
            if in_view {
                pending.drawn[i] = true;
                instances.push(instance);
                casters.push(caster);
            } else {
                sun_only.push(instance);
                sun_only_casters.push(caster);
            }
        }
        let visible = u32::try_from(instances.len()).unwrap_or(0);
        instances.extend(sun_only);
        casters.extend(sun_only_casters);
        MainSelection {
            instances,
            casters,
            visible,
        }
    }

    /// Select instances for one secondary view whose cell volume is visible.
    pub(super) fn select_secondary(
        &self,
        view: StageView,
        retained: &[bool],
        pending: &mut [bool],
    ) -> Vec<Instance> {
        pending.fill(false);
        let mut instances = Vec::with_capacity(self.plants.len());
        for (i, plant) in self.plants.iter().enumerate() {
            let plant_box = self.padded_box(i, view.pad);
            if !view.bypass_culling && plant_box.is_some_and(|b| !b.overlaps_clip(view.view_proj)) {
                continue;
            }
            if !self.admits(i, view, retained[i]) {
                continue;
            }
            pending[i] = true;
            instances.push(Instance {
                model: plant.placement().transform,
                phase: plant_phase(plant.id),
                history_flag: 0.0,
            });
        }
        instances
    }
}

/// Instance runs of the main caster staging that one main Sun pass draws. A banded batch with a
/// fitted volume draws only the casters reaching it, and leaves the layers too coarse for its
/// geometry to a paired shadow-casting impostor.
pub(super) fn sun_pass_runs(
    casters: &[Caster],
    count: u32,
    coarse_by_impostor: bool,
    volume: Option<&impl CasterVolume>,
) -> Vec<Range<u32>> {
    if count == 0 {
        return Vec::new();
    }
    match volume {
        Some(volume) => caster_runs(casters, count, |caster| {
            caster.reaches(volume)
                && (!coarse_by_impostor || geometry_casts(caster.crown_m, volume))
        }),
        None => std::iter::once(0..count).collect(),
    }
}

/// Instances one secondary Sun pass draws from a banded batch's secondary selection: all of
/// them when the batch's wind-expanded volume reaches the pass, none otherwise.
pub(super) fn view_shadow_count(
    batch_bounds: Option<ShadowBounds>,
    selected: u32,
    volume: &impl CasterVolume,
) -> u32 {
    if batch_bounds.is_none_or(|bounds| volume.overlaps(bounds)) {
        selected
    } else {
        0
    }
}
