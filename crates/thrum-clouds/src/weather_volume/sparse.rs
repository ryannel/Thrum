//! Sparse coarse levels: bricks resident and filled only where a formation
//! reaches, behind one page table for each level.
//!
//! A brick holds `BRICK` voxel intervals along each axis as `NODES` stored
//! nodes. Neighbouring bricks repeat their shared face, so a filtered read
//! never leaves its brick and an empty brick is exactly clear air. Each node
//! keeps every key slot in one word, so a reader takes both published keys in
//! one filtered read.
use super::{geometry, keys::KEY_COUNT, schedule::Recording};
use crate::{Error, RowStamp, weather::resolve_type};
use std::collections::HashSet;
use thrum_cloud_model::{Field, HEAPED_PLUME_PROFILES, HEAPED_PLUME_SIDE, HeapedPlume, Type};

#[cfg(test)]
mod tests;

/// Voxel intervals along each axis of a brick.
pub(super) const BRICK: u32 = 8;
/// Stored nodes along each axis of a brick.
pub(super) const NODES: u32 = BRICK + 1;
/// A page-table entry for clear air.
pub(super) const EMPTY: u32 = 0;
/// A page-table entry for a brick that found no slot; readers fall through
/// to the next coarser level.
pub(super) const MISSING: u32 = u32::MAX;
/// Words reserved for one level's formations at one key.
const PARTITION_WORDS: usize = 96 * 1024;
const NODE_COUNT: u32 = NODES * NODES * NODES;
const MAX_JOBS_PER_ROW: u32 = 65_535;

/// One sparse coarse level of the weather volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoarseLevel {
    /// Horizontal and vertical voxel sizes in metres.
    pub voxel: [f64; 2],
    /// Bricks along each horizontal side of the camera-centred window.
    pub side: u32,
}

/// The resident bricks the local light cache follows.
pub(crate) struct LightBricks<'a> {
    pub slots: u32,
    pub levels: Vec<LightBrickLevel<'a>>,
}

/// One coarse level's window and page entries: empty, a slot plus one, or missing.
pub(crate) struct LightBrickLevel<'a> {
    pub voxel: [f64; 2],
    pub side: u32,
    pub origin: [i32; 2],
    pub entries: &'a [u32],
}

/// Residency and fill counts of the sparse coarse levels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CoarseRecord {
    /// The coarse levels the volume was built with, finest first.
    pub levels: [Option<CoarseLevel>; super::MAX_LEVELS],
    /// Bricks with a slot in the pool.
    pub resident: u32,
    /// Bricks a formation reaches that found no slot; readers take the next
    /// coarser level there.
    pub missing: u32,
    /// Slots in the pool.
    pub slots: u32,
    /// Bricks the current recording fills.
    pub filled: u32,
    /// Bytes of the pool, in the profile buffer and, where read, the texture.
    pub pool_bytes: u64,
    /// The largest storage buffer the weather volume binds.
    pub largest_binding: u64,
    /// The device's storage buffer binding limit the volume was built against.
    pub binding_limit: u64,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct LevelFill {
    // Geometry region origin in level nodes (x, z), and the window origin in bricks.
    origin: [i32; 4],
    // Horizontal and vertical voxel, bottom altitude and condensation fade.
    metres: [f32; 4],
    // For each key slot: formation offset, bin row stride, bin width bits and
    // condensation base bits.
    sources: [[u32; 4]; KEY_COUNT],
    // First pool layer, slots along each pool row, atlas width and depth.
    pool: [u32; 4],
}

#[derive(Clone, Default)]
struct LevelState {
    // Window origin in bricks.
    origin: [i32; 2],
    // Window-local page entries ordered x, z, then height: EMPTY, a slot
    // plus one, or MISSING.
    entries: Vec<u32>,
}

#[derive(Clone, Default)]
struct State {
    levels: Vec<LevelState>,
    free: Vec<u32>,
    held: [Option<u64>; KEY_COUNT],
    valid: bool,
}

impl State {
    fn empty(grids: &[usize], slots: u32) -> Self {
        Self {
            levels: grids
                .iter()
                .map(|&count| LevelState {
                    origin: [0; 2],
                    entries: vec![EMPTY; count],
                })
                .collect(),
            free: (0..slots).rev().collect(),
            ..Self::default()
        }
    }

    #[expect(clippy::cast_possible_truncation, reason = "bounded brick counts")]
    fn missing(&self) -> u32 {
        self.levels
            .iter()
            .flat_map(|level| &level.entries)
            .filter(|&&entry| entry == MISSING)
            .count() as u32
    }
}

#[derive(Clone, Copy, PartialEq)]
struct PartitionKey {
    tick: u64,
    origin: [i32; 2],
}

/// Pool layout inside the packed profile atlas.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pool {
    pub(super) first_layer: u32,
    pub(super) columns: u32,
    pub(super) slots: u32,
    pub(super) extent: [u32; 2],
}

impl Pool {
    /// Slots that fit after the fine levels' layers within `budget` layers.
    pub(super) fn new(first_layer: u32, extent: [u32; 2], slots: u32) -> Self {
        Self {
            first_layer,
            columns: extent[0].min(extent[1]) / NODES,
            slots,
            extent,
        }
    }

    pub(super) fn layers(&self) -> u32 {
        let per_slab = (self.columns * self.columns).max(1);
        self.slots.div_ceil(per_slab) * NODES
    }
}

// A key's tick, the window origin it was enumerated for and its plumes.
type PlumeCache = (u64, [i32; 2], Vec<HeapedPlume>);

pub(super) struct Sparse {
    levels: Vec<CoarseLevel>,
    layers: Vec<u32>,
    page_bases: Vec<u32>,
    page_offset: u64,
    bottom: f64,
    pitch: f64,
    puff_fade: f64,
    parts: [u32; 2],
    pool: Pool,
    fine: [f64; 2],
    committed: State,
    pending: Option<State>,
    entering: Vec<Vec<bool>>,
    uploaded_pages: Vec<Vec<u32>>,
    plumes: [Option<PlumeCache>; KEY_COUNT],
    partitions: Vec<[Option<PartitionKey>; KEY_COUNT]>,
    headers: Vec<LevelFill>,
    jobs: Vec<[u32; 4]>,
    pipeline: thrum_render::runtime::ComputePipeline,
    /// Writes each filled brick's occupancy mask after the fill.
    occupy: thrum_render::runtime::ComputePipeline,
    occupy_bind: wgpu::BindGroup,
    /// The masks' first word in the view buffer.
    mask_word: u32,
    job_buffer: wgpu::Buffer,
    header_buffer: wgpu::Buffer,
    geometry_buffer: wgpu::Buffer,
    bind: wgpu::BindGroup,
    header_words: usize,
    last_upload_bytes: u64,
}

pub(super) struct Resources<'a> {
    pub(super) device: &'a thrum_render::runtime::DeviceSite,
    pub(super) module: &'a wgpu::ShaderModule,
    pub(super) profiles: &'a wgpu::Buffer,
    pub(super) profiles_view: &'a wgpu::TextureView,
    /// The view buffer, and the byte offset of the slots' occupancy masks.
    pub(super) view: &'a wgpu::Buffer,
    pub(super) mask_offset: u64,
}

impl Sparse {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::too_many_arguments,
        reason = "admitted level dimensions"
    )]
    pub(super) fn new(
        resources: &Resources<'_>,
        levels: Vec<CoarseLevel>,
        pool: Pool,
        bottom: f64,
        depth: f64,
        model: thrum_cloud_model::Profile,
        parts: [u32; 2],
        page_offset: u64,
        fine: [f64; 2],
    ) -> Result<Self, Error> {
        let layers = levels
            .iter()
            .map(|level| {
                (depth / (f64::from(BRICK) * level.voxel[1]))
                    .ceil()
                    .max(1.0) as u32
            })
            .collect::<Vec<_>>();
        let mut page_bases = Vec::with_capacity(levels.len());
        let mut entries = 0u64;
        for (level, &layer) in levels.iter().zip(&layers) {
            if level.side == 0 || level.side % 2 != 0 {
                return Err(Error::Unsupported("coarse level needs an even brick side"));
            }
            page_bases.push(u32::try_from(entries).map_err(|_| Error::DeviceLimit("page table"))?);
            entries += u64::from(level.side) * u64::from(level.side) * u64::from(layer);
        }
        if pool.slots == 0 || pool.columns == 0 {
            return Err(Error::DeviceLimit("weather volume brick pool"));
        }
        let device = resources.device;
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some("cloud weather volume bricks"),
            layout: None,
            module: resources.module,
            entry_point: Some("fill_bricks"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let buffer = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let header_words = super::far::profile_mip_words().len();
        let geometry_words = header_words + levels.len() * KEY_COUNT * PARTITION_WORDS;
        let geometry_bytes = (geometry_words * size_of::<geometry::Word>()) as u64;
        let limits = device.limits();
        if geometry_bytes > limits.max_storage_buffer_binding_size {
            return Err(Error::DeviceLimit("weather coarse formations"));
        }
        let geometry_buffer = buffer("weather volume coarse formations", geometry_bytes);
        let job_buffer = buffer(
            "weather volume brick fills",
            (u64::from(pool.slots) + 1) * size_of::<[u32; 4]>() as u64,
        );
        let header_buffer = buffer(
            "weather volume coarse level fills",
            (levels.len() * size_of::<LevelFill>()) as u64,
        );
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud weather volume bricks"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: geometry_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: resources.profiles.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(resources.profiles_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: header_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: job_buffer.as_entire_binding(),
                },
            ],
        });
        // The occupancy masks of the bricks each recording fills, from their
        // stored nodes, for the view march's empty-space traversal.
        let occupy = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some("cloud weather volume brick occupancy"),
            layout: None,
            module: resources.module,
            entry_point: Some("occupy_bricks"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let occupy_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud weather volume brick occupancy"),
            layout: &occupy.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: resources.profiles.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: header_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: job_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: resources.view.as_entire_binding(),
                },
            ],
        });
        let grids = levels
            .iter()
            .zip(&layers)
            .map(|(level, &layer)| (level.side * level.side * layer) as usize)
            .collect::<Vec<_>>();
        let committed = State::empty(&grids, pool.slots);
        Ok(Self {
            uploaded_pages: grids.iter().map(|&n| vec![EMPTY; n]).collect(),
            entering: grids.iter().map(|&n| vec![false; n]).collect(),
            partitions: vec![[None; KEY_COUNT]; levels.len()],
            headers: vec![bytemuck::Zeroable::zeroed(); levels.len()],
            levels,
            layers,
            page_bases,
            page_offset,
            bottom,
            pitch: model.pitch,
            puff_fade: model.puff_fade,
            parts,
            pool,
            committed,
            fine,
            pending: None,
            plumes: [None, None, None],
            jobs: Vec::new(),
            pipeline,
            occupy,
            occupy_bind,
            mask_word: u32::try_from(resources.mask_offset / 4)
                .map_err(|_| Error::DeviceLimit("weather volume view"))?,
            job_buffer,
            header_buffer,
            geometry_buffer,
            bind,
            header_words,
            last_upload_bytes: 0,
        })
    }

    /// Page-table entries across every level.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positive whole brick layers"
    )]
    pub(super) fn page_entries(levels: &[CoarseLevel], depth: f64) -> u64 {
        levels
            .iter()
            .map(|level| {
                let layers = (depth / (f64::from(BRICK) * level.voxel[1]))
                    .ceil()
                    .max(1.0);
                u64::from(level.side) * u64::from(level.side) * u64::from(layers as u32)
            })
            .sum()
    }

    fn state(&self) -> &State {
        self.pending.as_ref().unwrap_or(&self.committed)
    }

    /// Window origin in bricks of a level for an air-frame camera position.
    #[expect(clippy::cast_possible_truncation, reason = "admitted coordinates")]
    fn window(&self, level: usize, air: [f64; 2]) -> Result<[i32; 2], Error> {
        let brick = f64::from(BRICK) * self.levels[level].voxel[0];
        let half = f64::from(self.levels[level].side / 2);
        let origin = air.map(|axis| (axis / brick).floor() - half);
        if origin
            .iter()
            .any(|axis| !axis.is_finite() || axis.abs() >= f64::from(i32::MAX / 64))
        {
            return Err(Error::Unsupported("weather volume brick addressing"));
        }
        Ok(origin.map(|axis| axis as i32))
    }

    // The window-local brick of an entry index, as x, height, z.
    fn local(&self, level: usize, index: usize) -> [i32; 3] {
        let side = self.levels[level].side as usize;
        let at = [index % side, index / (side * side), index / side % side];
        at.map(|axis| i32::try_from(axis).expect("bounded window"))
    }

    /// Select residency, slots and fills for the recording, and upload the
    /// page tables and fill inputs. A brick that enters is filled at every
    /// held key in this recording, before readers in the same submission
    /// see its page-table entry.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded job and partition counts"
    )]
    pub(super) fn upload(
        &mut self,
        queue: &wgpu::Queue,
        view: &wgpu::Buffer,
        field: &Field,
        types: &[Type],
        recording: Recording<'_>,
        air: [f64; 2],
    ) -> Result<(), Error> {
        self.last_upload_bytes = 0;
        self.pending = None;
        for entering in &mut self.entering {
            entering.fill(false);
        }
        self.jobs.clear();
        let Recording::Shared(keys, _, reset) = recording else {
            return Err(Error::Unsupported(
                "coarse weather volume levels need local volumes",
            ));
        };
        let held = keys.held();
        let held_ticks = held.map(|stamp| stamp.map(|stamp| stamp.tick));
        let origins = (0..self.levels.len())
            .map(|level| self.window(level, air))
            .collect::<Result<Vec<_>, _>>()?;
        let committed = &self.committed;
        let changed = reset
            || !committed.valid
            || committed.held != held_ticks
            || committed
                .levels
                .iter()
                .zip(&origins)
                .any(|(level, origin)| level.origin != *origin)
            || (!committed.free.is_empty() && committed.missing() > 0);
        if changed {
            let mut state = if reset || !committed.valid {
                let grids = self.uploaded_pages.iter().map(Vec::len).collect::<Vec<_>>();
                State::empty(&grids, self.pool.slots)
            } else {
                committed.clone()
            };
            self.reside(&mut state, field, &held, &origins, air);
            state.held = held_ticks;
            state.valid = true;
            self.pending = Some(state);
        }
        // Fill entering bricks at every held key, and every resident brick at
        // the keys its part writes in this recording.
        let state = self.state();
        let mut used = vec![[false; KEY_COUNT]; self.levels.len()];
        let mut jobs = Vec::new();
        for (index, level) in state.levels.iter().enumerate() {
            for (at, &entry) in level.entries.iter().enumerate() {
                if entry == EMPTY || entry == MISSING {
                    continue;
                }
                let local = self.local(index, at);
                let brick = [
                    local[0] + level.origin[0],
                    local[1],
                    local[2] + level.origin[1],
                ];
                let part = self.part(brick);
                let entering = self.entering[index][at];
                let mut mask = 0;
                for (slot, used) in used[index].iter_mut().enumerate() {
                    if let Some((_, full)) = recording.fill(part, slot)
                        && (entering || full)
                    {
                        mask |= 1 << slot;
                        *used = true;
                    }
                }
                if mask != 0 {
                    jobs.push([
                        entry - 1,
                        index as u32 | mask << 4 | local[1].cast_unsigned() << 8,
                        brick[0].cast_unsigned(),
                        brick[2].cast_unsigned(),
                    ]);
                }
            }
        }
        let origins = state
            .levels
            .iter()
            .map(|level| level.origin)
            .collect::<Vec<_>>();
        self.jobs = jobs;
        self.write_pages(queue, view);
        if self.jobs.is_empty() {
            return Ok(());
        }
        for (level, used) in used.iter().enumerate() {
            for slot in 0..KEY_COUNT {
                if used[slot]
                    && let Some(stamp) = held[slot]
                {
                    self.partition(queue, types, level, slot, stamp, origins[level])?;
                }
            }
        }
        queue.write_buffer(&self.header_buffer, 0, bytemuck::cast_slice(&self.headers));
        let count = [self.jobs.len() as u32, self.mask_word, 0, 0];
        queue.write_buffer(&self.job_buffer, 0, bytemuck::cast_slice(&[count]));
        queue.write_buffer(&self.job_buffer, 16, bytemuck::cast_slice(&self.jobs));
        self.last_upload_bytes +=
            (size_of_val(self.headers.as_slice()) + size_of_val(self.jobs.as_slice()) + 16) as u64;
        Ok(())
    }

    // Interleave parts across the world brick lattice, so a staged key's
    // turns spread its bricks evenly.
    #[expect(clippy::cast_sign_loss, reason = "euclidean remainders")]
    fn part(&self, brick: [i32; 3]) -> usize {
        let [across, down] = self.parts.map(u32::cast_signed);
        (brick[0].rem_euclid(across) + across * brick[2].rem_euclid(down)) as usize
    }

    // The formations of every held key, the bricks their supports reach,
    // and slots for the bricks that entered.
    #[expect(clippy::cast_sign_loss, reason = "window-bounded brick indices")]
    fn reside(
        &mut self,
        state: &mut State,
        field: &Field,
        held: &[Option<RowStamp>; KEY_COUNT],
        origins: &[[i32; 2]],
        air: [f64; 2],
    ) {
        let coarsest = self.levels.len() - 1;
        for (slot, stamp) in held.iter().enumerate() {
            let Some(stamp) = stamp else {
                self.plumes[slot] = None;
                continue;
            };
            let current = self.plumes[slot].as_ref().is_some_and(|(tick, origin, _)| {
                *tick == stamp.tick && *origin == origins[coarsest]
            });
            if !current {
                let plumes = self.enumerate(field, *stamp, coarsest, origins[coarsest]);
                self.plumes[slot] = Some((stamp.tick, origins[coarsest], plumes));
            }
        }
        // Keys share most formations; residency needs each support once.
        let mut seen = HashSet::new();
        let unique = self
            .plumes
            .iter()
            .flatten()
            .flat_map(|(_, _, plumes)| plumes)
            .filter(|plume| {
                seen.insert((
                    plume.origin.map(f64::to_bits),
                    plume.height.to_bits(),
                    plume.profile,
                ))
            })
            .copied()
            .collect::<Vec<_>>();
        let mut wanted = (0..self.levels.len())
            .map(|index| {
                reached(
                    self.levels[index],
                    self.layers[index],
                    self.bottom,
                    origins[index],
                    unique.iter(),
                )
            })
            .collect::<Vec<_>>();
        // A brick inside the full share of the next finer level is never
        // read, unless the pool cannot hold the sky; then every level keeps
        // its whole reach, so a brick left without a slot has the next
        // coarser level beneath it.
        let covered = (0..self.levels.len())
            .map(|index| covered(&self.levels, &self.layers, self.fine, index, origins, air))
            .collect::<Vec<_>>();
        let needed: usize = wanted
            .iter()
            .zip(&covered)
            .map(|(wanted, covered)| {
                wanted
                    .iter()
                    .zip(covered)
                    .filter(|(wanted, covered)| **wanted && !**covered)
                    .count()
            })
            .sum();
        if needed <= self.pool.slots as usize {
            for (wanted, covered) in wanted.iter_mut().zip(&covered) {
                for (wanted, covered) in wanted.iter_mut().zip(covered) {
                    *wanted &= !covered;
                }
            }
        }
        let mut entering = Vec::new();
        for (index, wanted) in wanted.iter().enumerate() {
            let side = self.levels[index].side.cast_signed();
            let level = &mut state.levels[index];
            let shift = [
                level.origin[0] - origins[index][0],
                level.origin[1] - origins[index][1],
            ];
            let mut entries = vec![EMPTY; wanted.len()];
            for (at, &entry) in level.entries.iter().enumerate() {
                if entry == EMPTY {
                    continue;
                }
                let [x, y, z] = self.local(index, at);
                let moved = [x + shift[0], z + shift[1]];
                let kept = moved.iter().all(|axis| (0..side).contains(axis))
                    && wanted[(moved[0] + side * (moved[1] + side * y)) as usize];
                if kept {
                    entries[(moved[0] + side * (moved[1] + side * y)) as usize] = entry;
                } else if entry != MISSING {
                    state.free.push(entry - 1);
                }
            }
            for (at, &want) in wanted.iter().enumerate() {
                if want && (entries[at] == EMPTY || entries[at] == MISSING) {
                    entering.push((index, at));
                }
            }
            level.entries = entries;
            level.origin = origins[index];
        }
        // Coarser levels first, so a brick left without a slot always has
        // the next coarser level beneath it; nearest first within a level.
        let distance = |(index, at): (usize, usize)| {
            let size = f64::from(BRICK) * self.levels[index].voxel[0];
            let [x, _, z] = self.local(index, at);
            let centre = [x + origins[index][0], z + origins[index][1]]
                .map(|axis| (f64::from(axis) + 0.5) * size);
            (centre[0] - air[0]).hypot(centre[1] - air[1])
        };
        entering.sort_by(|&a, &b| b.0.cmp(&a.0).then(distance(a).total_cmp(&distance(b))));
        for (index, at) in entering {
            let entry = state.free.pop().map_or(MISSING, |slot| slot + 1);
            state.levels[index].entries[at] = entry;
            self.entering[index][at] = entry != MISSING;
        }
    }

    // Every formation whose support can reach the coarsest window.
    #[expect(clippy::cast_possible_truncation, reason = "admitted lattice indices")]
    fn enumerate(
        &self,
        field: &Field,
        stamp: RowStamp,
        level: usize,
        origin: [i32; 2],
    ) -> Vec<HeapedPlume> {
        let size = f64::from(BRICK) * self.levels[level].voxel[0];
        let side = f64::from(self.levels[level].side);
        let reach = field.heaped_bank_reach();
        let lo = origin.map(|axis| ((f64::from(axis) * size - reach) / self.pitch).floor() as i64);
        let hi = origin
            .map(|axis| (((f64::from(axis) + side) * size + reach) / self.pitch).floor() as i64);
        let mut plumes = Vec::new();
        for x in lo[0]..=hi[0] {
            for z in lo[1]..=hi[1] {
                field.visit_heaped_plumes(
                    [x, z],
                    stamp.time,
                    stamp.parameters,
                    stamp.procedural_share,
                    |plume| {
                        if plume.strength > 0.0 {
                            plumes.push(plume);
                        }
                    },
                );
            }
        }
        plumes
    }

    // Build one level's formations at one key into its partition, when the
    // key or the window changed since it was built.
    #[expect(clippy::cast_possible_truncation, reason = "shader parameters")]
    fn partition(
        &mut self,
        queue: &wgpu::Queue,
        types: &[Type],
        level: usize,
        slot: usize,
        stamp: RowStamp,
        origin: [i32; 2],
    ) -> Result<(), Error> {
        let key = PartitionKey {
            tick: stamp.tick,
            origin,
        };
        let CoarseLevel { voxel, side } = self.levels[level];
        // One node of margin before the window keeps every column positive.
        let first = [
            origin[0] * BRICK.cast_signed() - 1,
            origin[1] * BRICK.cast_signed() - 1,
        ];
        let header = &mut self.headers[level];
        header.origin = [first[0], first[1], origin[0], origin[1]];
        header.metres = [
            voxel[0] as f32,
            voxel[1] as f32,
            self.bottom as f32,
            self.puff_fade as f32,
        ];
        header.pool = [
            self.pool.first_layer,
            self.pool.columns,
            self.pool.extent[0],
            self.pool.extent[1],
        ];
        if self.partitions[level][slot] == Some(key) {
            return Ok(());
        }
        let Some((_, _, plumes)) = self.plumes[slot]
            .as_ref()
            .filter(|(tick, _, _)| *tick == stamp.tick)
        else {
            return Err(Error::Unsupported("coarse formations without their key"));
        };
        let base = self.header_words + (level * KEY_COUNT + slot) * PARTITION_WORDS;
        let nodes = side * BRICK + 2;
        let (words, geometry) = geometry::append_plume_list(
            base,
            PARTITION_WORDS,
            plumes,
            &geometry::Region {
                pitch: self.pitch,
                spacing: voxel[0],
                size: [nodes; 2],
                origin: first.map(|axis| f64::from(axis) * voxel[0]),
                bin_width: f64::from(BRICK) * voxel[0],
                sampled_centres: false,
                height_origin: 0.0,
                apron: 0.0,
            },
        )?;
        if self.partitions.iter().flatten().all(Option::is_none) {
            let profile = super::far::profile_mip_words();
            queue.write_buffer(&self.geometry_buffer, 0, bytemuck::cast_slice(profile));
            self.last_upload_bytes += size_of_val(profile) as u64;
        }
        queue.write_buffer(
            &self.geometry_buffer,
            (base * size_of::<geometry::Word>()) as u64,
            bytemuck::cast_slice(&words),
        );
        self.last_upload_bytes += size_of_val(words.as_slice()) as u64;
        let kind = resolve_type(types, stamp.parameters.kind);
        self.headers[level].sources[slot] = [
            geometry.offset,
            geometry.stride,
            geometry.bin_width.to_bits(),
            (kind.base as f32).to_bits(),
        ];
        self.partitions[level][slot] = Some(key);
        Ok(())
    }

    // Write the page-table entries that differ from the ones on the device.
    fn write_pages(&mut self, queue: &wgpu::Queue, view: &wgpu::Buffer) {
        let state = self.pending.as_ref().unwrap_or(&self.committed);
        for (index, level) in state.levels.iter().enumerate() {
            let uploaded = &mut self.uploaded_pages[index];
            let first = level
                .entries
                .iter()
                .zip(uploaded.iter())
                .position(|(a, b)| a != b);
            let last = level
                .entries
                .iter()
                .zip(uploaded.iter())
                .rposition(|(a, b)| a != b);
            if let (Some(first), Some(last)) = (first, last) {
                let offset =
                    self.page_offset + 4 * (u64::from(self.page_bases[index]) + first as u64);
                queue.write_buffer(
                    view,
                    offset,
                    bytemuck::cast_slice(&level.entries[first..=last]),
                );
                self.last_upload_bytes += 4 * (last - first + 1) as u64;
                uploaded.copy_from_slice(&level.entries);
            }
        }
    }

    /// Commit the residency the submitted recording filled.
    pub(super) fn submitted(&mut self) {
        if let Some(state) = self.pending.take() {
            self.committed = state;
        }
        for entering in &mut self.entering {
            entering.fill(false);
        }
    }

    /// Whether the recording fills any brick.
    pub(super) fn runs(&self) -> bool {
        !self.jobs.is_empty()
    }

    #[expect(clippy::cast_possible_truncation, reason = "bounded job rows")]
    pub(super) fn encode(&self, pass: &mut wgpu::ComputePass<'_>) {
        if self.jobs.is_empty() {
            return;
        }
        let jobs = self.jobs.len() as u32;
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.dispatch_workgroups(
            NODE_COUNT.div_ceil(64),
            jobs.min(MAX_JOBS_PER_ROW),
            jobs.div_ceil(MAX_JOBS_PER_ROW),
        );
        pass.set_pipeline(&self.occupy);
        pass.set_bind_group(0, &self.occupy_bind, &[]);
        pass.dispatch_workgroups(
            1,
            jobs.min(MAX_JOBS_PER_ROW),
            jobs.div_ceil(MAX_JOBS_PER_ROW),
        );
    }

    /// Node words the recording evaluates and bytes it uploads.
    pub(super) fn fill_work(&self) -> (u64, u64) {
        (
            self.jobs.len() as u64 * u64::from(NODE_COUNT),
            self.last_upload_bytes,
        )
    }

    #[expect(clippy::cast_possible_truncation, reason = "slot-bounded counts")]
    pub(super) fn record(&self, textures: bool) -> CoarseRecord {
        let state = self.state();
        let missing = state.missing();
        let resident = state
            .levels
            .iter()
            .flat_map(|level| &level.entries)
            .filter(|&&entry| entry != EMPTY && entry != MISSING)
            .count() as u32;
        let bytes = u64::from(self.pool.slots) * u64::from(NODE_COUNT) * 4;
        let mut levels = [None; super::MAX_LEVELS];
        for (slot, level) in levels.iter_mut().zip(&self.levels) {
            *slot = Some(*level);
        }
        CoarseRecord {
            levels,
            resident,
            missing,
            slots: self.pool.slots,
            filled: u32::try_from(self.jobs.len()).unwrap_or(u32::MAX),
            pool_bytes: bytes * if textures { 2 } else { 1 },
            largest_binding: 0,
            binding_limit: 0,
        }
    }

    /// The recording's resident bricks, for the local light cache: each
    /// level's voxel, brick side, layers, window origin in bricks and page
    /// entries, and the pool's slot count.
    pub(super) fn light_bricks(&self) -> LightBricks<'_> {
        let state = self.state();
        LightBricks {
            slots: self.pool.slots,
            levels: state
                .levels
                .iter()
                .zip(&self.levels)
                .map(|(state, level)| LightBrickLevel {
                    voxel: level.voxel,
                    side: level.side,
                    origin: state.origin,
                    entries: &state.entries,
                })
                .collect(),
        }
    }

    pub(super) fn buffers(&self) -> [&wgpu::Buffer; 3] {
        [&self.job_buffer, &self.header_buffer, &self.geometry_buffer]
    }

    /// The level's view words: window origin relative to the anchor, page
    /// base, brick side and layers, pool layout and the blend band.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "origin-relative shader parameters"
    )]
    pub(super) fn view(&self, level: usize, anchor: [f64; 2]) -> [[u32; 4]; 3] {
        let state = self.state();
        let origin = state.levels[level].origin;
        let CoarseLevel { voxel, side } = self.levels[level];
        let size = f64::from(BRICK) * voxel[0];
        // Blend across a tenth of the window into the next coarser level.
        let band = 0.1 * f64::from(side * BRICK);
        [
            [
                (f64::from(origin[0]) * size - anchor[0]) as f32,
                (f64::from(origin[1]) * size - anchor[1]) as f32,
                voxel[0] as f32,
                self.bottom as f32,
            ]
            .map(f32::to_bits),
            [
                self.page_base(level),
                side,
                self.layers[level],
                self.pool.first_layer,
            ],
            [voxel[1] as f32, 1.0, band as f32, self.pool.columns as f32].map(f32::to_bits),
        ]
    }

    // Page entries are addressed from the start of the far words.
    #[expect(clippy::cast_possible_truncation, reason = "bounded view buffer")]
    fn page_base(&self, level: usize) -> u32 {
        let first = (self.page_offset / 4) as u32 - (super::VIEW_FIXED_WORDS * 4) as u32;
        first + self.page_bases[level]
    }
}

// Occupied cells of each baked profile on a grid of `count` cells a side,
// ordered x, then z, then height.
fn occupancy(count: usize) -> &'static [Vec<bool>] {
    static GRIDS: std::sync::OnceLock<[Vec<Vec<bool>>; 4]> = std::sync::OnceLock::new();
    let grids = GRIDS.get_or_init(|| {
        std::array::from_fn(|power| {
            let count = 1 << power;
            let side = HEAPED_PLUME_SIDE;
            let intervals = side - 1;
            HEAPED_PLUME_PROFILES
                .chunks_exact(side.pow(3))
                .map(|profile| {
                    let mut cells = vec![false; count * count * count];
                    for y in 0..side {
                        for z in 0..side {
                            for x in 0..side {
                                if profile[(y * side + z) * side + x] == 0 {
                                    continue;
                                }
                                // A texel on a cell boundary belongs to both.
                                let cell = |i: usize| {
                                    let lo = (i * count).saturating_sub(1) / intervals;
                                    let hi = (i * count / intervals).min(count - 1);
                                    lo.min(count - 1)..=hi
                                };
                                for cy in cell(y) {
                                    for cz in cell(z) {
                                        for cx in cell(x) {
                                            cells[cx + count * (cz + count * cy)] = true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    cells
                })
                .collect()
        })
    });
    &grids[count.trailing_zeros() as usize]
}

// Bricks of a level's window that a held formation's support reaches.
// The support is the occupied cells of the formation's baked profile,
// dilated by the profile filter the fill applies at this voxel, and kept
// inside the formation's rectangle and height, where the fill is zero.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "bounded cell and brick indices"
)]
fn reached<'a>(
    level: CoarseLevel,
    layers: u32,
    bottom: f64,
    origin: [i32; 2],
    plumes: impl Iterator<Item = &'a HeapedPlume>,
) -> Vec<bool> {
    let CoarseLevel { voxel, side } = level;
    let size = [f64::from(BRICK) * voxel[0], f64::from(BRICK) * voxel[1]];
    let window = [
        [
            f64::from(origin[0]) * size[0],
            f64::from(origin[0] + side.cast_signed()) * size[0],
        ],
        [
            f64::from(origin[1]) * size[0],
            f64::from(origin[1] + side.cast_signed()) * size[0],
        ],
    ];
    let n = side as usize;
    let mut bricks = vec![false; n * n * layers as usize];
    let intervals = (HEAPED_PLUME_SIDE - 1) as f64;
    {
        for plume in plumes {
            let [cos, sin] = plume.heading;
            let [hx, hz] = plume.half_width;
            let reach = [
                cos.abs() * hx + sin.abs() * hz,
                sin.abs() * hx + cos.abs() * hz,
            ];
            let centre = [plume.origin[0], plume.origin[2]];
            if (0..2).any(|axis| {
                centre[axis] + reach[axis] < window[axis][0]
                    || centre[axis] - reach[axis] > window[axis][1]
            }) {
                continue;
            }
            // The fill's filtered mip at this voxel, and the base texels
            // its trilinear read can spread a value across.
            let texels = intervals
                * (0.5 * voxel[0] / hx.min(hz)).max(voxel[1] / (plume.height * plume.risen()[0]));
            let mip = texels.max(1.0).log2().clamp(0.0, 3.0).ceil();
            let spread = 1.5 * 2.0_f64.powf(mip) + 1.0;
            // Cells no smaller than about a brick.
            let cells = (2.0 * hx.min(hz) / size[0])
                .max(plume.height / size[1])
                .log2()
                .floor()
                .clamp(0.0, 3.0);
            let count = 1usize << (cells as usize);
            let occupied = &occupancy(count)[plume.profile];
            for (cell, &on) in occupied.iter().enumerate() {
                if !on {
                    continue;
                }
                let at = [cell % count, cell / count / count, cell / count % count];
                // Texel bounds of the cell, dilated by the filter, in
                // the plume frame from -1 to 1 across and 0 to 1 up.
                let bounds = at.map(|i| {
                    let lo = i as f64 * intervals / count as f64 - spread;
                    let hi = (i + 1) as f64 * intervals / count as f64 + spread;
                    [lo.max(0.0) / intervals, hi.min(intervals) / intervals]
                });
                let local = [
                    bounds[0].map(|u| u * 2.0 - 1.0),
                    bounds[2].map(|u| u * 2.0 - 1.0),
                ];
                let mut lo = [f64::INFINITY; 2];
                let mut hi = [f64::NEG_INFINITY; 2];
                for u in local[0] {
                    for v in local[1] {
                        let (x, z) = (u * hx, v * hz);
                        let world = [centre[0] + cos * x - sin * z, centre[1] + sin * x + cos * z];
                        for axis in 0..2 {
                            lo[axis] = lo[axis].min(world[axis]);
                            hi[axis] = hi[axis].max(world[axis]);
                        }
                    }
                }
                let [least, most] = plume.risen();
                let height = [bounds[1][0] * least, bounds[1][1] * most]
                    .map(|v| plume.origin[1] + v * plume.height - bottom);
                let brick = |value: f64, size: f64| (value / size).floor();
                let range = |lo: f64, hi: f64, first: i32, count: i32, size: f64| {
                    let a = (brick(lo, size) as i64).max(i64::from(first));
                    let b = (brick(hi, size) as i64).min(i64::from(first + count - 1));
                    (a as i32)..=(b as i32)
                };
                let side = side.cast_signed();
                let xs = range(lo[0], hi[0], origin[0], side, size[0]);
                let zs = range(lo[1], hi[1], origin[1], side, size[0]);
                let ys = range(height[0], height[1], 0, layers.cast_signed(), size[1]);
                for y in ys {
                    for z in zs.clone() {
                        for x in xs.clone() {
                            let local = [x - origin[0], z - origin[1]].map(|v| v as usize);
                            bricks[local[0] + n * (local[1] + n * y as usize)] = true;
                        }
                    }
                }
            }
        }
    }
    bricks
}

// Bricks of a level wholly inside the region where the next finer level
// takes the whole share for every footprint: the fine levels for the first
// coarse level.
fn covered(
    levels: &[CoarseLevel],
    layers: &[u32],
    fine: [f64; 2],
    index: usize,
    origins: &[[i32; 2]],
    air: [f64; 2],
) -> Vec<bool> {
    let CoarseLevel { voxel, side } = levels[index];
    let size = f64::from(BRICK) * voxel[0];
    let [lo, hi]: [[f64; 2]; 2] = if index == 0 {
        // The coarsest fine level blends over max(1, 0.15 size) voxels
        // from half a voxel inside its edge; keep a voxel more.
        let [spacing, count] = fine;
        let band = 0.5 + (0.15 * count).max(1.0) + 1.0;
        let origin = air.map(|axis| (axis / spacing).floor() - (count / 2.0).floor());
        [
            origin.map(|axis| (axis + band) * spacing),
            origin.map(|axis| (axis + count - band) * spacing),
        ]
    } else {
        // Readers hand a level's share to the next coarser one for
        // footprints up to four first-level voxels, so a level keeps its
        // bricks under any finer level that a footprint may skip.
        let finer = levels[index - 1];
        if finer.voxel[0] < 4.0 * levels[0].voxel[0] {
            return vec![false; (side * side * layers[index]) as usize];
        }
        let finer_size = f64::from(BRICK) * finer.voxel[0];
        let band = (0.1 * f64::from(finer.side * BRICK) + 1.0) * finer.voxel[0];
        let origin = origins[index - 1].map(|axis| f64::from(axis) * finer_size);
        let extent = f64::from(finer.side) * finer_size;
        [
            origin.map(|axis| axis + band),
            origin.map(|axis| axis + extent - band),
        ]
    };
    let layers = layers[index] as usize;
    let count = side as usize;
    let mut covered = vec![false; count * count * layers];
    for z in 0..count {
        for x in 0..count {
            let start = [x, z].map(|axis| i32::try_from(axis).expect("bounded window"));
            let first = [0, 1].map(|axis| f64::from(start[axis] + origins[index][axis]) * size);
            let inside =
                (0..2).all(|axis| first[axis] >= lo[axis] && first[axis] + size <= hi[axis]);
            if inside {
                for y in 0..layers {
                    covered[x + count * (z + count * y)] = true;
                }
            }
        }
    }
    covered
}
