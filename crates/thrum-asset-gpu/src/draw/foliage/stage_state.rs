//! Device-free production staging state for banded foliage geometry and crown impostor batches (WP5).
//!
//! Both [`super::Batch`] and [`super::impostor::BoundImpostorBatch`] delegate all per-frame
//! admission, history, spatial candidate discovery and buffer dirty-checking to these structs,
//! so device-free unit tests exercise the exact production staging paths.

use std::sync::Arc;

use glam::Vec3;
use thrum_render::contribution::SunCasterVolume;

use crate::FoliageStagingStats;
use crate::foliage::{
    Cover, CrownViewTable, FoliageDetailBand, PlantTier, RadialView, TierIndex,
    select_octahedral_triangle,
};

use super::impostor::{ImpostorCaster, ImpostorInstanceGpu, impostor_role};
use super::select::{StageView, TierFrame};
use super::spatial::{PreparedPlant, QueryParams, SparseBoolSet, SparsePlantHistory, SpatialIndex};
use super::{Caster, Instance};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RadialKey {
    eye: [u32; 3],
    focal_px: u32,
}

impl RadialKey {
    fn from_opt(view: Option<RadialView>) -> Option<Self> {
        view.map(|v| Self {
            eye: v.eye().to_array().map(f32::to_bits),
            focal_px: v.focal_px().to_bits(),
        })
    }
}

fn mat_bits(m: [[f32; 4]; 4]) -> [[u32; 4]; 4] {
    m.map(|col| col.map(f32::to_bits))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GeometryMainKey {
    radial: Option<RadialKey>,
    cull: [[u32; 4]; 4],
    pad_bits: u32,
    bypass_culling: bool,
    has_history: bool,
    retained_gen: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ReceiversKey(Option<SunCasterVolume>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SecondaryViewKey {
    radial: Option<RadialKey>,
    cull: [[u32; 4]; 4],
    pad_bits: u32,
    bypass_culling: bool,
    retained_gen: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ImpostorMainKey {
    radial: Option<RadialKey>,
    cull: [[u32; 4]; 4],
    pad_bits: u32,
    bypass_culling: bool,
    has_history: bool,
    retained_gen: u64,
    coarse_for_geometry: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ImpostorShadowKey {
    radial: Option<RadialKey>,
    pad_bits: u32,
    retained_gen: u64,
    coarse_for_geometry: bool,
    toward_sun: [u32; 3],
}

/// Result of staging a geometry batch's main view.
#[derive(Clone, Copy, Debug)]
pub(in crate::draw) struct GeometryMainOutcome {
    pub(in crate::draw) write_buffer: bool,
    pub(in crate::draw) visible_count: u32,
    pub(in crate::draw) caster_count: u32,
    pub(in crate::draw) fading: u32,
    pub(in crate::draw) whole_drops: u32,
}

/// Result of staging an impostor batch's main and Sun-caster views.
#[derive(Clone, Copy, Debug)]
pub(in crate::draw) struct ImpostorMainOutcome {
    pub(in crate::draw) write_main: bool,
    pub(in crate::draw) write_shadow: bool,
    pub(in crate::draw) main_count: u32,
    pub(in crate::draw) shadow_count: u32,
    pub(in crate::draw) transition_count: u64,
    pub(in crate::draw) whole_drops: u32,
}

struct SecondaryGeometrySlot {
    retained: SparseBoolSet,
    pending: SparseBoolSet,
    staged_key: Option<SecondaryViewKey>,
    uploaded_key: Option<SecondaryViewKey>,
    uploaded: Vec<Instance>,
    scratch: Vec<Instance>,
    buffer_initialized: bool,
    staged_dirty: bool,
    active_count: u32,
}

impl SecondaryGeometrySlot {
    fn new(len: usize) -> Self {
        Self {
            retained: SparseBoolSet::new(len),
            pending: SparseBoolSet::new(len),
            staged_key: None,
            uploaded_key: None,
            uploaded: Vec::new(),
            scratch: Vec::new(),
            buffer_initialized: false,
            staged_dirty: false,
            active_count: 0,
        }
    }
}

/// Production CPU staging state for one geometry [`super::Batch`].
pub(in crate::draw) struct GeometryStageState {
    pub(in crate::draw) prepared: Vec<PreparedPlant>,
    pub(in crate::draw) tiers: Vec<PlantTier>,
    pub(in crate::draw) spatial: SpatialIndex,
    pub(in crate::draw) detail: Option<FoliageDetailBand>,
    pub(in crate::draw) casts_shadows: bool,
    main_retained: SparsePlantHistory,
    main_pending: SparsePlantHistory,
    main_staged_key: Option<GeometryMainKey>,
    main_uploaded_key: Option<GeometryMainKey>,
    main_receivers_key: Option<ReceiversKey>,
    main_uploaded: Vec<Instance>,
    main_buffer_initialized: bool,
    main_staged_dirty: bool,
    main_visible_count: u32,
    main_caster_count: u32,
    main_fading: u32,
    main_whole_drops: u32,
    pub(in crate::draw) caster_boxes: Vec<Caster>,
    caster_indices: Vec<u32>,
    visited_this_frame: SparseBoolSet,
    scratch_candidates: Vec<u32>,
    scratch_instances: Vec<Instance>,
    scratch_sun_only: Vec<Instance>,
    scratch_casters: Vec<Caster>,
    scratch_caster_indices: Vec<u32>,
    scratch_sun_only_casters: Vec<Caster>,
    scratch_sun_only_caster_indices: Vec<u32>,
    secondary: Vec<SecondaryGeometrySlot>,
}

impl GeometryStageState {
    pub(in crate::draw) fn new(
        prepared: Vec<PreparedPlant>,
        detail: Option<FoliageDetailBand>,
        casts_shadows: bool,
        secondary_slots: usize,
    ) -> Self {
        let len = prepared.len();
        Self {
            prepared,
            tiers: Vec::new(),
            spatial: SpatialIndex::default(),
            detail,
            casts_shadows,
            main_retained: SparsePlantHistory::new(len),
            main_pending: SparsePlantHistory::new(len),
            main_staged_key: None,
            main_uploaded_key: None,
            main_receivers_key: None,
            main_uploaded: Vec::new(),
            main_buffer_initialized: false,
            main_staged_dirty: false,
            main_visible_count: 0,
            main_caster_count: 0,
            main_fading: 0,
            main_whole_drops: 0,
            caster_boxes: Vec::new(),
            caster_indices: Vec::new(),
            visited_this_frame: SparseBoolSet::new(len),
            scratch_candidates: Vec::new(),
            scratch_instances: Vec::new(),
            scratch_sun_only: Vec::new(),
            scratch_casters: Vec::new(),
            scratch_caster_indices: Vec::new(),
            scratch_sun_only_casters: Vec::new(),
            scratch_sun_only_caster_indices: Vec::new(),
            secondary: (0..secondary_slots)
                .map(|_| SecondaryGeometrySlot::new(len))
                .collect(),
        }
    }

    pub(in crate::draw) fn set_tiers(&mut self, tiers: Vec<PlantTier>, index: &TierIndex) {
        self.spatial = SpatialIndex::build(&self.prepared, &tiers, index);
        self.tiers = tiers;
    }

    pub(in crate::draw) fn prepared_bytes(&self) -> u64 {
        (self.prepared.capacity() * size_of::<PreparedPlant>()) as u64
    }

    pub(in crate::draw) fn index_bytes(&self) -> u64 {
        self.spatial.index_bytes()
    }

    pub(in crate::draw) fn main_uploaded_slice(&self) -> &[Instance] {
        &self.main_uploaded
    }

    pub(in crate::draw) fn secondary_uploaded_slice(&self, slot: usize) -> &[Instance] {
        &self.secondary[slot].uploaded
    }

    pub(in crate::draw) fn stage_main(
        &mut self,
        view: StageView<'_>,
        cell_visible: bool,
        has_history: bool,
        receivers: Option<&SunCasterVolume>,
        stats: &mut FoliageStagingStats,
    ) -> GeometryMainOutcome {
        self.visited_this_frame.clear();
        let key = GeometryMainKey {
            radial: RadialKey::from_opt(view.tiers.radial_view()),
            cull: mat_bits(view.cull),
            pad_bits: view.pad.to_bits(),
            bypass_culling: view.bypass_culling,
            has_history,
            retained_gen: self.main_retained.generation(),
        };
        let rkey = ReceiversKey(receivers.copied());

        if self.main_staged_key == Some(key) && self.main_uploaded_key == Some(key) {
            if self.main_receivers_key != Some(rkey) {
                let n = self.caster_boxes.len() as u64;
                stats.sun_entry_visits += n;
                stats.plants_tested += n;
                for (&idx_u32, caster) in self.caster_indices.iter().zip(&mut self.caster_boxes) {
                    if self.visited_this_frame.insert(idx_u32 as usize) {
                        stats.distinct_entries_visited += 1;
                    }
                    *caster = caster.with_receivers(receivers);
                }
                self.main_receivers_key = Some(rkey);
            }
            return GeometryMainOutcome {
                write_buffer: false,
                visible_count: self.main_visible_count,
                caster_count: self.main_caster_count,
                fading: self.main_fading,
                whole_drops: self.main_whole_drops,
            };
        }

        self.main_pending.clear();
        self.scratch_candidates.clear();
        self.spatial.query(
            QueryParams {
                view: view.tiers.radial_view(),
                casts_shadows: self.casts_shadows,
                coarse_for_geometry: false,
                is_impostor: false,
                is_secondary: false,
            },
            &mut self.scratch_candidates,
            &mut stats.groups_visited,
        );
        self.scratch_candidates
            .extend_from_slice(self.main_retained.active_indices());
        self.scratch_candidates.sort_unstable();
        self.scratch_candidates.dedup();

        let cand_len = self.scratch_candidates.len() as u64;
        for &idx_u32 in &self.scratch_candidates {
            if self.visited_this_frame.insert(idx_u32 as usize) {
                stats.distinct_entries_visited += 1;
            }
        }
        stats.main_entry_visits += cand_len;
        stats.plants_tested += cand_len;

        self.scratch_instances.clear();
        self.scratch_sun_only.clear();
        self.scratch_casters.clear();
        self.scratch_caster_indices.clear();
        self.scratch_sun_only_casters.clear();
        self.scratch_sun_only_caster_indices.clear();

        let mut fading = 0_u32;
        let mut whole_drops = 0_u32;

        for &idx_u32 in &self.scratch_candidates {
            let i = idx_u32 as usize;
            let cover = view
                .tiers
                .cover(self.tiers[i], self.main_retained.admitted(i));
            let plant_box = self.prepared[i]
                .rest_box
                .and_then(|b| b.expanded([view.pad, 0.0, view.pad]));
            if !cover.admitted {
                whole_drops += u32::from(
                    self.main_retained.was_whole(i) && cell_visible && view.sees(plant_box),
                );
                continue;
            }
            self.main_pending.set_admitted(i, cover.sink);
            let in_view = cell_visible && view.sees(plant_box);
            if !in_view && !self.casts_shadows {
                continue;
            }
            let corresponds = in_view && self.main_retained.drawn(i) && has_history;
            let previous_sink = if corresponds {
                self.main_retained.sink(i)
            } else {
                cover.sink
            };
            let instance =
                Instance::from_prepared(&self.prepared[i], corresponds, cover, previous_sink);
            let caster = Caster::new(plant_box, view.tiers.index.crown_m(self.tiers[i]))
                .with_receivers(receivers);
            if in_view {
                self.main_pending.draw(i, cover);
                fading += u32::from(cover.terminal_fading());
                self.scratch_instances.push(instance);
                self.scratch_casters.push(caster);
                self.scratch_caster_indices.push(idx_u32);
            } else {
                stats.sun_entry_visits += 1;
                self.scratch_sun_only.push(instance);
                self.scratch_sun_only_casters.push(caster);
                self.scratch_sun_only_caster_indices.push(idx_u32);
            }
        }

        let visible_count = u32::try_from(self.scratch_instances.len()).unwrap_or(0);
        self.scratch_instances
            .extend_from_slice(&self.scratch_sun_only);
        self.scratch_casters
            .extend_from_slice(&self.scratch_sun_only_casters);
        self.scratch_caster_indices
            .extend_from_slice(&self.scratch_sun_only_caster_indices);
        let caster_count = u32::try_from(self.scratch_instances.len()).unwrap_or(0);

        let scratch_bytes = self.scratch_candidates.capacity() * size_of::<u32>()
            + (self.scratch_instances.capacity() + self.scratch_sun_only.capacity())
                * size_of::<Instance>()
            + (self.scratch_casters.capacity() + self.scratch_sun_only_casters.capacity())
                * size_of::<Caster>()
            + (self.scratch_caster_indices.capacity()
                + self.scratch_sun_only_caster_indices.capacity())
                * size_of::<u32>();
        stats.peak_scratch_bytes = stats.peak_scratch_bytes.max(scratch_bytes as u64);

        let write_buffer = if self.main_buffer_initialized {
            let eq = slices_equal_counted(
                &self.scratch_instances,
                &self.main_uploaded,
                &mut stats.comparison_entry_visits,
                &mut stats.plants_tested,
            );
            if eq {
                false
            } else {
                std::mem::swap(&mut self.scratch_instances, &mut self.main_uploaded);
                !self.main_uploaded.is_empty()
            }
        } else {
            std::mem::swap(&mut self.scratch_instances, &mut self.main_uploaded);
            self.main_buffer_initialized = true;
            !self.main_uploaded.is_empty()
        };

        std::mem::swap(&mut self.scratch_casters, &mut self.caster_boxes);
        std::mem::swap(&mut self.scratch_caster_indices, &mut self.caster_indices);
        self.main_staged_key = Some(key);
        self.main_uploaded_key = Some(key);
        self.main_receivers_key = Some(rkey);
        self.main_staged_dirty = true;
        self.main_visible_count = visible_count;
        self.main_caster_count = caster_count;
        self.main_fading = fading;
        self.main_whole_drops = whole_drops;

        GeometryMainOutcome {
            write_buffer,
            visible_count,
            caster_count,
            fading,
            whole_drops,
        }
    }

    /// Mark secondary slot `slot` absent this frame (zero active count while retaining both
    /// `staged_key` and `uploaded_key` for committed views so a half-rate mirror returning at
    /// the exact same view reuses its buffer with zero visits; if the previous stage was
    /// discarded before going absent, clear `staged_key` so returning re-stages and commits).
    pub(in crate::draw) fn mark_secondary_absent(&mut self, slot: usize) {
        if let Some(s) = self.secondary.get_mut(slot) {
            s.active_count = 0;
            if s.staged_dirty {
                s.staged_key = None;
                s.staged_dirty = false;
            }
        }
    }

    /// Stage secondary slot `slot`. Returns `(write_buffer, active_count)`.
    pub(in crate::draw) fn stage_secondary_slot(
        &mut self,
        slot: usize,
        view: StageView<'_>,
        cell_visible: bool,
        stats: &mut FoliageStagingStats,
    ) -> (bool, u32) {
        let Some(sec) = self.secondary.get_mut(slot) else {
            return (false, 0);
        };
        let key = SecondaryViewKey {
            radial: RadialKey::from_opt(view.tiers.radial_view()),
            cull: mat_bits(view.cull),
            pad_bits: view.pad.to_bits(),
            bypass_culling: view.bypass_culling,
            retained_gen: sec.retained.generation(),
        };
        if sec.staged_key == Some(key) && sec.uploaded_key == Some(key) {
            sec.active_count = u32::try_from(sec.uploaded.len()).unwrap_or(0);
            return (false, sec.active_count);
        }

        sec.pending.clear();
        self.scratch_candidates.clear();
        self.spatial.query(
            QueryParams {
                view: view.tiers.radial_view(),
                casts_shadows: false,
                coarse_for_geometry: false,
                is_impostor: false,
                is_secondary: true,
            },
            &mut self.scratch_candidates,
            &mut stats.groups_visited,
        );
        self.scratch_candidates
            .extend_from_slice(sec.retained.active_indices());
        self.scratch_candidates.sort_unstable();
        self.scratch_candidates.dedup();

        let cand_len = self.scratch_candidates.len() as u64;
        for &idx_u32 in &self.scratch_candidates {
            if self.visited_this_frame.insert(idx_u32 as usize) {
                stats.distinct_entries_visited += 1;
            }
        }
        stats.secondary_entry_visits += cand_len;
        stats.plants_tested += cand_len;

        sec.scratch.clear();
        for &idx_u32 in &self.scratch_candidates {
            let i = idx_u32 as usize;
            let cover = view.tiers.cover(self.tiers[i], sec.retained.contains(i));
            if !cover.admitted {
                continue;
            }
            sec.pending.insert(i);
            let plant_box = self.prepared[i]
                .rest_box
                .and_then(|b| b.expanded([view.pad, 0.0, view.pad]));
            if cell_visible && view.sees(plant_box) {
                sec.scratch.push(Instance::from_prepared(
                    &self.prepared[i],
                    false,
                    cover,
                    cover.sink,
                ));
            }
        }

        let scratch_bytes = self.scratch_candidates.capacity() * size_of::<u32>()
            + sec.scratch.capacity() * size_of::<Instance>();
        stats.peak_scratch_bytes = stats.peak_scratch_bytes.max(scratch_bytes as u64);

        let write_buffer = if sec.buffer_initialized {
            let eq = slices_equal_counted(
                &sec.scratch,
                &sec.uploaded,
                &mut stats.comparison_entry_visits,
                &mut stats.plants_tested,
            );
            if eq {
                false
            } else {
                std::mem::swap(&mut sec.scratch, &mut sec.uploaded);
                !sec.uploaded.is_empty()
            }
        } else {
            std::mem::swap(&mut sec.scratch, &mut sec.uploaded);
            sec.buffer_initialized = true;
            !sec.uploaded.is_empty()
        };

        let active_count = u32::try_from(sec.uploaded.len()).unwrap_or(0);
        sec.active_count = active_count;
        sec.staged_key = Some(key);
        sec.uploaded_key = Some(key);
        sec.staged_dirty = true;
        (write_buffer, active_count)
    }

    pub(in crate::draw) fn submitted(&mut self, stats: &mut FoliageStagingStats) {
        if self.detail.is_none() {
            return;
        }
        if self.main_staged_dirty {
            let mut visits = 0_u64;
            self.main_retained
                .commit_from(&self.main_pending, &mut visits);
            stats.history_entry_visits += visits;
            stats.plants_tested += visits;
            self.main_staged_dirty = false;
        }
        for sec in &mut self.secondary {
            if sec.staged_dirty {
                let mut visits = 0_u64;
                sec.retained.commit_from(&sec.pending, &mut visits);
                stats.history_entry_visits += visits;
                stats.plants_tested += visits;
                sec.staged_dirty = false;
            }
        }
    }
}

struct SecondaryImpostorSlot {
    retained: SparseBoolSet,
    pending: SparseBoolSet,
    staged_key: Option<SecondaryViewKey>,
    uploaded_key: Option<SecondaryViewKey>,
    uploaded: Vec<ImpostorInstanceGpu>,
    scratch: Vec<ImpostorInstanceGpu>,
    buffer_initialized: bool,
    staged_dirty: bool,
    active_count: u32,
    transition_count: u64,
}

impl SecondaryImpostorSlot {
    fn new(len: usize) -> Self {
        Self {
            retained: SparseBoolSet::new(len),
            pending: SparseBoolSet::new(len),
            staged_key: None,
            uploaded_key: None,
            uploaded: Vec::new(),
            scratch: Vec::new(),
            buffer_initialized: false,
            staged_dirty: false,
            active_count: 0,
            transition_count: 0,
        }
    }
}

/// Production CPU staging state for one [`super::impostor::BoundImpostorBatch`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent shadow, buffer-initialization and dirty flags"
)]
pub(in crate::draw) struct ImpostorStageState {
    pub(in crate::draw) prepared: Vec<PreparedPlant>,
    pub(in crate::draw) view_table: Arc<CrownViewTable>,
    pub(in crate::draw) tiers: Vec<PlantTier>,
    pub(in crate::draw) geometry_casts_plant: Vec<bool>,
    pub(in crate::draw) spatial: SpatialIndex,
    pub(in crate::draw) casts_shadows: bool,
    main_retained: SparsePlantHistory,
    main_pending: SparsePlantHistory,
    main_staged_key: Option<ImpostorMainKey>,
    main_uploaded_key: Option<ImpostorMainKey>,
    shadow_staged_key: Option<ImpostorShadowKey>,
    shadow_uploaded_key: Option<ImpostorShadowKey>,
    shadow_receivers_key: Option<ReceiversKey>,
    main_uploaded: Vec<ImpostorInstanceGpu>,
    shadow_uploaded: Vec<ImpostorInstanceGpu>,
    main_buffer_initialized: bool,
    shadow_buffer_initialized: bool,
    main_staged_dirty: bool,
    main_count: u32,
    shadow_count: u32,
    main_transition: u64,
    main_whole_drops: u32,
    /// Cached `(entry_index, cover)` for each staged Sun caster so a Sun-only direction change
    /// re-stages `shadow_instances` without touching main instances or non-casters.
    cached_caster_entries: Vec<(u32, Cover)>,
    pub(in crate::draw) shadow_boxes: Vec<ImpostorCaster>,
    visited_this_frame: SparseBoolSet,
    scratch_candidates: Vec<u32>,
    scratch_main: Vec<ImpostorInstanceGpu>,
    scratch_shadow: Vec<ImpostorInstanceGpu>,
    scratch_boxes: Vec<ImpostorCaster>,
    secondary: Vec<SecondaryImpostorSlot>,
}

impl ImpostorStageState {
    pub(in crate::draw) fn new(
        prepared: Vec<PreparedPlant>,
        view_table: Arc<CrownViewTable>,
        casts_shadows: bool,
        secondary_slots: usize,
    ) -> Self {
        let len = prepared.len();
        Self {
            prepared,
            view_table,
            tiers: Vec::new(),
            geometry_casts_plant: Vec::new(),
            spatial: SpatialIndex::default(),
            casts_shadows,
            main_retained: SparsePlantHistory::new(len),
            main_pending: SparsePlantHistory::new(len),
            main_staged_key: None,
            main_uploaded_key: None,
            shadow_staged_key: None,
            shadow_uploaded_key: None,
            shadow_receivers_key: None,
            main_uploaded: Vec::new(),
            shadow_uploaded: Vec::new(),
            main_buffer_initialized: false,
            shadow_buffer_initialized: false,
            main_staged_dirty: false,
            main_count: 0,
            shadow_count: 0,
            main_transition: 0,
            main_whole_drops: 0,
            cached_caster_entries: Vec::new(),
            shadow_boxes: Vec::new(),
            visited_this_frame: SparseBoolSet::new(len),
            scratch_candidates: Vec::new(),
            scratch_main: Vec::new(),
            scratch_shadow: Vec::new(),
            scratch_boxes: Vec::new(),
            secondary: (0..secondary_slots)
                .map(|_| SecondaryImpostorSlot::new(len))
                .collect(),
        }
    }

    pub(in crate::draw) fn set_tiers(
        &mut self,
        tiers: Vec<PlantTier>,
        index: &TierIndex,
        geometry_casts_plant: Vec<bool>,
    ) {
        self.spatial = SpatialIndex::build(&self.prepared, &tiers, index);
        self.tiers = tiers;
        self.geometry_casts_plant = geometry_casts_plant;
    }

    pub(in crate::draw) fn prepared_bytes(&self) -> u64 {
        (self.prepared.capacity() * size_of::<PreparedPlant>()) as u64
    }

    pub(in crate::draw) fn index_bytes(&self) -> u64 {
        self.spatial.index_bytes()
    }

    pub(in crate::draw) fn main_uploaded_slice(&self) -> &[ImpostorInstanceGpu] {
        &self.main_uploaded
    }

    pub(in crate::draw) fn shadow_uploaded_slice(&self) -> &[ImpostorInstanceGpu] {
        &self.shadow_uploaded
    }

    pub(in crate::draw) fn secondary_uploaded_slice(&self, slot: usize) -> &[ImpostorInstanceGpu] {
        &self.secondary[slot].uploaded
    }

    fn build_instance(
        &self,
        i: usize,
        toward: [f32; 3],
        history_valid: bool,
        cover: Cover,
    ) -> ImpostorInstanceGpu {
        let p = &self.prepared[i];
        let (tri, weights) = select_octahedral_triangle(&self.view_table, toward, p.yaw_degrees);
        ImpostorInstanceGpu::from_prepared(p, tri, weights, history_valid, cover)
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::fn_params_excessive_bools,
        reason = "mirrors the exact inputs and fast/active paths of BoundImpostorBatch::stage"
    )]
    pub(in crate::draw) fn stage_main(
        &mut self,
        eye: Vec3,
        cull: [[f32; 4]; 4],
        cell_visible: bool,
        pad: f32,
        bypass_culling: bool,
        has_history: bool,
        coarse_for_geometry: bool,
        toward_sun: [f32; 3],
        receivers: Option<&SunCasterVolume>,
        tiers: TierFrame<'_>,
        stats: &mut FoliageStagingStats,
    ) -> ImpostorMainOutcome {
        self.visited_this_frame.clear();
        let radial_key = RadialKey::from_opt(tiers.radial_view());
        let cull_bits = mat_bits(cull);
        let pad_bits = pad.to_bits();
        let retained_gen = self.main_retained.generation();
        let main_key = ImpostorMainKey {
            radial: radial_key,
            cull: cull_bits,
            pad_bits,
            bypass_culling,
            has_history,
            retained_gen,
            coarse_for_geometry,
        };
        let shadow_key = ImpostorShadowKey {
            radial: radial_key,
            pad_bits,
            retained_gen,
            coarse_for_geometry,
            toward_sun: toward_sun.map(f32::to_bits),
        };
        let rkey = ReceiversKey(receivers.copied());

        let main_clean =
            self.main_staged_key == Some(main_key) && self.main_uploaded_key == Some(main_key);
        let shadow_clean = self.shadow_staged_key == Some(shadow_key)
            && self.shadow_uploaded_key == Some(shadow_key);

        if main_clean && shadow_clean {
            if self.shadow_receivers_key != Some(rkey) {
                let n = self.shadow_boxes.len() as u64;
                stats.sun_entry_visits += n;
                stats.plants_tested += n;
                for (&(idx_u32, _), box_entry) in self
                    .cached_caster_entries
                    .iter()
                    .zip(&mut self.shadow_boxes)
                {
                    if self.visited_this_frame.insert(idx_u32 as usize) {
                        stats.distinct_entries_visited += 1;
                    }
                    box_entry.caster = box_entry.caster.with_receivers(receivers);
                }
                self.shadow_receivers_key = Some(rkey);
            }
            return ImpostorMainOutcome {
                write_main: false,
                write_shadow: false,
                main_count: self.main_count,
                shadow_count: self.shadow_count,
                transition_count: self.main_transition,
                whole_drops: self.main_whole_drops,
            };
        }

        // Camera/history unchanged, only Sun direction changed: re-stage shadow instances only!
        if main_clean {
            self.scratch_shadow.clear();
            let n = self.cached_caster_entries.len() as u64;
            stats.sun_entry_visits += n;
            stats.plants_tested += n;
            for &(idx_u32, cover) in &self.cached_caster_entries {
                if self.visited_this_frame.insert(idx_u32 as usize) {
                    stats.distinct_entries_visited += 1;
                }
                self.scratch_shadow.push(self.build_instance(
                    idx_u32 as usize,
                    toward_sun,
                    false,
                    cover,
                ));
            }
            if self.shadow_receivers_key != Some(rkey) {
                let box_n = self.shadow_boxes.len() as u64;
                stats.sun_entry_visits += box_n;
                stats.plants_tested += box_n;
                for box_entry in &mut self.shadow_boxes {
                    box_entry.caster = box_entry.caster.with_receivers(receivers);
                }
                self.shadow_receivers_key = Some(rkey);
            }
            let write_shadow = if self.shadow_buffer_initialized {
                let eq = slices_equal_counted(
                    &self.scratch_shadow,
                    &self.shadow_uploaded,
                    &mut stats.comparison_entry_visits,
                    &mut stats.plants_tested,
                );
                if eq {
                    false
                } else {
                    std::mem::swap(&mut self.scratch_shadow, &mut self.shadow_uploaded);
                    !self.shadow_uploaded.is_empty()
                }
            } else {
                std::mem::swap(&mut self.scratch_shadow, &mut self.shadow_uploaded);
                self.shadow_buffer_initialized = true;
                !self.shadow_uploaded.is_empty()
            };
            self.shadow_staged_key = Some(shadow_key);
            self.shadow_uploaded_key = Some(shadow_key);
            return ImpostorMainOutcome {
                write_main: false,
                write_shadow,
                main_count: self.main_count,
                shadow_count: self.shadow_count,
                transition_count: self.main_transition,
                whole_drops: self.main_whole_drops,
            };
        }

        self.main_pending.clear();
        self.scratch_candidates.clear();
        self.spatial.query(
            QueryParams {
                view: tiers.radial_view(),
                casts_shadows: self.casts_shadows,
                coarse_for_geometry,
                is_impostor: true,
                is_secondary: false,
            },
            &mut self.scratch_candidates,
            &mut stats.groups_visited,
        );
        self.scratch_candidates
            .extend_from_slice(self.main_retained.active_indices());
        self.scratch_candidates.sort_unstable();
        self.scratch_candidates.dedup();

        let cand_len = self.scratch_candidates.len() as u64;
        for &idx_u32 in &self.scratch_candidates {
            if self.visited_this_frame.insert(idx_u32 as usize) {
                stats.distinct_entries_visited += 1;
            }
        }
        stats.main_entry_visits += cand_len;
        stats.plants_tested += cand_len;

        self.scratch_main.clear();
        self.scratch_shadow.clear();
        self.scratch_boxes.clear();
        self.cached_caster_entries.clear();

        let mut transition_count = 0_u64;
        let mut whole_drops = 0_u32;

        for &idx_u32 in &self.scratch_candidates {
            let i = idx_u32 as usize;
            let (px, cover) = tiers.cover_and_px(self.tiers[i], self.main_retained.admitted(i));
            let sized = !px.is_nan();
            let Some(role) = impostor_role(
                sized.then_some(cover),
                self.casts_shadows,
                coarse_for_geometry,
            ) else {
                continue;
            };
            if role.admitted {
                self.main_pending.set_admitted(i, 1.0);
            }
            let base_box = self.prepared[i].rest_box.expect("impostor rest box");
            let p_box = base_box.expanded([pad, 0.0, pad]).unwrap_or(base_box);
            if role.casts {
                stats.sun_entry_visits += 1;
                self.scratch_boxes.push(ImpostorCaster {
                    caster: Caster::new(Some(p_box), tiers.index.crown_m(self.tiers[i]))
                        .with_receivers(receivers),
                    coarse: role.coarse,
                    partner: self.geometry_casts_plant.get(i).copied().unwrap_or(false),
                });
                self.cached_caster_entries.push((idx_u32, cover));
                self.scratch_shadow
                    .push(self.build_instance(i, toward_sun, false, cover));
            }
            let in_view = cell_visible && (bypass_culling || p_box.overlaps_clip(cull));
            if !(role.admitted && in_view) {
                whole_drops +=
                    u32::from(!role.admitted && in_view && self.main_retained.was_whole(i));
                continue;
            }
            self.main_pending.draw(i, cover);
            if cover.lo > 0.0 {
                transition_count += 1;
            }
            let to_eye = (eye - Vec3::from_array(self.prepared[i].pivot)).normalize_or_zero();
            self.scratch_main.push(self.build_instance(
                i,
                to_eye.to_array(),
                self.main_retained.drawn(i) && has_history,
                cover,
            ));
        }

        let scratch_bytes = self.scratch_candidates.capacity() * size_of::<u32>()
            + (self.scratch_main.capacity() + self.scratch_shadow.capacity())
                * size_of::<ImpostorInstanceGpu>()
            + self.scratch_boxes.capacity() * size_of::<ImpostorCaster>();
        stats.peak_scratch_bytes = stats.peak_scratch_bytes.max(scratch_bytes as u64);

        let write_main = if self.main_buffer_initialized {
            let eq = slices_equal_counted(
                &self.scratch_main,
                &self.main_uploaded,
                &mut stats.comparison_entry_visits,
                &mut stats.plants_tested,
            );
            if eq {
                false
            } else {
                std::mem::swap(&mut self.scratch_main, &mut self.main_uploaded);
                !self.main_uploaded.is_empty()
            }
        } else {
            std::mem::swap(&mut self.scratch_main, &mut self.main_uploaded);
            self.main_buffer_initialized = true;
            !self.main_uploaded.is_empty()
        };

        let write_shadow = if self.shadow_buffer_initialized {
            let eq = slices_equal_counted(
                &self.scratch_shadow,
                &self.shadow_uploaded,
                &mut stats.comparison_entry_visits,
                &mut stats.plants_tested,
            );
            if eq {
                false
            } else {
                std::mem::swap(&mut self.scratch_shadow, &mut self.shadow_uploaded);
                !self.shadow_uploaded.is_empty()
            }
        } else {
            std::mem::swap(&mut self.scratch_shadow, &mut self.shadow_uploaded);
            self.shadow_buffer_initialized = true;
            !self.shadow_uploaded.is_empty()
        };

        std::mem::swap(&mut self.scratch_boxes, &mut self.shadow_boxes);
        self.main_count = u32::try_from(self.main_uploaded.len()).unwrap_or(0);
        self.shadow_count = u32::try_from(self.shadow_uploaded.len()).unwrap_or(0);
        self.main_transition = transition_count;
        self.main_whole_drops = whole_drops;
        self.main_staged_key = Some(main_key);
        self.main_uploaded_key = Some(main_key);
        self.shadow_staged_key = Some(shadow_key);
        self.shadow_uploaded_key = Some(shadow_key);
        self.shadow_receivers_key = Some(rkey);
        self.main_staged_dirty = true;

        ImpostorMainOutcome {
            write_main,
            write_shadow,
            main_count: self.main_count,
            shadow_count: self.shadow_count,
            transition_count,
            whole_drops,
        }
    }

    pub(in crate::draw) fn mark_secondary_absent(&mut self, slot: usize) {
        if let Some(s) = self.secondary.get_mut(slot) {
            s.active_count = 0;
            if s.staged_dirty {
                s.staged_key = None;
                s.staged_dirty = false;
            }
        }
    }

    /// Stage secondary slot `slot`. Returns `(write_buffer, active_count, transition_count)`.
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors the exact inputs of BoundImpostorBatch::stage_secondary"
    )]
    pub(in crate::draw) fn stage_secondary_slot(
        &mut self,
        slot: usize,
        eye: Vec3,
        cull: [[f32; 4]; 4],
        cell_visible: bool,
        pad: f32,
        bypass_culling: bool,
        tiers: TierFrame<'_>,
        stats: &mut FoliageStagingStats,
    ) -> (bool, u32, u64) {
        let Some(sec) = self.secondary.get_mut(slot) else {
            return (false, 0, 0);
        };
        let key = SecondaryViewKey {
            radial: RadialKey::from_opt(tiers.radial_view()),
            cull: mat_bits(cull),
            pad_bits: pad.to_bits(),
            bypass_culling,
            retained_gen: sec.retained.generation(),
        };
        if sec.staged_key == Some(key) && sec.uploaded_key == Some(key) {
            sec.active_count = u32::try_from(sec.uploaded.len()).unwrap_or(0);
            return (false, sec.active_count, sec.transition_count);
        }

        sec.pending.clear();
        self.scratch_candidates.clear();
        self.spatial.query(
            QueryParams {
                view: tiers.radial_view(),
                casts_shadows: false,
                coarse_for_geometry: false,
                is_impostor: true,
                is_secondary: true,
            },
            &mut self.scratch_candidates,
            &mut stats.groups_visited,
        );
        self.scratch_candidates
            .extend_from_slice(sec.retained.active_indices());
        self.scratch_candidates.sort_unstable();
        self.scratch_candidates.dedup();

        let cand_len = self.scratch_candidates.len() as u64;
        for &idx_u32 in &self.scratch_candidates {
            if self.visited_this_frame.insert(idx_u32 as usize) {
                stats.distinct_entries_visited += 1;
            }
        }
        stats.secondary_entry_visits += cand_len;
        stats.plants_tested += cand_len;

        sec.scratch.clear();
        let mut transition_count = 0_u64;
        for &idx_u32 in &self.scratch_candidates {
            let i = idx_u32 as usize;
            let cover = tiers.cover(self.tiers[i], sec.retained.contains(i));
            if !cover.admitted {
                continue;
            }
            sec.pending.insert(i);
            let base_box = self.prepared[i].rest_box.expect("impostor rest box");
            let p_box = base_box.expanded([pad, 0.0, pad]).unwrap_or(base_box);
            if !(cell_visible && (bypass_culling || p_box.overlaps_clip(cull))) {
                continue;
            }
            if cover.lo > 0.0 {
                transition_count += 1;
            }
            let to_eye = (eye - Vec3::from_array(self.prepared[i].pivot)).normalize_or_zero();
            let p = &self.prepared[i];
            let (tri, weights) =
                select_octahedral_triangle(&self.view_table, to_eye.to_array(), p.yaw_degrees);
            sec.scratch.push(ImpostorInstanceGpu::from_prepared(
                p, tri, weights, false, cover,
            ));
        }

        let scratch_bytes = self.scratch_candidates.capacity() * size_of::<u32>()
            + sec.scratch.capacity() * size_of::<ImpostorInstanceGpu>();
        stats.peak_scratch_bytes = stats.peak_scratch_bytes.max(scratch_bytes as u64);

        let write_buffer = if sec.buffer_initialized {
            let eq = slices_equal_counted(
                &sec.scratch,
                &sec.uploaded,
                &mut stats.comparison_entry_visits,
                &mut stats.plants_tested,
            );
            if eq {
                false
            } else {
                std::mem::swap(&mut sec.scratch, &mut sec.uploaded);
                !sec.uploaded.is_empty()
            }
        } else {
            std::mem::swap(&mut sec.scratch, &mut sec.uploaded);
            sec.buffer_initialized = true;
            !sec.uploaded.is_empty()
        };

        let active_count = u32::try_from(sec.uploaded.len()).unwrap_or(0);
        sec.active_count = active_count;
        sec.transition_count = transition_count;
        sec.staged_key = Some(key);
        sec.uploaded_key = Some(key);
        sec.staged_dirty = true;
        (write_buffer, active_count, transition_count)
    }

    pub(in crate::draw) fn submitted(&mut self, stats: &mut FoliageStagingStats) {
        if self.main_staged_dirty {
            let mut visits = 0_u64;
            self.main_retained
                .commit_from(&self.main_pending, &mut visits);
            stats.history_entry_visits += visits;
            stats.plants_tested += visits;
            self.main_staged_dirty = false;
        }
        for sec in &mut self.secondary {
            if sec.staged_dirty {
                let mut visits = 0_u64;
                sec.retained.commit_from(&sec.pending, &mut visits);
                stats.history_entry_visits += visits;
                stats.plants_tested += visits;
                sec.staged_dirty = false;
            }
        }
    }
}

fn slices_equal_counted<T: bytemuck::Pod>(
    a: &[T],
    b: &[T],
    comparison_visits: &mut u64,
    plants_tested: &mut u64,
) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let a_bytes = bytemuck::cast_slice::<T, u8>(a);
    let b_bytes = bytemuck::cast_slice::<T, u8>(b);
    let stride = size_of::<T>();
    for i in 0..a.len() {
        *comparison_visits += 1;
        *plants_tested += 1;
        let off = i * stride;
        if a_bytes[off..off + stride] != b_bytes[off..off + stride] {
            return false;
        }
    }
    true
}
