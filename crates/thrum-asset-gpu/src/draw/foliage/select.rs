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

use super::{Caster, caster_runs, geometry_casts};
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
        matches!(
            self.key,
            SunLayerKey::Cascade { slot: None, .. } | SunLayerKey::Refracted
        )
    }
}

/// This frame's on-demand projected height evaluator for one view.
#[derive(Clone, Copy)]
pub(in crate::draw) struct TierFrame<'a> {
    pub(in crate::draw) index: &'a TierIndex,
    view: Option<RadialView>,
}

impl<'a> TierFrame<'a> {
    pub(in crate::draw) fn from_view(index: &'a TierIndex, view: Option<RadialView>) -> Self {
        Self { index, view }
    }

    pub(in crate::draw) fn radial_view(self) -> Option<RadialView> {
        self.view
    }

    pub(in crate::draw) fn cover(self, plant: PlantTier, was_active: bool) -> Cover {
        self.index.cover_for_view(self.view, plant, was_active).1
    }

    pub(in crate::draw) fn cover_and_px(self, plant: PlantTier, was_active: bool) -> (f32, Cover) {
        self.index.cover_for_view(self.view, plant, was_active)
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

/// Share of a plant at or above which stopping its draw in one frame counts as a whole drop.
pub(in crate::draw) const WHOLE_SHARE: f32 = 0.5;

impl StageView<'_> {
    /// Whether a cell with these wind-expanded bounds is drawn in the view at all.
    pub(super) fn sees_cell(self, cell: Option<ShadowBounds>) -> bool {
        self.bypass_culling || cell.is_none_or(|bounds| bounds.overlaps_clip(self.cull))
    }

    pub(super) fn sees(self, plant_box: Option<ShadowBounds>) -> bool {
        self.bypass_culling || plant_box.is_none_or(|b| b.overlaps_clip(self.cull))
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

#[cfg(test)]
pub(super) mod test_select {
    use thrum_render::contribution::ShadowBounds;

    use super::{StageView, WHOLE_SHARE};
    use crate::draw::foliage::{Caster, Instance};
    use crate::foliage::{Cover, FoliageInstance, PlantTier};

    /// The plants of one geometry batch as exhaustive tests read them.
    #[derive(Clone, Copy)]
    pub(in crate::draw::foliage) struct BandedPlants<'a> {
        pub(in crate::draw::foliage) plants: &'a [FoliageInstance],
        pub(in crate::draw::foliage) boxes: &'a [Option<ShadowBounds>],
        pub(in crate::draw::foliage) tiers: &'a [PlantTier],
        pub(in crate::draw::foliage) casts_shadows: bool,
    }

    /// Per-plant dense state of one view, used by exhaustive selection tests.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(in crate::draw::foliage) struct PlantHistory {
        pub(in crate::draw::foliage) admitted: Vec<bool>,
        pub(in crate::draw::foliage) drawn: Vec<bool>,
        pub(in crate::draw::foliage) sink: Vec<f32>,
        pub(in crate::draw::foliage) share: Vec<f32>,
    }

    impl PlantHistory {
        pub(in crate::draw::foliage) fn new(plants: usize) -> Self {
            Self {
                admitted: vec![false; plants],
                drawn: vec![false; plants],
                sink: vec![1.0; plants],
                share: vec![0.0; plants],
            }
        }

        pub(in crate::draw::foliage) fn clear(&mut self) {
            self.admitted.fill(false);
            self.drawn.fill(false);
            self.sink.fill(1.0);
            self.share.fill(0.0);
        }

        pub(in crate::draw::foliage) fn commit(&mut self, pending: &Self) {
            self.admitted.copy_from_slice(&pending.admitted);
            self.drawn.copy_from_slice(&pending.drawn);
            self.sink.copy_from_slice(&pending.sink);
            self.share.copy_from_slice(&pending.share);
        }

        pub(in crate::draw::foliage) fn draw(&mut self, i: usize, cover: Cover) {
            self.drawn[i] = true;
            self.share[i] = (cover.hi - cover.lo) * cover.sink;
        }

        pub(in crate::draw::foliage) fn was_whole(&self, i: usize) -> bool {
            self.drawn[i] && self.share[i] >= WHOLE_SHARE
        }
    }

    pub(in crate::draw::foliage) struct MainSelection {
        pub(in crate::draw::foliage) instances: Vec<Instance>,
        pub(in crate::draw::foliage) casters: Vec<Caster>,
        pub(in crate::draw::foliage) visible: u32,
        pub(in crate::draw::foliage) fading: u32,
        pub(in crate::draw::foliage) whole_drops: u32,
    }

    impl BandedPlants<'_> {
        fn padded_box(&self, i: usize, pad: f32) -> Option<ShadowBounds> {
            self.boxes[i].and_then(|b| b.expanded([pad, 0.0, pad]))
        }

        pub(in crate::draw::foliage) fn select_main(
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

        pub(in crate::draw::foliage) fn select_secondary(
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
            instances
        }
    }
}
