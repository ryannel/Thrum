//! The local light cache (WP46): its nodes in the weather volume's
//! addressing, the bounded fill each recording dispatches and the selection
//! between the cache and the diagnostic tap path.
//!
//! The cache keeps one authority for residency. Beside each fine level it is
//! a toroidal grid on the level's lattice, and for each slot of the coarse
//! levels' brick pool it holds a brick of 5³ nodes at every second density
//! node, found through the same page tables. A slot's light is marked ready
//! only once it holds the brick its page entry names, so an entering brick
//! is filled before any sample reads it; until then the sample reads the next
//! coarser cache level or the Sun path alone, and the shader counts it.
use crate::weather_volume::{FineLight, LightBricks};
use std::sync::{Arc, Mutex};
use thrum_render::runtime::DeviceSite;

/// Fixed header words before the job, flag and node words.
const HEAD_WORDS: u64 = 4 + 4 + 64 + 4;
/// Jobs a recording may dispatch: one workgroup of 128 lanes each.
const MAX_JOBS: u32 = 2048;
/// One packed lattice address per request. A collision defers one update.
const REQUESTS: u32 = 262_144;
/// Words a node holds.
const NODE_WORDS: u64 = 3;
/// Nodes along each side of a slot's light brick.
const BRICK_SIDE: u32 = 5;
const BRICK_NODES: u64 = (BRICK_SIDE * BRICK_SIDE * BRICK_SIDE) as u64;
/// Local light taps fall to nothing by 65 km; bricks beyond this are not lit.
const REACH_M: f64 = 70_000.0;
/// The path direction may move this far before the cache is refilled.
const PATH_BOUND_COS: f32 = 0.999_85;
/// Jobs of the steady refresh a recording takes.
pub(crate) const DEFAULT_FILL: u32 = 512;
/// Ticks each arm holds when the diagnostic selection alternates.
pub(crate) const ALTERNATE_TICKS: u64 = 120;

/// Where a lit valley sample takes its local light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LocalLight {
    /// One filtered read of the local light cache at each level it blends.
    #[default]
    Cache,
    /// The diagnostic selection: the local light taps at each sample.
    Taps,
    /// Alternate the two every given number of ticks, starting with the cache.
    Alternate(u64),
}

impl LocalLight {
    /// Whether the cache lights the recording of `tick`.
    #[must_use]
    pub fn cache_at(self, tick: u64) -> bool {
        match self {
            Self::Cache => true,
            Self::Taps => false,
            Self::Alternate(ticks) => (tick / ticks.max(1)).is_multiple_of(2),
        }
    }
}

/// Why a sky lights its billows with taps at every sample, which costs more than the cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoLightCache {
    /// The cache for these coarse levels needs a larger storage binding than the device has.
    TooLarge {
        /// Bytes the cache needs. [`LightRecord::binding_limit`] is what there is.
        bytes: u64,
    },
    /// The sky has ground condensate, whose march uses the cache's binding.
    Ground,
}

impl NoLightCache {
    /// Why a sky with coarse levels has no cache, whose size and largest size are in bytes.
    fn why(ground: bool, bytes: u64, limit: u64) -> Option<Self> {
        if ground {
            return Some(Self::Ground);
        }
        (bytes > limit).then_some(Self::TooLarge { bytes })
    }
}

/// What the cache cost and held across submitted frames.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LightRecord {
    /// Why there is no cache, when a sky with coarse levels has none.
    pub without: Option<NoLightCache>,
    /// Whether the latest submitted frame read the cache.
    pub cached: bool,
    /// Submitted frames lit from the cache.
    pub cache_frames: u64,
    /// Submitted frames lit by the local light taps.
    pub tap_frames: u64,
    /// Cache nodes filled, summed over frames that read the cache.
    pub nodes_filled: u64,
    /// The most nodes one frame filled.
    pub nodes_filled_peak: u64,
    /// Cache nodes the volume's levels and pool hold.
    pub nodes: u64,
    /// Bytes of the cache's buffer.
    pub bytes: u64,
    /// The device's storage binding limit.
    pub binding_limit: u64,
    /// Lit samples within the taps' reach that the cache held less than half of,
    /// counted by the shaders since preparation.
    pub fallback_samples: u64,
    /// The submitted frame of the last fallback reading that rose.
    pub last_fallback_frame: u64,
    /// Lit samples at deck heights that no resident brick or fine level
    /// holds. The density path there is procedural and never reads the
    /// volume, so the cache has no voxel for them by construction; they take
    /// the Sun path alone and are counted apart from the fallbacks.
    pub deck_samples: u64,
    /// The submitted frame of the last deck reading that rose.
    pub last_deck_frame: u64,
    /// Fine levels whose light was not ready in the latest frame.
    pub fine_filling: u32,
    /// Resident coarse slots whose light was not ready in the latest frame.
    pub bricks_waiting: u32,
}

#[derive(Clone, Copy)]
struct Fine {
    origin: Option<[i32; 2]>,
    ready: bool,
    refill: Option<u32>,
    base: u64,
    size: u32,
    heights: u32,
}

#[derive(Clone, Copy, Default)]
struct Cycle {
    cursor: u64,
    running: bool,
    started: f64,
    path: [f32; 3],
    key: u64,
}

// The shaders' fallback count, copied out after a submission and read when
// its map completes, never waited on.
#[derive(Default)]
struct Readback {
    busy: bool,
    /// Fallbacks, deck samples, visible refreshes and peak node count.
    value: Option<[u32; 4]>,
    refreshed: u32,
}

pub(crate) struct LightCache {
    pub(crate) buffer: wgpu::Buffer,
    device: wgpu::Device,
    queue: wgpu::Queue,
    staging: wgpu::Buffer,
    readback: Arc<Mutex<Readback>>,
    enabled: bool,
    without: Option<NoLightCache>,
    pub(super) requests: u32,
    refresh_visible: bool,
    selection: LocalLight,
    fine: Vec<Fine>,
    slots: Vec<Option<(usize, [i32; 3])>>,
    flags: Vec<u32>,
    flag_base: u64,
    brick_base: u64,
    jobs: Vec<[u32; 4]>,
    cycle: Cycle,
    budget: u32,
    /// Frames over which the light that a view reads is refreshed while the weather turns.
    visible_parts: u32,
    cached: bool,
    nodes: u64,
    filled: u64,
    fine_filling: u32,
    bricks_waiting: u32,
    binding_limit: u64,
}

pub(crate) struct Frame<'a> {
    pub tick: u64,
    pub weather_time: f64,
    pub newest_key: u64,
    pub path: [f32; 3],
    pub extinction: f32,
    pub pixel_angle: f32,
    /// The camera in the weather volume's frame.
    pub camera: [f64; 2],
    pub anchor: [f64; 2],
    pub reset: bool,
    /// A read-only capture: no fill, no change to what the cache holds.
    pub capture: bool,
    /// Weather seconds before an unchanged cache refreshes.
    pub age: f64,
    pub weather_rate: f64,
    /// Whether coverage or cloud type is actively changing across the refresh cycle.
    pub weather_changing: bool,
    pub fine: &'a [FineLight],
    pub coarse: Option<&'a LightBricks<'a>>,
}

impl LightCache {
    /// Size the cache for the volume's levels. Without coarse levels the
    /// valley path is not taken and the cache holds only its header, as it
    /// does behind ground condensate, which leaves it no binding.
    pub(crate) fn new(
        device: &DeviceSite,
        queue: &wgpu::Queue,
        fine: &[FineLight],
        slots: Option<u32>,
        ground: bool,
    ) -> Self {
        let limit = device.limits().max_storage_buffer_binding_size;
        let jobs_words = 4 * u64::from(MAX_JOBS);
        let flag_words = slots.map_or(0, |slots| u64::from(slots.div_ceil(32)));
        let mut words = jobs_words + flag_words;
        let mut levels = Vec::new();
        for level in fine {
            levels.push(Fine {
                origin: None,
                ready: false,
                refill: None,
                base: words,
                size: level.size,
                heights: level.heights,
            });
            words += u64::from(level.size)
                * u64::from(level.size)
                * u64::from(level.heights)
                * NODE_WORDS;
        }
        let brick_base = words;
        words += u64::from(slots.unwrap_or(0)) * BRICK_NODES * NODE_WORDS;
        let bytes = (HEAD_WORDS + words) * 4;
        let requests = if slots.is_some()
            && bytes + 4 * u64::from(REQUESTS) <= limit.min(device.limits().max_buffer_size)
        {
            REQUESTS
        } else {
            4
        };
        let bytes = bytes + 4 * u64::from(requests);
        let limit = limit.min(device.limits().max_buffer_size);
        let without = slots.and_then(|_| NoLightCache::why(ground, bytes, limit));
        let enabled = slots.is_some() && without.is_none();
        let size = if enabled { bytes } else { HEAD_WORDS * 4 + 32 };
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud local light cache"),
            size,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let nodes = (words - jobs_words - flag_words) / NODE_WORDS;
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud local light fallbacks"),
            size: 16,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            buffer,
            device: (**device).clone(),
            queue: queue.clone(),
            staging,
            readback: Arc::default(),
            enabled,
            without,
            requests,
            refresh_visible: false,
            selection: LocalLight::Cache,
            fine: if enabled { levels } else { Vec::new() },
            slots: vec![None; slots.unwrap_or(0) as usize],
            flags: vec![0; usize::try_from(flag_words).unwrap_or(0)],
            flag_base: jobs_words,
            brick_base,
            jobs: Vec::new(),
            cycle: Cycle::default(),
            budget: DEFAULT_FILL,
            visible_parts: 1,
            cached: false,
            nodes: if enabled { nodes } else { 0 },
            filled: 0,
            fine_filling: 0,
            bricks_waiting: 0,
            binding_limit: limit,
        }
    }

    /// Whether the sky has coarse levels, whose light a cache can hold.
    pub(crate) fn applies(&self) -> bool {
        self.enabled || self.without.is_some()
    }

    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn set_selection(&mut self, selection: LocalLight) {
        self.selection = selection;
    }

    pub(crate) fn set_fill(&mut self, jobs: u32) {
        self.budget = jobs.clamp(1, MAX_JOBS);
        self.visible_parts = (DEFAULT_FILL / self.budget)
            .next_power_of_two()
            .clamp(1, 16);
    }

    /// Take the last completed fallback count, then copy out the next.
    pub(crate) fn submitted(&mut self, ordinal: u32, record: &mut LightRecord) {
        let Ok(mut readback) = self.readback.lock() else {
            return;
        };
        if let Some([fallbacks, deck, refreshed, peak]) = readback.value.take() {
            record.nodes_filled += u64::from(refreshed.wrapping_sub(readback.refreshed));
            readback.refreshed = refreshed;
            record.nodes_filled_peak = record.nodes_filled_peak.max(u64::from(peak));
            let fallbacks = u64::from(fallbacks);
            if fallbacks > record.fallback_samples {
                record.last_fallback_frame = u64::from(ordinal);
            }
            record.fallback_samples = fallbacks;
            let deck = u64::from(deck);
            if deck > record.deck_samples {
                record.last_deck_frame = u64::from(ordinal);
            }
            record.deck_samples = deck;
        }
        if readback.busy || !self.enabled {
            return;
        }
        readback.busy = true;
        drop(readback);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("cloud local light fallbacks"),
            });
        encoder.copy_buffer_to_buffer(&self.buffer, 16, &self.staging, 0, 16);
        self.queue.submit([encoder.finish()]);
        let staging = self.staging.clone();
        let readback = Arc::clone(&self.readback);
        self.staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let value = result
                    .ok()
                    .and_then(|()| staging.slice(..).get_mapped_range().ok())
                    .map(|bytes| {
                        let word = |at: usize| {
                            u32::from_le_bytes([
                                bytes[at],
                                bytes[at + 1],
                                bytes[at + 2],
                                bytes[at + 3],
                            ])
                        };
                        [word(0), word(4), word(8), word(12)]
                    });
                staging.unmap();
                if let Ok(mut readback) = readback.lock() {
                    readback.busy = false;
                    readback.value = value;
                }
            });
    }

    pub(crate) fn record_into(&self, record: &mut LightRecord) {
        record.without = self.without;
        record.cached = self.cached;
        if self.cached {
            record.cache_frames += 1;
            record.nodes_filled += self.filled;
            record.nodes_filled_peak = record.nodes_filled_peak.max(self.filled);
        } else {
            record.tap_frames += 1;
        }
        record.nodes = self.nodes;
        record.bytes = self.buffer.size();
        record.binding_limit = self.binding_limit;
        record.fine_filling = self.fine_filling;
        record.bricks_waiting = self.bricks_waiting;
    }

    /// Plan this recording's fill and write the header, jobs and flags.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_possible_wrap,
        clippy::too_many_lines,
        reason = "bounded window, slot and job indices"
    )]
    pub(crate) fn upload(&mut self, queue: &wgpu::Queue, frame: &Frame<'_>) {
        self.jobs.clear();
        self.refresh_visible = false;
        self.filled = 0;
        self.cached = self.enabled && self.selection.cache_at(frame.tick);
        let mut head = [0u32; 4];
        head[0] = u32::from(!self.cached);
        if !self.cached {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&head));
            return;
        }
        // A capture reads the cache as it stands and changes nothing.
        if frame.capture {
            head = [2, 0, self.flag_base as u32, self.brick_base as u32];
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&head));
            return;
        }
        if frame.reset {
            for fine in &mut self.fine {
                fine.origin = None;
                fine.ready = false;
                fine.refill = None;
            }
            self.slots.fill(None);
            self.cycle = Cycle::default();
        }
        // Until every level and resident brick holds light, the fill takes the
        // whole job array so a cut or a start is lit within a few dozen frames;
        // afterwards it keeps the steady budget.
        let warming = self.bricks_waiting > 0 || self.fine.iter().any(|fine| !fine.ready);
        let mut budget = if warming { MAX_JOBS } else { self.budget };
        // Fine levels follow their window. A small move fills the columns that
        // entered before the trace, whatever the steady budget is, because a
        // level that refills whole goes unlit and a deck then flashes. Only a
        // move past the job array does that, and samples read the next level.
        for (index, (fine, level)) in self.fine.iter_mut().zip(frame.fine).enumerate() {
            if fine.origin == Some(level.origin) {
                continue;
            }
            let size = level.size as i32;
            let shift = fine.origin.filter(|_| fine.ready).and_then(|old| {
                let shift = [level.origin[0] - old[0], level.origin[1] - old[1]];
                (shift[0].abs() < size && shift[1].abs() < size).then_some(shift)
            });
            fine.origin = Some(level.origin);
            let entering = shift.map(|shift| {
                let mut columns = Vec::new();
                for z in 0..size {
                    for x in 0..size {
                        let old = [x + shift[0], z + shift[1]];
                        if old.iter().any(|axis| !(0..size).contains(axis)) {
                            columns.push([index as u32, x as u32, z as u32, 0]);
                        }
                    }
                }
                columns
            });
            match entering {
                Some(columns) if self.jobs.len() + columns.len() <= MAX_JOBS as usize => {
                    budget = budget.saturating_sub(columns.len() as u32);
                    self.jobs.extend(columns);
                }
                _ => {
                    fine.ready = false;
                    fine.refill = Some(0);
                }
            }
        }
        // Fine levels refilling after a large move or a reset.
        for (index, fine) in self.fine.iter_mut().enumerate() {
            let Some(mut cursor) = fine.refill else {
                continue;
            };
            let total = fine.size * fine.size;
            while cursor < total && budget > 0 {
                self.jobs
                    .push([index as u32, cursor % fine.size, cursor / fine.size, 0]);
                cursor += 1;
                budget -= 1;
            }
            if cursor >= total {
                fine.refill = None;
                fine.ready = true;
            } else {
                fine.refill = Some(cursor);
            }
        }
        // Coarse slots: what each resident brick needs, nearest first.
        let fine_count = self.fine.len();
        let mut wanted: Vec<Option<(usize, [i32; 3])>> = vec![None; self.slots.len()];
        let mut entering = Vec::new();
        if let Some(coarse) = frame.coarse {
            for (level_index, level) in coarse.levels.iter().enumerate() {
                let side = level.side as usize;
                let brick = 8.0 * level.voxel[0];
                for (at, &entry) in level.entries.iter().enumerate() {
                    if entry == 0 || entry == u32::MAX {
                        continue;
                    }
                    let local = [at % side, at / (side * side), at / side % side];
                    let centre = [0, 2].map(|axis| {
                        let origin = level.origin[axis / 2];
                        (f64::from(origin) + local[axis] as f64 + 0.5) * brick
                            - frame.anchor[axis / 2]
                    });
                    let distance = (centre[0] - frame.camera[0]).hypot(centre[1] - frame.camera[1])
                        - 0.71 * brick;
                    if distance > REACH_M {
                        continue;
                    }
                    let slot = (entry - 1) as usize;
                    let world = [
                        level.origin[0] + local[0] as i32,
                        local[1] as i32,
                        level.origin[1] + local[2] as i32,
                    ];
                    let identity = (level_index, world);
                    wanted[slot] = Some(identity);
                    if self.slots[slot] != Some(identity) {
                        entering.push((distance, slot, level_index, local));
                    }
                }
            }
        }
        entering.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.bricks_waiting = 0;
        // An entering brick is lit before any sample may read it: entering
        // bricks may take the whole job array, and the refresh cycle then
        // takes what remains of the steady budget.
        let mut room = (MAX_JOBS as usize).saturating_sub(self.jobs.len());
        for (_, slot, level_index, local) in entering {
            if room == 0 {
                self.slots[slot] = None;
                self.bricks_waiting += 1;
                continue;
            }
            room -= 1;
            budget = budget.saturating_sub(1);
            self.jobs
                .push(brick_job(fine_count + level_index, slot as u32, local));
            self.slots[slot] = wanted[slot];
        }
        // Slots no brick names any more hold nothing a page entry can reach.
        for (slot, held) in self.slots.iter_mut().enumerate() {
            if wanted[slot].is_none() {
                *held = None;
            }
        }
        // Refresh: one pass over every ready node, restarted when the keys
        // turned, the path direction moved past its bound or the age passed.
        let path_moved = {
            let [a, b, c] = self.cycle.path;
            a * frame.path[0] + b * frame.path[1] + c * frame.path[2] < PATH_BOUND_COS
        };
        if !self.cycle.running
            && (self.cycle.key != frame.newest_key
                || path_moved
                || frame.weather_time - self.cycle.started >= frame.age)
        {
            self.cycle = Cycle {
                cursor: 0,
                running: true,
                started: frame.weather_time,
                path: frame.path,
                key: frame.newest_key,
            };
        }
        if self.cycle.running {
            let fine_units: u64 = self
                .fine
                .iter()
                .map(|fine| u64::from(fine.size) * u64::from(fine.size))
                .sum();
            let units = fine_units + self.slots.len() as u64;
            while budget > 0 && self.cycle.cursor < units {
                let unit = self.cycle.cursor;
                self.cycle.cursor += 1;
                if unit < fine_units {
                    let mut rest = unit;
                    for (index, fine) in self.fine.iter().enumerate() {
                        let count = u64::from(fine.size) * u64::from(fine.size);
                        if rest < count {
                            if fine.ready {
                                let column = rest as u32;
                                self.jobs.push([
                                    index as u32,
                                    column % fine.size,
                                    column / fine.size,
                                    0,
                                ]);
                                budget -= 1;
                            }
                            break;
                        }
                        rest -= count;
                    }
                } else {
                    let slot = (unit - fine_units) as usize;
                    if let Some((level_index, world)) = self.slots[slot]
                        && let Some(coarse) = frame.coarse
                    {
                        let level = &coarse.levels[level_index];
                        let local = [
                            (world[0] - level.origin[0]) as usize,
                            world[1] as usize,
                            (world[2] - level.origin[1]) as usize,
                        ];
                        self.jobs
                            .push(brick_job(fine_count + level_index, slot as u32, local));
                        budget -= 1;
                    }
                }
            }
            if self.cycle.cursor >= units {
                self.cycle.running = false;
            }
        }
        // Flags: a slot's light is ready when it holds the brick its entry names.
        self.flags.fill(0);
        for (slot, held) in self.slots.iter().enumerate() {
            if held.is_some() {
                self.flags[slot / 32] |= 1 << (slot % 32);
            }
        }
        self.fine_filling = self.fine.iter().filter(|fine| !fine.ready).count() as u32;
        self.filled = self
            .jobs
            .iter()
            .map(|job| {
                if (job[0] & 255) as usize >= fine_count {
                    BRICK_NODES
                } else {
                    u64::from(self.fine[(job[0] & 255) as usize].heights)
                }
            })
            .sum();
        // Header: selection, jobs, flag and brick bases; counters are left to
        // the shaders.
        head = [
            0,
            self.jobs.len() as u32,
            self.flag_base as u32,
            self.brick_base as u32,
        ];
        let mut levels = [[0u32; 4]; 16];
        for (index, (fine, level)) in self.fine.iter().zip(frame.fine).enumerate() {
            let origin = fine.origin.unwrap_or(level.origin);
            let wrap = |value: i32| value.rem_euclid(fine.size as i32) as u32;
            levels[2 * index] = [
                if fine.ready { 1 } else { 2 },
                fine.base as u32,
                wrap(origin[0]),
                wrap(origin[1]),
            ];
            levels[2 * index + 1] = [
                (level.origin[0] - origin[0]) as u32,
                (level.origin[1] - origin[1]) as u32,
                fine.heights,
                fine.size,
            ];
        }
        if let Some(coarse) = frame.coarse {
            for index in 0..coarse.levels.len() {
                levels[2 * (fine_count + index)] = [3, 0, 0, 0];
            }
        }
        // Size the sweep independently of transient entering jobs and repeated ticks.
        let columns = self
            .fine
            .iter()
            .map(|fine| fine.size * fine.size)
            .sum::<u32>();
        let sweep = (columns + self.slots.len() as u32).div_ceil(self.budget);
        self.refresh_visible = self.requests == REQUESTS
            && (frame.weather_changing
                || needs_visible_refresh(sweep, frame.weather_rate, frame.age));
        let params = [
            frame.extinction.max(1e-6),
            frame.pixel_angle,
            f32::from(self.refresh_visible),
            (frame.tick % u64::from(self.visible_parts)) as f32,
        ];
        queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&head));
        queue.write_buffer(&self.buffer, 32, bytemuck::cast_slice(&levels));
        queue.write_buffer(&self.buffer, 32 + 256, bytemuck::cast_slice(&params));
        if self.refresh_visible {
            // The first request word counts all nodes filled this frame.
            queue.write_buffer(
                &self.buffer,
                HEAD_WORDS * 4,
                &(self.filled as u32).to_le_bytes(),
            );
        }
        let words = (HEAD_WORDS + u64::from(self.requests)) * 4;
        if !self.jobs.is_empty() {
            queue.write_buffer(&self.buffer, words, bytemuck::cast_slice(&self.jobs));
        }
        if !self.flags.is_empty() {
            queue.write_buffer(
                &self.buffer,
                words + self.flag_base * 4,
                bytemuck::cast_slice(&self.flags),
            );
        }
    }

    /// Dispatch the recording's fill, before the trace reads the cache.
    #[expect(clippy::cast_possible_truncation, reason = "bounded job count")]
    pub(crate) fn encode(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        pipeline: &thrum_render::runtime::ComputePipeline,
    ) {
        if !self.cached || (self.jobs.is_empty() && !self.refresh_visible) {
            return;
        }
        let jobs = self.jobs.len() as u32;
        pass.set_pipeline(pipeline);
        // Separate dispatches order writes to a node requested by both
        // the sweep and the view. Ordinary jobs use only one workgroup row.
        if jobs > 0 {
            pass.dispatch_workgroups(jobs, 1, 1);
        }
        if self.refresh_visible {
            pass.dispatch_workgroups(REQUESTS / (2 * 128 * self.visible_parts), 2, 1);
        }
    }

    /// Bytes of the cache's buffer.
    pub(crate) fn bytes(&self) -> u64 {
        self.buffer.size()
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "window-bounded brick indices"
)]
fn brick_job(level: usize, slot: u32, local: [usize; 3]) -> [u32; 4] {
    [
        level as u32 | (local[1] as u32) << 8,
        slot,
        local[0] as u32,
        local[2] as u32,
    ]
}

// A sweep that outlasts the refresh period even at the 120 Hz target
// cannot follow the weather. Keep the sweep for unseen parts of the sky
// and refresh the previous view's nodes before marching the next view.
fn needs_visible_refresh(frames: u32, rate: f64, age: f64) -> bool {
    f64::from(frames) * rate > 120.0 * age
}

#[cfg(test)]
mod tests {
    use super::{LocalLight, NoLightCache, needs_visible_refresh};

    #[test]
    fn a_cache_that_does_not_fit_says_what_it_needs() {
        assert_eq!(NoLightCache::why(false, 100, 100), None);
        let large = NoLightCache::why(false, 101, 100);
        assert_eq!(large, Some(NoLightCache::TooLarge { bytes: 101 }));
        assert_eq!(NoLightCache::why(true, 1, 100), Some(NoLightCache::Ground));
    }

    #[test]
    fn light_tracks_weather_time_per_sweep() {
        assert!(!needs_visible_refresh(216, 1.0, 4.0));
        assert!(needs_visible_refresh(216, 60.0, 4.0));
        assert!(!needs_visible_refresh(60, 8.0, 4.0));
        assert!(needs_visible_refresh(61, 8.0, 4.0));
    }

    #[test]
    fn alternate_selection_starts_with_the_cache() {
        let alternate = LocalLight::Alternate(120);
        assert!(alternate.cache_at(0));
        assert!(alternate.cache_at(119));
        assert!(!alternate.cache_at(120));
        assert!(alternate.cache_at(240));
        assert!(LocalLight::Cache.cache_at(120));
        assert!(!LocalLight::Taps.cache_at(0));
    }
}
