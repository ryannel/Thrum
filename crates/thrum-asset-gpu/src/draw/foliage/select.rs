//! Per-view admission of banded geometry instances, and the instance runs each Sun pass draws.
//!
//! A pivot inside the near guard has no finite projected height, yet a plant brushing past the
//! eye can still reach far in front of the near plane. Such a plant keeps Full geometry alone
//! while its bounds still intersect the view's actual clip volume, whatever was drawn before.

use std::ops::Range;

use thrum_render::contribution::{SecondaryShadowCascade, ShadowBounds};

use super::{Caster, Instance, caster_runs, geometry_casts};
use crate::foliage::{
    FoliageDetailBand, FoliageInstance, ProjectedSize, plant_phase, projected_size,
};

/// What a Sun pass's light volume answers about a staged caster.
pub(in crate::draw) trait CasterVolume {
    /// Conservatively whether `bounds` reaches the volume.
    fn overlaps(&self, bounds: ShadowBounds) -> bool;
    /// World width of the volume's narrower lateral axis.
    fn lateral_width_m(&self) -> f32;
}

impl CasterVolume for SecondaryShadowCascade {
    fn overlaps(&self, bounds: ShadowBounds) -> bool {
        Self::overlaps(self, bounds)
    }

    fn lateral_width_m(&self) -> f32 {
        Self::lateral_width_m(self)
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
    pub(super) view_proj: [[f32; 4]; 4],
    pub(super) viewport_h: f32,
    pub(super) bypass_culling: bool,
    /// Horizontal wind displacement bound added to every box, in metres.
    pub(super) pad: f32,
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

    /// Box used for the near-guard intersection: the plant's own box, or else a placement
    /// envelope reaching one crown height from the pivot in every direction.
    fn guard_box(&self, i: usize, pad: f32) -> Option<ShadowBounds> {
        self.padded_box(i, pad).or_else(|| {
            let plant = &self.plants[i];
            let reach = (self.band.crown_height_m.abs() + self.band.crown_pivot_y_m.abs())
                * plant.scale.abs()
                + pad;
            let pivot = self.pivot(plant);
            ShadowBounds::new(pivot.map(|v| v - reach), pivot.map(|v| v + reach))
        })
    }

    /// Whether the band admits plant `i` in `view`. `overlap` is the caller's own clip test of
    /// the plant's box when it made one; the near guard makes it otherwise.
    fn admits(&self, i: usize, view: StageView, overlap: Option<bool>, was_active: bool) -> bool {
        let plant = &self.plants[i];
        match projected_size(
            view.view_proj,
            view.viewport_h,
            self.pivot(plant),
            self.band.crown_height_m,
            plant.scale,
        ) {
            ProjectedSize::Px(px) => self.band.admits(px, was_active),
            ProjectedSize::NearGuard => {
                self.band.max_proj_px.is_infinite()
                    && overlap.unwrap_or_else(|| {
                        self.guard_box(i, view.pad)
                            .is_some_and(|b| b.overlaps_clip(view.view_proj))
                    })
            }
            ProjectedSize::Invalid => false,
        }
    }

    /// Select main-view instances. `retained` is the submitted selection of the previous frame,
    /// and `pending` receives this frame's camera-visible selection.
    pub(super) fn select_main(
        &self,
        view: StageView,
        cell_visible: bool,
        history: bool,
        retained: &[bool],
        pending: &mut [bool],
    ) -> MainSelection {
        pending.fill(false);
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
            // Reuse the culling test when it actually tested this plant's box.
            let overlap =
                (!view.bypass_culling && (plant_box.is_some() || !cell_visible)).then_some(in_view);
            if !self.admits(i, view, overlap, retained[i]) {
                continue;
            }
            let instance = Instance {
                model: plant.placement().transform,
                phase: plant_phase(plant.id),
                history_flag: if in_view && retained[i] && history {
                    1.0
                } else {
                    0.0
                },
            };
            let caster = Caster {
                bounds: plant_box,
                crown_m: self.band.crown_height_m * plant.scale,
            };
            if in_view {
                pending[i] = true;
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
            let overlap = (!view.bypass_culling && plant_box.is_some()).then_some(true);
            if !self.admits(i, view, overlap, retained[i]) {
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
