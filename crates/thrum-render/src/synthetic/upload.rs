//! Reused instance packing and sparse queue writes for the diagnostic.

use std::ops::Range;

use crate::abi::{self, InstanceRecord};

use super::{InstanceUploadReport, RenderError};

const MAX_PARTIAL_WRITES: usize = 64;

/// How many materials and authored meshes a row can name.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tables {
    pub(super) materials: u32,
    pub(super) meshes: u32,
}

pub(super) struct PackedInstances {
    pub(super) rows: Vec<InstanceRecord>,
    physical_to_slot: Vec<u32>,
    slot_to_physical: Vec<u32>,
    active_count: u32,
}

impl PackedInstances {
    pub(super) fn new(instances: &[InstanceRecord], tables: Tables) -> Result<Self, RenderError> {
        let count =
            u32::try_from(instances.len()).map_err(|_| RenderError::InstanceTableCapacity)?;
        let mut physical_to_slot = Vec::with_capacity(instances.len());
        for active in [true, false] {
            for (slot, instance) in instances.iter().enumerate() {
                if instance.is_active() == active {
                    physical_to_slot
                        .push(u32::try_from(slot).map_err(|_| RenderError::InstanceTableCapacity)?);
                }
            }
        }
        let active_count = u32::try_from(
            instances
                .iter()
                .filter(|instance| instance.is_active())
                .count(),
        )
        .map_err(|_| RenderError::InstanceTableCapacity)?;
        let mut slot_to_physical = vec![0; instances.len()];
        let mut rows = Vec::with_capacity(instances.len());
        for (physical, &slot) in physical_to_slot.iter().enumerate() {
            slot_to_physical[slot as usize] =
                u32::try_from(physical).map_err(|_| RenderError::InstanceTableCapacity)?;
            rows.push(validate_synthetic_instance(
                &instances[slot as usize],
                tables,
                slot,
            )?);
        }
        debug_assert_eq!(physical_to_slot.len(), count as usize);
        Ok(Self {
            rows,
            physical_to_slot,
            slot_to_physical,
            active_count,
        })
    }
    pub(super) fn set_cast_widths(&mut self, boxes: Option<&[super::CasterBox]>) {
        set_cast_widths(&mut self.rows, &self.physical_to_slot, boxes);
    }
}

pub(super) struct InstanceUpload {
    buffer: wgpu::Buffer,
    packed: Vec<InstanceRecord>,
    staged: Vec<InstanceRecord>,
    staged_shadow: Vec<bool>,
    staged_two_sided: Vec<bool>,
    valid_slots: Vec<u32>,
    dirty_physical: Vec<u32>,
    /// Reused scratch: gaps between dirty rows, then the ranges to write.
    gaps: Vec<u32>,
    runs: Vec<Range<u32>>,
    tables: Tables,
    instance_count: u32,
    physical_to_slot: Vec<u32>,
    slot_to_physical: Vec<u32>,
    active_slots: Vec<bool>,
    active_count: u32,
    shadow_clamped: Vec<bool>,
    active_shadow_clamps: usize,
    two_sided: Vec<bool>,
    active_two_sided: usize,
}

impl InstanceUpload {
    pub(super) fn new(
        buffer: wgpu::Buffer,
        initial: PackedInstances,
        instances: &[InstanceRecord],
        tables: Tables,
        instance_count: u32,
    ) -> Self {
        let count = instance_count as usize;
        let mut active_slots = vec![false; count];
        for &slot in &initial.physical_to_slot[..initial.active_count as usize] {
            active_slots[slot as usize] = true;
        }
        let two_sided: Vec<bool> = instances
            .iter()
            .map(|instance| instance.is_active() && needs_two_sided(instance))
            .collect();
        let active_two_sided = two_sided.iter().filter(|&&value| value).count();
        Self {
            buffer,
            staged: Vec::with_capacity(initial.rows.len()),
            staged_shadow: Vec::with_capacity(count),
            staged_two_sided: Vec::with_capacity(count),
            packed: initial.rows,
            valid_slots: Vec::with_capacity(count),
            dirty_physical: Vec::with_capacity(count * 3),
            gaps: Vec::with_capacity(count * 3),
            runs: Vec::with_capacity(MAX_PARTIAL_WRITES),
            tables,
            instance_count,
            physical_to_slot: initial.physical_to_slot,
            slot_to_physical: initial.slot_to_physical,
            active_slots,
            active_count: initial.active_count,
            shadow_clamped: vec![false; count],
            active_shadow_clamps: 0,
            two_sided,
            active_two_sided,
        }
    }

    pub(super) fn refresh_cast_widths(
        &mut self,
        queue: &wgpu::Queue,
        boxes: Option<&[super::CasterBox]>,
    ) {
        set_cast_widths(&mut self.packed, &self.physical_to_slot, boxes);
        if !self.packed.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&self.packed));
        }
    }

    pub(super) fn seed_shadow_clamps(
        &mut self,
        instances: &[InstanceRecord],
        clamped: impl Fn(usize, &InstanceRecord) -> bool,
    ) {
        self.active_shadow_clamps = 0;
        for (slot, (flag, instance)) in self.shadow_clamped.iter_mut().zip(instances).enumerate() {
            *flag = clamped(slot, instance);
            self.active_shadow_clamps += usize::from(*flag);
        }
    }

    pub(super) fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    pub(super) fn active_count(&self) -> u32 {
        self.active_count
    }

    /// The accepted rows and logical slots the vertex stage will actually read.
    pub(super) fn active_rows(&self) -> impl Iterator<Item = (u32, &InstanceRecord)> {
        self.physical_to_slot[..self.active_count as usize]
            .iter()
            .copied()
            .zip(&self.packed)
    }

    pub(super) fn two_sided_count(&self) -> usize {
        self.active_two_sided
    }

    /// Each logical slot's current physical row.
    pub(super) fn slot_to_physical(&self) -> &[u32] {
        &self.slot_to_physical
    }

    pub(super) fn replace(
        &mut self,
        queue: &wgpu::Queue,
        instances: &[InstanceRecord],
        changed_slots: &[u32],
        boxes: Option<&[super::CasterBox]>,
        shadow_depth_clamped: impl Fn(usize, &InstanceRecord) -> bool,
    ) -> Result<InstanceUploadReport, RenderError> {
        if instances.len() != self.instance_count as usize {
            return Err(RenderError::InstanceCountMismatch);
        }
        self.staged.clear();
        self.staged_shadow.clear();
        self.staged_two_sided.clear();
        self.valid_slots.clear();
        self.dirty_physical.clear();
        let mut previous_slot = None;
        let mut dropped_invalid = 0;
        for &slot in changed_slots {
            if slot >= self.instance_count || previous_slot.is_some_and(|old| slot <= old) {
                return Err(RenderError::InvalidInstanceUpdate);
            }
            previous_slot = Some(slot);
            let index = slot as usize;
            let Ok(mut record) = validate_synthetic_instance(&instances[index], self.tables, slot)
            else {
                dropped_invalid += 1;
                continue;
            };
            let physical = self.slot_to_physical[index] as usize;
            set_cast_width(&mut record, super::caster_box(boxes, index).cast_width);
            if bytemuck::bytes_of(&self.packed[physical]) != bytemuck::bytes_of(&record) {
                let clamped = shadow_depth_clamped(index, &instances[index]);
                self.staged.push(record);
                self.staged_shadow.push(clamped);
                self.staged_two_sided
                    .push(instances[index].is_active() && needs_two_sided(&instances[index]));
                self.valid_slots.push(slot);
            }
        }
        let changed_rows = self.valid_slots.len();
        if changed_rows == 0 {
            return Ok(InstanceUploadReport {
                changed_rows,
                dropped_invalid,
                clamped_shadow_casters: self.active_shadow_clamps,
                writes: 0,
                bytes: 0,
            });
        }
        for (&slot, &row) in self.valid_slots.iter().zip(&self.staged) {
            let logical = slot as usize;
            let new_active = instances[logical].is_active();
            let old_physical = self.slot_to_physical[logical];
            if new_active != self.active_slots[logical] {
                let boundary = if new_active {
                    let boundary = self.active_count;
                    self.active_count += 1;
                    boundary
                } else {
                    self.active_count -= 1;
                    self.active_count
                };
                swap_physical(
                    &mut self.packed,
                    &mut self.physical_to_slot,
                    &mut self.slot_to_physical,
                    &mut self.dirty_physical,
                    old_physical,
                    boundary,
                );
            }
            let physical = self.slot_to_physical[logical];
            self.packed[physical as usize] = row;
            self.active_slots[logical] = new_active;
            self.dirty_physical.push(physical);
        }
        // Stable all-active scenes preserve logical order. Avoid sorting the
        // common sparse-motion path; churn can disorder physical rows.
        if self
            .dirty_physical
            .windows(2)
            .any(|pair| pair[0] >= pair[1])
        {
            self.dirty_physical.sort_unstable();
            self.dirty_physical.dedup();
        }
        build_runs(&self.dirty_physical, &mut self.gaps, &mut self.runs);
        let mut bytes = 0;
        for run in &self.runs {
            let rows = bytemuck::cast_slice(&self.packed[run.start as usize..run.end as usize]);
            queue.write_buffer(
                &self.buffer,
                u64::from(run.start) * abi::INSTANCE_BYTES as u64,
                rows,
            );
            bytes += rows.len();
        }
        for (&slot, &clamped) in self.valid_slots.iter().zip(&self.staged_shadow) {
            let index = slot as usize;
            self.active_shadow_clamps -= usize::from(self.shadow_clamped[index]);
            self.active_shadow_clamps += usize::from(clamped);
            self.shadow_clamped[index] = clamped;
        }
        for (&slot, &two_sided) in self.valid_slots.iter().zip(&self.staged_two_sided) {
            let index = slot as usize;
            self.active_two_sided -= usize::from(self.two_sided[index]);
            self.active_two_sided += usize::from(two_sided);
            self.two_sided[index] = two_sided;
        }
        Ok(InstanceUploadReport {
            changed_rows,
            dropped_invalid,
            clamped_shadow_casters: self.active_shadow_clamps,
            writes: self.runs.len(),
            bytes,
        })
    }
}

fn needs_two_sided(instance: &InstanceRecord) -> bool {
    determinant(instance) <= DEGENERATE_DETERMINANT
}

/// At or below this, a transform is degenerate (or reflected, if negative).
pub(super) const DEGENERATE_DETERMINANT: f64 = 1e-12;

/// The f64 determinant of the current basis: the one authority for facing.
pub(super) fn determinant(instance: &InstanceRecord) -> f64 {
    let m = &instance.current;
    let (a, b, c) = (
        [f64::from(m[0][0]), f64::from(m[0][1]), f64::from(m[0][2])],
        [f64::from(m[1][0]), f64::from(m[1][1]), f64::from(m[1][2])],
        [f64::from(m[2][0]), f64::from(m[2][1]), f64::from(m[2][2])],
    );
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
}

fn swap_physical(
    packed: &mut [InstanceRecord],
    physical_to_slot: &mut [u32],
    slot_to_physical: &mut [u32],
    dirty_physical: &mut Vec<u32>,
    first: u32,
    second: u32,
) {
    if first == second {
        return;
    }
    let a = first as usize;
    let b = second as usize;
    let slot_a = physical_to_slot[a];
    let slot_b = physical_to_slot[b];
    physical_to_slot.swap(a, b);
    slot_to_physical[slot_a as usize] = second;
    slot_to_physical[slot_b as usize] = first;
    packed.swap(a, b);
    dirty_physical.extend([first, second]);
}

/// Cover the dirty rows with at most [`MAX_PARTIAL_WRITES`] writes. A write
/// costs more than the few unchanged rows between two changed ones, so past
/// that many the narrowest gaps are written through and the widest are kept.
fn build_runs(dirty: &[u32], gaps: &mut Vec<u32>, runs: &mut Vec<Range<u32>>) {
    runs.clear();
    let Some((&first, &last)) = dirty.first().zip(dirty.last()) else {
        return;
    };
    gaps.clear();
    gaps.extend(
        dirty
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .filter(|&gap| gap > 1),
    );
    let kept = MAX_PARTIAL_WRITES - 1;
    let narrowest = if gaps.len() > kept {
        // The widest gap that has to close, so equal ones close with it.
        *gaps.select_nth_unstable_by(kept, |a, b| b.cmp(a)).1
    } else {
        1
    };
    let mut start = first;
    for pair in dirty.windows(2) {
        if pair[1] - pair[0] > narrowest {
            runs.push(start..pair[0] + 1);
            start = pair[1];
        }
    }
    runs.push(start..last + 1);
}

// Two padded normal components carry the renderer-owned world and mesh widths.
fn set_cast_widths(rows: &mut [InstanceRecord], slots: &[u32], boxes: Option<&[super::CasterBox]>) {
    for (row, &slot) in rows.iter_mut().zip(slots) {
        set_cast_width(row, super::caster_box(boxes, slot as usize).cast_width);
    }
}

fn set_cast_width(row: &mut InstanceRecord, local: f32) {
    if row.casts_shadow() {
        row.normal[0][3] = super::CasterBox::world_cast_width(local, row);
    }
    row.normal[1][3] = local;
}

fn validate_synthetic_instance(
    instance: &InstanceRecord,
    tables: Tables,
    logical_slot: u32,
) -> Result<InstanceRecord, RenderError> {
    if instance.logical_slot() != logical_slot {
        return Err(RenderError::InvalidInstanceIdentity);
    }
    if instance.mesh().is_some_and(|mesh| mesh >= tables.meshes) {
        return Err(RenderError::InvalidMeshSlot);
    }
    // The bounded cube evaluator needs finite nondegenerate normal axes.
    // General affine/singular-transform policy belongs to cooked geometry.
    // Written out, as every instance of a scene comes through here.
    let axis = |[x, y, z, _]: [f32; 4]| {
        let [x, y, z] = [f64::from(x), f64::from(y), f64::from(z)];
        (1e-12..=1e12).contains(&(x * x + y * y + z * z))
    };
    let bounded = |[x, y, z, w]: [f32; 4]| {
        x.abs() <= 1e6 && y.abs() <= 1e6 && z.abs() <= 1e6 && w.abs() <= 1e6
    };
    let [a, b, c] = instance.normal;
    let [right, up, forward, origin] = instance.current;
    if !(axis(a) && axis(b) && axis(c))
        || !(bounded(right) && bounded(up) && bounded(forward) && bounded(origin))
        || right[3] != 0.0
        || up[3] != 0.0
        || forward[3] != 0.0
        || origin[3].to_bits() != 1.0_f32.to_bits()
    {
        return Err(RenderError::InvalidInstanceTransform);
    }
    instance.validate(tables.materials)?;
    Ok(*instance)
}

#[cfg(test)]
mod tests;
