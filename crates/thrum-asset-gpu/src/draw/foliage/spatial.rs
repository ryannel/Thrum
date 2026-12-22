//! Bind-time prepared placements, conservative spatial group index and sparse per-view history
//! for foliage and crown impostor staging (WP5).

use glam::Vec3;
use thrum_render::contribution::ShadowBounds;

use crate::foliage::{
    Cover, FoliageInstance, NEAR_RADIUS_M, PlantTier, RadialView, TierIndex, plant_phase,
};

use super::select::WHOLE_SHARE;

/// Maximum entries in one spatial leaf group.
pub(super) const LEAF_SIZE: usize = 32;

/// Static per-entry data prepared once at bind so per-frame staging derives zero placements.
#[derive(Clone, Copy)]
pub(in crate::draw) struct PreparedPlant {
    pub(in crate::draw) model: [[f32; 4]; 4],
    pub(in crate::draw) phase: f32,
    pub(in crate::draw) scale: f32,
    pub(in crate::draw) yaw_degrees: f32,
    /// World pivot for impostor eye-direction evaluation.
    pub(in crate::draw) pivot: [f32; 3],
    /// Tight world rest box of this plant, when available.
    pub(in crate::draw) rest_box: Option<ShadowBounds>,
}

impl PreparedPlant {
    /// Prepare a geometry plant once at bind.
    pub(in crate::draw) fn geometry(
        plant: &FoliageInstance,
        rest_box: Option<ShadowBounds>,
    ) -> Self {
        Self {
            model: plant.placement().transform,
            phase: plant_phase(plant.id),
            scale: plant.scale,
            yaw_degrees: plant.yaw_degrees,
            pivot: plant.root,
            rest_box,
        }
    }

    /// Prepare a crown impostor plant once at bind.
    pub(in crate::draw) fn impostor(
        plant: &FoliageInstance,
        local_pivot: [f32; 3],
        rest_box: ShadowBounds,
    ) -> Self {
        Self {
            model: plant.placement().transform,
            phase: plant_phase(plant.id),
            scale: plant.scale,
            yaw_degrees: plant.yaw_degrees,
            pivot: [
                plant.root[0],
                plant.root[1] + local_pivot[1] * plant.scale,
                plant.root[2],
            ],
            rest_box: Some(rest_box),
        }
    }
}

#[derive(Clone, Copy)]
struct SpatialNode {
    rest_bounds: Option<ShadowBounds>,
    pivot_min: [f32; 3],
    pivot_max: [f32; 3],
    max_crown_m: f32,
    min_crown_m: f32,
    min_admit_px: f32,
    max_admit_px: f32,
    /// If true, at least one member lacks a tight box or has non-finite/non-positive bounds;
    /// never reject this node by radial distance or frustum.
    conservative: bool,
    /// Leaf: start index in `order`; internal: left child index (`right = first + 1`).
    first: u32,
    /// Leaf: entry count (> 0); internal: 0.
    count: u32,
}

/// Parameters controlling conservative group rejection during candidate discovery.
#[expect(
    clippy::struct_excessive_bools,
    reason = "distinct per-view and representation culling flags"
)]
#[derive(Clone, Copy, Debug)]
pub(in crate::draw) struct QueryParams {
    pub(in crate::draw) view: Option<RadialView>,
    pub(in crate::draw) cull: [[f32; 4]; 4],
    pub(in crate::draw) pad: f32,
    pub(in crate::draw) bypass_culling: bool,
    pub(in crate::draw) casts_shadows: bool,
    pub(in crate::draw) coarse_for_geometry: bool,
    pub(in crate::draw) is_impostor: bool,
    pub(in crate::draw) is_secondary: bool,
}

/// Conservative flat binary BVH over a batch's entries, built once at bind.
#[derive(Clone, Default)]
pub(in crate::draw) struct SpatialIndex {
    nodes: Vec<SpatialNode>,
    order: Vec<u32>,
}

struct EntryInfo {
    index: u32,
    pivot: [f32; 3],
    rest_box: Option<ShadowBounds>,
    crown_m: f32,
    min_admit_px: f32,
    max_admit_px: f32,
}

impl SpatialIndex {
    /// Build a conservative spatial group index for a banded batch's entries.
    pub(in crate::draw) fn build(
        prepared: &[PreparedPlant],
        tiers: &[PlantTier],
        index: &TierIndex,
    ) -> Self {
        let n = prepared.len();
        if n == 0 || tiers.len() != n {
            return Self::default();
        }
        let mut entries: Vec<EntryInfo> = (0..n)
            .map(|i| {
                let tier = tiers[i];
                let (min_admit_px, max_admit_px) = index.admit_px_bounds(tier);
                EntryInfo {
                    index: u32::try_from(i).expect("validated batch size"),
                    pivot: index.canonical_pivot(tier),
                    rest_box: prepared[i].rest_box,
                    crown_m: index.crown_m(tier),
                    min_admit_px,
                    max_admit_px,
                }
            })
            .collect();

        let mut nodes = Vec::with_capacity((n / LEAF_SIZE).saturating_mul(2).max(1));
        nodes.push(SpatialNode {
            rest_bounds: None,
            pivot_min: [0.0; 3],
            pivot_max: [0.0; 3],
            max_crown_m: 0.0,
            min_crown_m: f32::INFINITY,
            min_admit_px: f32::INFINITY,
            max_admit_px: 0.0,
            conservative: true,
            first: 0,
            count: 0,
        });
        build_node(&mut entries, 0, n, 0, &mut nodes);
        let order = entries.into_iter().map(|e| e.index).collect();
        Self { nodes, order }
    }

    /// Resident CPU memory of this index in bytes.
    pub(in crate::draw) fn index_bytes(&self) -> u64 {
        (self.nodes.capacity() * size_of::<SpatialNode>()
            + self.order.capacity() * size_of::<u32>()) as u64
    }

    /// Append candidate entry indices that cannot be conservatively rejected into `out`.
    /// Increments `groups_visited` for each spatial node tested.
    pub(in crate::draw) fn query(
        &self,
        params: QueryParams,
        out: &mut Vec<u32>,
        groups_visited: &mut u64,
    ) {
        if self.nodes.is_empty() {
            return;
        }
        // Invalid view projects every plant to NaN, so no plant is admitted.
        let Some(radial) = params.view else {
            return;
        };
        let eye = radial.eye();
        let focal_px = radial.focal_px();
        let mut stack = [0_u32; 64];
        let mut sp = 1_usize;
        while sp > 0 {
            sp -= 1;
            let node_idx = stack[sp] as usize;
            let node = self.nodes[node_idx];
            *groups_visited += 1;

            if !node.conservative {
                let (d_min, d_max) = box_distance_range(eye, node.pivot_min, node.pivot_max);
                // Conservative 0.1% margin against floating-point rounding.
                let safe_d_min = d_min * 0.999;
                let safe_d_max = d_max * 1.001;

                // Far radial cutoff: no member can reach min_admit_px even with hysteresis.
                if node.min_admit_px > 0.0 && safe_d_min > NEAR_RADIUS_M {
                    let max_possible_px = node.max_crown_m * focal_px / safe_d_min;
                    if max_possible_px < node.min_admit_px {
                        continue;
                    }
                }

                // Near radial cutoff: every member exceeds max_admit_px.
                // Impostors casting coarse shadows for geometry stay active above max_admit_px
                // in the main view.
                let coarse_impostor_caster = params.is_impostor
                    && params.casts_shadows
                    && params.coarse_for_geometry
                    && !params.is_secondary;
                if !coarse_impostor_caster
                    && node.max_admit_px.is_finite()
                    && safe_d_max > NEAR_RADIUS_M
                {
                    let min_possible_px = node.min_crown_m * focal_px / safe_d_max;
                    if min_possible_px > node.max_admit_px {
                        continue;
                    }
                }

                // Frustum rejection for non-shadow-casting or secondary impostor subtrees that
                // are also well clear of any upper hysteresis boundary.
                if !params.bypass_culling && (!params.casts_shadows || params.is_secondary) {
                    let in_frustum = node
                        .rest_bounds
                        .and_then(|b| b.expanded([params.pad, 0.0, params.pad]))
                        .is_none_or(|b| b.overlaps_clip(params.cull));
                    if !in_frustum && params.is_impostor && safe_d_min > NEAR_RADIUS_M {
                        let max_possible_px = node.max_crown_m * focal_px / safe_d_min;
                        if max_possible_px < node.max_admit_px * 0.5 {
                            continue;
                        }
                    }
                }
            }

            if node.count > 0 {
                let start = node.first as usize;
                let end = start + node.count as usize;
                out.extend_from_slice(&self.order[start..end]);
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.first + 1;
                stack[sp + 1] = node.first;
                sp += 2;
            }
        }
    }
}

fn box_distance_range(eye: Vec3, min: [f32; 3], max: [f32; 3]) -> (f32, f32) {
    let min_v = Vec3::from_array(min);
    let max_v = Vec3::from_array(max);
    let closest = eye.clamp(min_v, max_v);
    let d_min = eye.distance(closest);
    let dx = (eye.x - min_v.x).abs().max((eye.x - max_v.x).abs());
    let dy = (eye.y - min_v.y).abs().max((eye.y - max_v.y).abs());
    let dz = (eye.z - min_v.z).abs().max((eye.z - max_v.z).abs());
    let d_max = Vec3::new(dx, dy, dz).length();
    (d_min, d_max)
}

fn build_node(
    entries: &mut [EntryInfo],
    start: usize,
    end: usize,
    node_idx: usize,
    nodes: &mut Vec<SpatialNode>,
) {
    let slice = &entries[start..end];
    let mut pivot_min = [f32::INFINITY; 3];
    let mut pivot_max = [f32::NEG_INFINITY; 3];
    let mut rest_bounds: Option<ShadowBounds> = None;
    let mut max_crown_m = 0.0_f32;
    let mut min_crown_m = f32::INFINITY;
    let mut min_admit_px = f32::INFINITY;
    let mut max_admit_px = 0.0_f32;
    let mut conservative = false;

    for e in slice {
        for axis in 0..3 {
            let p = e.pivot[axis];
            if p.is_finite() {
                pivot_min[axis] = pivot_min[axis].min(p);
                pivot_max[axis] = pivot_max[axis].max(p);
            } else {
                conservative = true;
            }
        }
        if let Some(b) = e.rest_box {
            rest_bounds = Some(rest_bounds.map_or(b, |cur| cur.union(b)));
        } else {
            conservative = true;
        }
        if !e.crown_m.is_finite() || e.crown_m <= 0.0 {
            conservative = true;
        } else {
            max_crown_m = max_crown_m.max(e.crown_m);
            min_crown_m = min_crown_m.min(e.crown_m);
        }
        min_admit_px = min_admit_px.min(e.min_admit_px);
        max_admit_px = max_admit_px.max(e.max_admit_px);
    }

    let len = end - start;
    if len <= LEAF_SIZE {
        nodes[node_idx] = SpatialNode {
            rest_bounds,
            pivot_min,
            pivot_max,
            max_crown_m,
            min_crown_m,
            min_admit_px,
            max_admit_px,
            conservative,
            first: u32::try_from(start).expect("validated batch size"),
            count: u32::try_from(len).expect("leaf size"),
        };
        return;
    }

    let extent = [
        pivot_max[0] - pivot_min[0],
        pivot_max[1] - pivot_min[1],
        pivot_max[2] - pivot_min[2],
    ];
    let axis = if extent[0] >= extent[1] && extent[0] >= extent[2] {
        0
    } else if extent[1] >= extent[2] {
        1
    } else {
        2
    };
    let split = f32::midpoint(pivot_min[axis], pivot_max[axis]);
    let mut mid = {
        let slice = &mut entries[start..end];
        let mut i = 0;
        let mut j = slice.len();
        while i < j {
            if slice[i].pivot[axis] <= split {
                i += 1;
            } else {
                j -= 1;
                slice.swap(i, j);
            }
        }
        i
    };
    if mid == 0 || mid == len {
        mid = len / 2;
        entries[start..end]
            .select_nth_unstable_by(mid, |a, b| a.pivot[axis].total_cmp(&b.pivot[axis]));
    }

    let left_idx = nodes.len();
    let placeholder = SpatialNode {
        rest_bounds: None,
        pivot_min: [0.0; 3],
        pivot_max: [0.0; 3],
        max_crown_m: 0.0,
        min_crown_m: f32::INFINITY,
        min_admit_px: f32::INFINITY,
        max_admit_px: 0.0,
        conservative: true,
        first: 0,
        count: 0,
    };
    nodes.push(placeholder);
    nodes.push(placeholder);
    nodes[node_idx] = SpatialNode {
        rest_bounds,
        pivot_min,
        pivot_max,
        max_crown_m,
        min_crown_m,
        min_admit_px,
        max_admit_px,
        conservative,
        first: u32::try_from(left_idx).expect("node count"),
        count: 0,
    };
    build_node(entries, start, start + mid, left_idx, nodes);
    build_node(entries, start + mid, end, left_idx + 1, nodes);
}

/// Generation-stamped sparse set of active entry indices, supporting O(1) clear and
/// O(|active|) commit without scanning or copying inactive entries.
#[derive(Clone, Debug, Default)]
pub(in crate::draw) struct SparseBoolSet {
    stamp: Vec<u32>,
    epoch: u32,
    active: Vec<u32>,
    generation: u64,
}

impl SparseBoolSet {
    pub(in crate::draw) fn new(len: usize) -> Self {
        Self {
            stamp: vec![0; len],
            epoch: 1,
            active: Vec::new(),
            generation: 0,
        }
    }

    pub(in crate::draw) fn clear(&mut self) {
        self.active.clear();
        if self.epoch == u32::MAX {
            self.stamp.fill(0);
            self.epoch = 1;
        } else {
            self.epoch += 1;
        }
    }

    #[inline]
    pub(in crate::draw) fn contains(&self, i: usize) -> bool {
        self.stamp[i] == self.epoch
    }

    #[inline]
    pub(in crate::draw) fn insert(&mut self, i: usize) {
        if self.stamp[i] != self.epoch {
            self.stamp[i] = self.epoch;
            self.active.push(u32::try_from(i).expect("validated index"));
        }
    }

    pub(in crate::draw) fn active_indices(&self) -> &[u32] {
        &self.active
    }

    pub(in crate::draw) fn generation(&self) -> u64 {
        self.generation
    }

    /// Commit `pending` into `self` in O(|pending.active|). Returns true if the active set
    /// changed. Counts every compared or copied active entry in `history_visits`.
    pub(in crate::draw) fn commit_from(
        &mut self,
        pending: &Self,
        history_visits: &mut u64,
    ) -> bool {
        let same = self.active.len() == pending.active.len() && {
            let mut eq = true;
            for (&a, &b) in self.active.iter().zip(&pending.active) {
                *history_visits += 1;
                if a != b {
                    eq = false;
                    break;
                }
            }
            eq
        };
        if same {
            return false;
        }
        self.clear();
        for &idx in &pending.active {
            *history_visits += 1;
            self.insert(idx as usize);
        }
        self.generation = self.generation.wrapping_add(1);
        true
    }
}

/// Generation-stamped sparse main-view plant history (admitted, drawn, sink, share),
/// with O(1) clear and O(|active|) commit.
#[derive(Clone, Debug, Default)]
pub(in crate::draw) struct SparsePlantHistory {
    admitted_stamp: Vec<u32>,
    drawn_stamp: Vec<u32>,
    sink: Vec<f32>,
    share: Vec<f32>,
    epoch: u32,
    active: Vec<u32>,
    generation: u64,
}

impl SparsePlantHistory {
    pub(in crate::draw) fn new(len: usize) -> Self {
        Self {
            admitted_stamp: vec![0; len],
            drawn_stamp: vec![0; len],
            sink: vec![1.0; len],
            share: vec![0.0; len],
            epoch: 1,
            active: Vec::new(),
            generation: 0,
        }
    }

    pub(in crate::draw) fn clear(&mut self) {
        self.active.clear();
        if self.epoch == u32::MAX {
            self.admitted_stamp.fill(0);
            self.drawn_stamp.fill(0);
            self.epoch = 1;
        } else {
            self.epoch += 1;
        }
    }

    #[inline]
    pub(in crate::draw) fn admitted(&self, i: usize) -> bool {
        self.admitted_stamp[i] == self.epoch
    }

    #[inline]
    pub(in crate::draw) fn drawn(&self, i: usize) -> bool {
        self.drawn_stamp[i] == self.epoch
    }

    #[inline]
    pub(in crate::draw) fn sink(&self, i: usize) -> f32 {
        if self.admitted_stamp[i] == self.epoch {
            self.sink[i]
        } else {
            1.0
        }
    }

    #[inline]
    pub(in crate::draw) fn was_whole(&self, i: usize) -> bool {
        self.drawn_stamp[i] == self.epoch && self.share[i] >= WHOLE_SHARE
    }

    #[inline]
    pub(in crate::draw) fn set_admitted(&mut self, i: usize, sink: f32) {
        if self.admitted_stamp[i] != self.epoch {
            self.admitted_stamp[i] = self.epoch;
            self.active.push(u32::try_from(i).expect("validated index"));
        }
        self.sink[i] = sink;
    }

    #[inline]
    pub(in crate::draw) fn draw(&mut self, i: usize, cover: Cover) {
        self.drawn_stamp[i] = self.epoch;
        self.share[i] = (cover.hi - cover.lo) * cover.sink;
    }

    pub(in crate::draw) fn active_indices(&self) -> &[u32] {
        &self.active
    }

    pub(in crate::draw) fn generation(&self) -> u64 {
        self.generation
    }

    /// Commit `pending` into `self` in O(|pending.active|). Returns true if any active entry's
    /// admission, drawn state, sink weight or share changed.
    pub(in crate::draw) fn commit_from(
        &mut self,
        pending: &Self,
        history_visits: &mut u64,
    ) -> bool {
        let same = self.active.len() == pending.active.len() && {
            let mut eq = true;
            for (&a, &b) in self.active.iter().zip(&pending.active) {
                *history_visits += 1;
                let idx = a as usize;
                if a != b
                    || self.drawn(idx) != pending.drawn(idx)
                    || self.sink[idx].to_bits() != pending.sink[idx].to_bits()
                    || (self.drawn(idx)
                        && self.share[idx].to_bits() != pending.share[idx].to_bits())
                {
                    eq = false;
                    break;
                }
            }
            eq
        };
        if same {
            return false;
        }
        self.clear();
        for &idx_u32 in &pending.active {
            *history_visits += 1;
            let idx = idx_u32 as usize;
            self.admitted_stamp[idx] = self.epoch;
            self.sink[idx] = pending.sink[idx];
            if pending.drawn(idx) {
                self.drawn_stamp[idx] = self.epoch;
                self.share[idx] = pending.share[idx];
            }
            self.active.push(idx_u32);
        }
        self.generation = self.generation.wrapping_add(1);
        true
    }
}
