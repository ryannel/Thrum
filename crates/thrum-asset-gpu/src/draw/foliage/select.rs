//! Per-view admission of banded geometry instances, and the instance runs each Sun pass draws.
//!
//! A tier admits a plant by its angular size: the 3D radial distance to the eye (WP21) against a
//! fixed reference view height (WP19), the same for a camera-visible plant and a Sun-only caster
//! outside the frustum, so neither a centimetre step, a turn of the head nor a change of render
//! scale switches a plant on or off. Tier hysteresis is retained for every admitted plant, in
//! view or not, apart from what was drawn in the view. Culling tests one padded, unjittered clip
//! volume, so no Halton phase moves a plant at the frustum's edge.

use std::ops::Range;

use thrum_render::contribution::{
    ContributionFrame, SecondaryShadowCascade, SecondaryViewRecord, ShadowBounds, SunLayerKey,
};

#[cfg(test)]
use super::Instance;
use super::{Caster, caster_runs, geometry_casts};
#[cfg(test)]
use crate::foliage::FoliageInstance;
use crate::foliage::{Cover, PlantTier, RadialView, TierIndex, foliage_cull_volume};

/// The main view's culling volume: its unjittered clip volume, padded for its render extent.
pub(in crate::draw) fn main_cull(frame: &ContributionFrame) -> [[f32; 4]; 4] {
    foliage_cull_volume(
        frame.unjittered_view_proj,
        frame.render_extent.map(|side| side as f32),
    )
}

/// A secondary view's culling volume, padded for its viewport.
pub(in crate::draw) fn secondary_cull(record: &SecondaryViewRecord) -> [[f32; 4]; 4] {
    foliage_cull_volume(
        record.unjittered_view_proj,
        [record.extent[0], record.extent[1]],
    )
}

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
#[cfg(test)]
#[derive(Clone, Copy)]
pub(super) struct BandedPlants<'a> {
    pub(super) plants: &'a [FoliageInstance],
    /// Tight world box of each plant at rest, when its mesh has one.
    pub(super) boxes: &'a [Option<ShadowBounds>],
    /// Each plant's place in the publication's tier index.
    pub(super) tiers: &'a [PlantTier],
    pub(super) casts_shadows: bool,
}

/// Source of projected heights for one view: either on-demand from a [`RadialView`] (O(1) per
/// visited plant, zero full-stand scan) or a precomputed slice (for existing unit tests).
#[derive(Clone, Copy)]
pub(in crate::draw) enum TierProj<'a> {
    View(Option<RadialView>),
    #[cfg(test)]
    Slice(&'a [f32]),
    #[cfg(not(test))]
    _Marker(std::marker::PhantomData<&'a ()>),
}

/// This frame's projected heights of every tiered plant in one view.
#[derive(Clone, Copy)]
pub(in crate::draw) struct TierFrame<'a> {
    pub(in crate::draw) index: &'a TierIndex,
    /// Projected height source for this view.
    pub(in crate::draw) proj: TierProj<'a>,
}

impl<'a> TierFrame<'a> {
    pub(in crate::draw) fn from_view(index: &'a TierIndex, view: Option<RadialView>) -> Self {
        Self {
            index,
            proj: TierProj::View(view),
        }
    }

    pub(in crate::draw) fn radial_view(self) -> Option<RadialView> {
        match self.proj {
            TierProj::View(view) => view,
            #[cfg(test)]
            TierProj::Slice(_) => None,
            #[cfg(not(test))]
            TierProj::_Marker(_) => None,
        }
    }

    pub(in crate::draw) fn cover(self, plant: PlantTier, was_active: bool) -> Cover {
        match self.proj {
            TierProj::View(view) => self.index.cover_for_view(view, plant, was_active).1,
            #[cfg(test)]
            TierProj::Slice(slice) => self.index.cover(slice, plant, was_active),
            #[cfg(not(test))]
            TierProj::_Marker(_) => Cover {
                admitted: false,
                lo: 0.0,
                hi: 0.0,
                sink: 0.0,
            },
        }
    }

    pub(in crate::draw) fn cover_and_px(self, plant: PlantTier, was_active: bool) -> (f32, Cover) {
        match self.proj {
            TierProj::View(view) => self.index.cover_for_view(view, plant, was_active),
            #[cfg(test)]
            TierProj::Slice(slice) => {
                let px = slice.get(plant.slot as usize).copied().unwrap_or(f32::NAN);
                (px, self.index.cover(slice, plant, was_active))
            }
            #[cfg(not(test))]
            TierProj::_Marker(_) => (
                f32::NAN,
                Cover {
                    admitted: false,
                    lo: 0.0,
                    hi: 0.0,
                    sink: 0.0,
                },
            ),
        }
    }
}

/// One requested view as staging sees it.
#[derive(Clone, Copy)]
pub(in crate::draw) struct StageView<'a> {
    /// The padded unjittered culling volume ([`foliage_cull_volume`]).
    pub(super) cull: [[f32; 4]; 4],
    /// Projected sizes for admission, coverage and root-sink.
    pub(super) tiers: TierFrame<'a>,
    pub(super) bypass_culling: bool,
    /// Horizontal wind displacement bound added to every box, in metres.
    pub(super) pad: f32,
}

/// Per-plant state of one view, retained between submitted frames.
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::draw) struct PlantHistory {
    /// The band admitted the plant, camera-visible, as a Sun-only caster or outside the
    /// frustum: its hysteresis.
    pub(in crate::draw) admitted: Vec<bool>,
    /// The plant was drawn in the view, so its C07 screen correspondence holds.
    pub(in crate::draw) drawn: Vec<bool>,
    /// Root-sink weight the plant was drawn with.
    pub(in crate::draw) sink: Vec<f32>,
    /// Share of the plant the view drew: its kept coverage times its root-sink weight (WP20).
    pub(in crate::draw) share: Vec<f32>,
}

#[cfg(test)]
impl PlantHistory {
    pub(in crate::draw) fn new(plants: usize) -> Self {
        Self {
            admitted: vec![false; plants],
            drawn: vec![false; plants],
            sink: vec![1.0; plants],
            share: vec![0.0; plants],
        }
    }

    pub(in crate::draw) fn clear(&mut self) {
        self.admitted.fill(false);
        self.drawn.fill(false);
        self.sink.fill(1.0);
        self.share.fill(0.0);
    }

    /// Commit `pending` as this frame's submitted state.
    pub(in crate::draw) fn commit(&mut self, pending: &Self) {
        self.admitted.copy_from_slice(&pending.admitted);
        self.drawn.copy_from_slice(&pending.drawn);
        self.sink.copy_from_slice(&pending.sink);
        self.share.copy_from_slice(&pending.share);
    }

    /// Record that the view draws plant `i` with `cover`.
    pub(in crate::draw) fn draw(&mut self, i: usize, cover: Cover) {
        self.drawn[i] = true;
        self.share[i] = (cover.hi - cover.lo) * cover.sink;
    }

    /// Plant `i` was drawn at least half whole in the submitted frame: if it is still in view
    /// and no longer drawn, a whole plant switched off in one frame.
    pub(in crate::draw) fn was_whole(&self, i: usize) -> bool {
        self.drawn[i] && self.share[i] >= WHOLE_SHARE
    }
}

/// Share of a plant at or above which stopping its draw in one frame counts as a whole drop.
pub(in crate::draw) const WHOLE_SHARE: f32 = 0.5;

/// Instances a banded batch stages for the main view: camera-visible plants first, then
/// Sun-only casters, with one caster box for each.
#[cfg(test)]
pub(super) struct MainSelection {
    pub(super) instances: Vec<Instance>,
    pub(super) casters: Vec<Caster>,
    /// Length of the camera-visible prefix of `instances`.
    pub(super) visible: u32,
    /// Camera-visible plants sinking out of their terminal tier.
    pub(super) fading: u32,
    /// Plants still in view that were drawn at least half whole and are not drawn now.
    pub(super) whole_drops: u32,
}

impl StageView<'_> {
    /// Whether a cell with these wind-expanded bounds is drawn in the view at all.
    pub(super) fn sees_cell(self, cell: Option<ShadowBounds>) -> bool {
        self.bypass_culling || cell.is_none_or(|bounds| bounds.overlaps_clip(self.cull))
    }

    pub(super) fn sees(self, plant_box: Option<ShadowBounds>) -> bool {
        self.bypass_culling || plant_box.is_none_or(|b| b.overlaps_clip(self.cull))
    }
}

#[cfg(test)]
impl BandedPlants<'_> {
    fn padded_box(&self, i: usize, pad: f32) -> Option<ShadowBounds> {
        self.boxes[i].and_then(|b| b.expanded([pad, 0.0, pad]))
    }

    /// Select main-view instances. `retained` is the submitted state of the previous frame, and
    /// `pending` receives this frame's: every admitted plant, in view or not, and which of them
    /// are drawn. Admission is evaluated for every plant, so a plant leaving the frustum for a
    /// frame keeps its hysteresis.
    pub(super) fn select_main(
        &self,
        view: StageView<'_>,
        cell_visible: bool,
        history: bool,
        retained: &PlantHistory,
        pending: &mut PlantHistory,
        stats: &mut crate::FoliageStagingStats,
    ) -> MainSelection {
        let count = self.plants.len() as u64;
        pending.clear();
        stats.history_entry_visits += count;
        stats.plants_tested += count;
        stats.groups_visited += 1;
        stats.distinct_entries_visited += count;
        stats.main_entry_visits += count;
        stats.plants_tested += count;
        let mut instances = Vec::with_capacity(self.plants.len());
        let mut casters = Vec::new();
        let mut sun_only = Vec::new();
        let mut sun_only_casters = Vec::new();
        let mut fading = 0;
        let mut whole_drops = 0;
        for (i, plant) in self.plants.iter().enumerate() {
            let cover = view.tiers.cover(self.tiers[i], retained.admitted[i]);
            if !cover.admitted {
                whole_drops += u32::from(
                    retained.was_whole(i)
                        && cell_visible
                        && view.sees(self.padded_box(i, view.pad)),
                );
                continue;
            }
            pending.admitted[i] = true;
            pending.sink[i] = cover.sink;
            let plant_box = self.padded_box(i, view.pad);
            let in_view = cell_visible && view.sees(plant_box);
            if !in_view && !self.casts_shadows {
                continue;
            }
            let corresponds = in_view && retained.drawn[i] && history;
            let previous_sink = if corresponds {
                retained.sink[i]
            } else {
                cover.sink
            };
            let instance = Instance::new(plant, corresponds, cover, previous_sink);
            stats.placements_derived += 1;
            let caster = Caster::new(plant_box, view.tiers.index.crown_m(self.tiers[i]));
            if in_view {
                pending.draw(i, cover);
                fading += u32::from(cover.terminal_fading());
                instances.push(instance);
                casters.push(caster);
            } else {
                stats.sun_entry_visits += 1;
                sun_only.push(instance);
                sun_only_casters.push(caster);
            }
        }
        let scratch = (instances.capacity() + sun_only.capacity()) * size_of::<Instance>()
            + (casters.capacity() + sun_only_casters.capacity()) * size_of::<Caster>();
        stats.peak_scratch_bytes = stats.peak_scratch_bytes.max(scratch as u64);
        let visible = u32::try_from(instances.len()).unwrap_or(0);
        instances.extend(sun_only);
        casters.extend(sun_only_casters);
        MainSelection {
            instances,
            casters,
            visible,
            fading,
            whole_drops,
        }
    }

    /// Select instances for one secondary view. Admission is evaluated for every plant, so its
    /// hysteresis survives a frame outside the view.
    pub(super) fn select_secondary(
        &self,
        view: StageView<'_>,
        cell_visible: bool,
        retained: &[bool],
        pending: &mut [bool],
        stats: &mut crate::FoliageStagingStats,
    ) -> Vec<Instance> {
        let count = self.plants.len() as u64;
        pending.fill(false);
        stats.history_entry_visits += count;
        stats.plants_tested += count;
        stats.groups_visited += 1;
        stats.secondary_entry_visits += count;
        stats.plants_tested += count;
        let mut instances = Vec::with_capacity(self.plants.len());
        for (i, plant) in self.plants.iter().enumerate() {
            let cover = view.tiers.cover(self.tiers[i], retained[i]);
            if !cover.admitted {
                continue;
            }
            pending[i] = true;
            if cell_visible && view.sees(self.padded_box(i, view.pad)) {
                instances.push(Instance::new(plant, false, cover, cover.sink));
                stats.placements_derived += 1;
            }
        }
        let scratch = instances.capacity() * size_of::<Instance>();
        stats.peak_scratch_bytes = stats.peak_scratch_bytes.max(scratch as u64);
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
