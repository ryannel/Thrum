//! Draw buckets for mixed meshes (G3c M3b, private until root reviews the
//! wiring).
//!
//! A bucket is one (mesh row, pipeline class) pair with at least one active
//! slot. A slot may take any mesh on any tick, so buckets come and go with the
//! rows: ten thousand rows over fifty meshes are fifty draws, however the
//! rows are shared out, and an unused mesh or class costs nothing. The CPU
//! is the only authority for a slot's key: the mesh row comes from the row's
//! own choice or its slot's prepared one, and the pipeline class from the
//! upload's f64 determinant. No shader recomputes a key.
//!
//! Each bucket owns a segment of the member list starting at a multiple of
//! [`SEGMENT_ALIGN`] slots: the compaction workgroup width, and WebGPU's
//! 256-byte dynamic-offset alignment for the visible list. A segment holds its
//! active members' physical rows in logical-slot order (the bucket-ordered
//! oracle's order), then [`PADDING`] up to the next segment.

use super::mesh_arena::MeshId;
use super::upload::{DEGENERATE_DETERMINANT, determinant};
use crate::abi::InstanceRecord;

/// A member-list entry that names no instance.
pub(super) use crate::shader_constants::MEMBER_PADDING as PADDING;
/// Slots per alignment step; each segment starts at a multiple of this.
pub(super) use crate::shader_constants::VISIBILITY_WORKGROUP as SEGMENT_ALIGN;

/// How a bucket rasterizes.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) enum PipelineClass {
    /// Positive determinant: counter-clockwise front faces, back faces culled.
    Ordinary,
    /// Negative determinant: clockwise front faces, back faces culled.
    Mirrored,
    /// Near-zero determinant: no culling, the existing two-sided fallback.
    TwoSided,
}

impl PipelineClass {
    pub(super) fn of(instance: &InstanceRecord) -> Self {
        let determinant = determinant(instance);
        if determinant > DEGENERATE_DETERMINANT {
            Self::Ordinary
        } else if determinant < -DEGENERATE_DETERMINANT {
            Self::Mirrored
        } else {
            Self::TwoSided
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct BucketKey {
    pub(super) mesh: MeshId,
    pub(super) class: PipelineClass,
}

impl BucketKey {
    /// This key's place among every row's three classes.
    fn index(self) -> usize {
        self.mesh.row() as usize * CLASSES.len() + self.class.index()
    }

    fn at(index: usize) -> Self {
        Self {
            mesh: MeshId::at(index / CLASSES.len()),
            class: CLASSES[index % CLASSES.len()],
        }
    }
}

/// The classes in pipeline-array and draw order.
pub(super) const CLASSES: [PipelineClass; 3] = [
    PipelineClass::Ordinary,
    PipelineClass::Mirrored,
    PipelineClass::TwoSided,
];

/// One bucket's place in the member list.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Segment {
    pub(super) key: BucketKey,
    /// First member, a multiple of `SEGMENT_ALIGN`.
    pub(super) start: u32,
    /// Active members.
    pub(super) len: u32,
    /// Slots reserved, `len` rounded up to `SEGMENT_ALIGN`.
    pub(super) capacity: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum BucketError {
    /// A slot's key names no row of the arena.
    UnknownBucket,
    /// No mesh to draw, or more buckets than the shader's `MAX_BUCKETS`.
    BucketCount,
    /// A slot index, member offset or byte size does not fit.
    Capacity,
    /// The member list or scratch binding exceeds the storage limit.
    StorageLimit,
    /// The dispatch exceeds the workgroup limit.
    DispatchLimit,
    /// The physical mapping does not match the slot count or names a row past it.
    Mapping,
}

/// The shader's bucket-table length (`MAX_BUCKETS` in `visibility.wgsl`).
pub(crate) use crate::shader_constants::MAX_BUCKETS;
/// Mask words per workgroup, stored after the counts in the scratch buffer.
const WORDS: u64 = (SEGMENT_ALIGN / u32::BITS) as u64;

/// The device limits a bucket layout must fit, checked at prepare.
#[derive(Clone, Copy, Debug)]
pub(super) struct BucketLimits {
    pub(super) max_storage_binding: u64,
    pub(super) max_workgroups: u32,
}

impl BucketLimits {
    pub(super) fn of(limits: &wgpu::Limits) -> Self {
        Self {
            max_storage_binding: limits.max_storage_buffer_binding_size,
            max_workgroups: limits.max_compute_workgroups_per_dimension,
        }
    }
}

/// The largest member list any layout of `slots` slots in `buckets` buckets
/// can need: every slot, plus at most one alignment step of padding per
/// bucket.
fn worst_members(slots: usize, buckets: usize) -> Option<u64> {
    u64::try_from(slots).ok()?.checked_add(
        u64::try_from(buckets)
            .ok()?
            .checked_mul(u64::from(SEGMENT_ALIGN))?,
    )
}

/// Per-slot bucket keys and the member list they lay out.
pub(super) struct Buckets {
    /// Each logical slot's key by dense index, or `None` while inactive.
    slot_key: Vec<Option<usize>>,
    /// A key changed since the last layout.
    dirty: bool,
    /// The physical mapping the live layout was built from.
    laid_out: Vec<u32>,
    segments: Vec<Segment>,
    members: Vec<u32>,
    /// Reused scratch, one per key: member counts, then write cursors.
    counts: Vec<u32>,
    next_segments: Vec<Segment>,
    next_members: Vec<u32>,
    /// The most buckets that can hold a member at once.
    capacity: usize,
    /// The admitted worst-case member list, in bytes.
    worst_member_bytes: u64,
}

impl Buckets {
    /// Hold `slots` slots over an arena of `rows` mesh rows, of which a slot can
    /// draw `drawable`, and admit the worst case against `limits`.
    pub(super) fn new(
        rows: usize,
        drawable: usize,
        slots: usize,
        limits: BucketLimits,
    ) -> Result<Self, BucketError> {
        let keys = rows * CLASSES.len();
        let capacity = (drawable * CLASSES.len()).min(slots.max(1));
        if capacity == 0 || capacity > MAX_BUCKETS {
            return Err(BucketError::BucketCount);
        }
        u32::try_from(slots).map_err(|_| BucketError::Capacity)?;
        let members = worst_members(slots, capacity).ok_or(BucketError::Capacity)?;
        let groups = members / u64::from(SEGMENT_ALIGN);
        let member_bytes = members.checked_mul(4).ok_or(BucketError::Capacity)?;
        let scratch_bytes = groups
            .checked_mul(1 + WORDS)
            .and_then(|words| words.checked_mul(4))
            .ok_or(BucketError::Capacity)?;
        if member_bytes.max(scratch_bytes) > limits.max_storage_binding {
            return Err(BucketError::StorageLimit);
        }
        if groups > u64::from(limits.max_workgroups) {
            return Err(BucketError::DispatchLimit);
        }
        Ok(Self {
            slot_key: vec![None; slots],
            counts: vec![0; keys],
            segments: Vec::with_capacity(capacity),
            next_segments: Vec::with_capacity(capacity),
            dirty: true,
            laid_out: Vec::with_capacity(slots),
            members: Vec::new(),
            next_members: Vec::new(),
            capacity,
            worst_member_bytes: member_bytes,
        })
    }

    /// Set a slot's key, or `None` for an inactive slot. A key past the arena
    /// is refused and leaves the slot unchanged.
    pub(super) fn set(&mut self, slot: u32, key: Option<BucketKey>) -> Result<(), BucketError> {
        let key = key.map(BucketKey::index);
        if key.is_some_and(|key| key >= self.counts.len()) {
            return Err(BucketError::UnknownBucket);
        }
        let entry = self
            .slot_key
            .get_mut(slot as usize)
            .ok_or(BucketError::Capacity)?;
        if *entry != key {
            *entry = key;
            self.dirty = true;
        }
        Ok(())
    }

    /// Lay out every segment from the upload's current physical rows, and
    /// return whether the live layout changed. Nothing changes on an error, or
    /// when no key changed and the mapping is the one last laid out.
    pub(super) fn layout(&mut self, slot_to_physical: &[u32]) -> Result<bool, BucketError> {
        let slots = self.slot_key.len();
        if slot_to_physical.len() != slots {
            return Err(BucketError::Mapping);
        }
        if !self.dirty && self.laid_out == slot_to_physical {
            return Ok(false);
        }
        if slot_to_physical.iter().any(|&row| row as usize >= slots) {
            return Err(BucketError::Mapping);
        }
        self.counts.fill(0);
        for key in self.slot_key.iter().flatten() {
            self.counts[*key] += 1;
        }
        // Admit every range before touching the live layout.
        self.next_segments.clear();
        let mut end = 0_u32;
        for (key, count) in self.counts.iter_mut().enumerate() {
            if *count == 0 {
                continue;
            }
            let capacity = count
                .checked_next_multiple_of(SEGMENT_ALIGN)
                .ok_or(BucketError::Capacity)?;
            self.next_segments.push(Segment {
                key: BucketKey::at(key),
                start: end,
                len: *count,
                capacity,
            });
            // From here the count is this bucket's write cursor.
            *count = end;
            end = end.checked_add(capacity).ok_or(BucketError::Capacity)?;
        }
        if self.next_segments.len() > self.capacity {
            return Err(BucketError::BucketCount);
        }
        // With nothing to draw, one step of padding keeps the dispatch simple.
        self.next_members.clear();
        self.next_members
            .resize(end.max(SEGMENT_ALIGN) as usize, PADDING);
        for (key, &physical) in self.slot_key.iter().zip(slot_to_physical) {
            if let Some(key) = key {
                let cursor = &mut self.counts[*key];
                self.next_members[*cursor as usize] = physical;
                *cursor += 1;
            }
        }
        std::mem::swap(&mut self.segments, &mut self.next_segments);
        std::mem::swap(&mut self.members, &mut self.next_members);
        self.laid_out.clear();
        self.laid_out.extend_from_slice(slot_to_physical);
        self.dirty = false;
        Ok(true)
    }

    /// The most buckets any layout can need.
    pub(super) fn capacity(&self) -> usize {
        self.capacity
    }

    /// The largest member list any layout can need, in bytes.
    pub(super) fn worst_member_bytes(&self) -> u64 {
        self.worst_member_bytes
    }

    /// The buckets with members, in key order.
    pub(super) fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// The concatenated, padded member list the compaction kernel reads.
    pub(super) fn members(&self) -> &[u32] {
        &self.members
    }
}

#[cfg(test)]
mod tests;
