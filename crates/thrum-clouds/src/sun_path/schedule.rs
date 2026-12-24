use crate::{Error, RowStamp, SunProfile};
use thrum_cloud_model::State;
use thrum_render::contribution::{EffectState, EffectStep, EffectTime};

/// A change of the weather's controls this small is a step of a turning sky, and not a new sky.
const TURN_STEP: f64 = 0.01;
/// A change of the Sun's direction this small is a step of its way over the sky, and not a new hour.
const SUN_STEP: f32 = 0.02;
/// The longest that the light on the ground takes to reach a step, in weather seconds.
const LONGEST_BLEND: f64 = 0.25;

/// How the ground field goes from one step of a turning sky to the next. A step takes as long as the
/// one before it did, so that the light falls at an even pace.
#[derive(Clone, Copy, Debug)]
struct Blend {
    /// Weather seconds since the last step, and those left until the field is at it.
    since: f64,
    left: f64,
    /// How much of the way to its sum of depths the field goes in this frame.
    share: f32,
    runs: bool,
}

impl Blend {
    const DONE: Self = Self {
        since: LONGEST_BLEND,
        left: 0.0,
        share: 1.0,
        runs: false,
    };

    #[expect(clippy::cast_possible_truncation, reason = "a share from 0 to 1")]
    fn next(self, change: f64, elapsed: f64) -> Self {
        // While the weather stands still, what is written is what is there.
        if elapsed <= 0.0 {
            return Self {
                since: self.since,
                ..Self::DONE
            };
        }
        let since = (self.since + elapsed).min(LONGEST_BLEND);
        let left = match change {
            0.0 => self.left,
            step if step < TURN_STEP => since,
            _ => 0.0,
        };
        Self {
            since: if change == 0.0 { since } else { 0.0 },
            left: (left - elapsed).max(0.0),
            share: if left > elapsed {
                (elapsed / left) as f32
            } else {
                1.0
            },
            runs: left > 0.0,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PlacedInput {
    pub(crate) lease_changed: bool,
    pub(crate) map_dirty: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct ScheduleInput<'a> {
    pub(crate) time: EffectTime,
    pub(crate) state: &'a State,
    pub(crate) camera: [f64; 2],
    pub(crate) sun: [f32; 3],
    pub(crate) cut: bool,
    pub(crate) deck: f64,
    pub(crate) local_volumes: bool,
    pub(crate) placed: Option<PlacedInput>,
}

#[derive(Debug)]
pub(crate) struct SunSchedule {
    pub(crate) profile: SunProfile,
    ground_needs_refresh: bool,
    clock: EffectState,
    origins: [[f64; 2]; 3],
    pending_origins: [[f64; 2]; 3],
    direction: [f32; 3],
    pending_direction: [f32; 3],
    runs: bool,
    ranges: [(u32, u32); 3],
    stamps: [Vec<RowStamp>; 3],
    pending_stamps: [Vec<RowStamp>; 3],
    pub(crate) row_placed: [Vec<u64>; 3],
    pending_row_placed: [Vec<u64>; 3],
    pub(crate) placed_revision: u64,
    pending_placed_revision: u64,
    last_stamp: Option<RowStamp>,
    pending_stamp: Option<RowStamp>,
    blend: Blend,
    pending_blend: Blend,
}

impl SunSchedule {
    pub(crate) fn new(profile: SunProfile) -> Self {
        let size = profile.size as usize;
        Self {
            profile,
            ground_needs_refresh: false,
            clock: EffectState::new(0),
            origins: [[0.0; 2]; 3],
            pending_origins: [[0.0; 2]; 3],
            direction: [0.0, 1.0, 0.0],
            pending_direction: [0.0, 1.0, 0.0],
            runs: false,
            ranges: [(0, 0); 3],
            stamps: std::array::from_fn(|_| Vec::with_capacity(size)),
            pending_stamps: std::array::from_fn(|_| Vec::with_capacity(size)),
            row_placed: std::array::from_fn(|_| Vec::with_capacity(size)),
            pending_row_placed: std::array::from_fn(|_| Vec::with_capacity(size)),
            placed_revision: 0,
            pending_placed_revision: 0,
            last_stamp: None,
            pending_stamp: None,
            blend: Blend::DONE,
            pending_blend: Blend::DONE,
        }
    }

    pub(crate) fn set_maximum_ages(&mut self, ages: [f64; 3]) {
        for (level, age) in self.profile.levels.iter_mut().zip(ages) {
            level.maximum_age = age;
        }
    }

    pub(crate) fn invalidate(&mut self) {
        self.clock.invalidate();
    }

    pub(crate) fn rebuild(&mut self, generation: u64, epoch: u64) {
        self.clock.rebuild(generation, epoch);
    }

    pub(crate) fn mark_ground_dirty(&mut self) {
        self.ground_needs_refresh = true;
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "finite direction uniforms narrow from f64 trigonometry"
    )]
    pub(crate) fn plan(&mut self, input: ScheduleInput<'_>) -> Result<bool, Error> {
        let step = self.clock.begin(input.time, u64::MAX, [0; 2]);
        if !input.camera.iter().all(|x| x.is_finite())
            || !input.sun.iter().all(|x| x.is_finite())
            || input.sun.iter().map(|x| x * x).sum::<f32>() < 0.5
        {
            return Err(Error::Unsupported("Sun path frame coordinates"));
        }
        let elevation = f64::from(input.sun[1])
            .clamp(-1.0, 1.0)
            .asin()
            .max(self.profile.lowest_elevation);
        let horizontal = f64::from(input.sun[0]).hypot(f64::from(input.sun[2]));
        let azimuth = if horizontal > 1e-12 {
            [
                f64::from(input.sun[0]) / horizontal,
                f64::from(input.sun[2]) / horizontal,
            ]
        } else {
            [1.0, 0.0]
        };
        self.pending_direction = [
            (azimuth[0] * elevation.cos()) as f32,
            elevation.sin() as f32,
            (azimuth[1] * elevation.cos()) as f32,
        ];
        let steady_high = input.local_volumes
            && self.pending_direction[1].min(self.direction[1]) >= 0.55
            && !input.cut
            && !input.time.capture;
        let tolerance = if steady_high {
            // Smooth high-Sun rotation stays sub-texel across batched row
            // updates instead of triggering full 3-level resets every second.
            0.008
        } else {
            0.0005
        };
        let sun_step = self
            .pending_direction
            .iter()
            .zip(self.direction)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        let jumped = sun_step > tolerance;
        self.pending_origins = std::array::from_fn(|i| {
            let width = self.profile.levels[i].texel * f64::from(self.profile.size);
            let block = width / 4.0;
            std::array::from_fn(|a| {
                ((input.camera[a] - input.state.travel()[a]) / block).floor() * block - width / 2.0
            })
        });
        let moved = std::array::from_fn::<_, 3, _>(|i| {
            !crate::weather::same_origin(self.pending_origins[i], self.origins[i])
        });
        // A changed placed map ages existing rows rather than refilling a level.
        // Only capture frames refill so read-only captures show current forms.
        let lease_changed = input.placed.is_some_and(|placed| placed.lease_changed);
        let placed_map_dirty = input.placed.is_some_and(|placed| placed.map_dirty);
        self.pending_placed_revision = self
            .placed_revision
            .saturating_add(u64::from(placed_map_dirty));
        let has_stale_placed = self.row_placed.iter().any(|rows| {
            !rows.is_empty()
                && rows
                    .iter()
                    .any(|&revision| revision < self.pending_placed_revision)
        });
        let capture_placed_refill = input.time.capture && (placed_map_dirty || has_stale_placed);
        self.runs = self.ground_needs_refresh
            || step != EffectStep::Keep
            || lease_changed
            || has_stale_placed
            || capture_placed_refill
            || jumped
            || (!input.time.capture
                && (input.placed.is_some() || input.local_volumes)
                && moved.contains(&true));
        if self.runs {
            let stamp = RowStamp {
                tick: input.time.tick,
                time: input.state.time(),
                parameters: input.state.parameters(),
                procedural_share: input.state.procedural_share(),
            };
            let previous = self.last_stamp.unwrap_or(stamp);
            let elapsed = (stamp.time - previous.time).max(0.0);
            // Keep the shadow windows current with the weather map during a
            // coverage or type ramp. Older optical-depth strips can expose
            // straight shadow edges as the deck goes from thin to opaque.
            let ramp_age = crate::weather::ramp_row_age(previous, stamp, elapsed);
            let change = crate::weather::control_change(previous, stamp);
            self.pending_blend = self.blend.next(change, elapsed);
            // What the field held then belongs to another place, hour or time.
            let elsewhere = sun_step > SUN_STEP || moved.contains(&true);
            if step == EffectStep::Reset || input.time.capture || elsewhere {
                self.pending_blend = Blend::DONE;
            }
            self.pending_stamp = Some(stamp);
            let size = self.profile.size;
            for (i, moved) in moved.into_iter().enumerate() {
                let rows = &mut self.pending_stamps[i];
                rows.clone_from(&self.stamps[i]);
                rows.resize(size as usize, stamp);
                let row_placed = &mut self.pending_row_placed[i];
                row_placed.clone_from(&self.row_placed[i]);
                row_placed.resize(size as usize, self.placed_revision);
                let stale = row_placed
                    .iter()
                    .filter(|&&revision| revision < self.pending_placed_revision)
                    .count();
                let capture_reset = input.time.capture && (placed_map_dirty || stale > 0);
                let reset =
                    step == EffectStep::Reset || lease_changed || jumped || moved || capture_reset;
                let age = self.profile.levels[i].maximum_age.min(ramp_age);
                let (start, count) = if reset {
                    write_oldest_sun_rows(
                        rows,
                        row_placed,
                        stamp,
                        self.pending_placed_revision,
                        size,
                    )
                } else if step == EffectStep::Keep {
                    if stale == 0 {
                        (0, 0)
                    } else {
                        let strip =
                            placed_strip_rows(input.time.tick_duration.as_secs_f64(), age, size);
                        let count =
                            strip.min(u32::try_from(stale).expect("at most the texture row count"));
                        write_oldest_sun_rows(
                            rows,
                            row_placed,
                            stamp,
                            self.pending_placed_revision,
                            count,
                        )
                    }
                } else if steady_high && input.deck <= 0.0 {
                    batch_sun_rows(rows, row_placed, stamp, self.pending_placed_revision, age)
                } else {
                    update_sun_rows(
                        rows,
                        row_placed,
                        stamp,
                        self.pending_placed_revision,
                        elapsed,
                        age,
                    )
                };
                self.ranges[i] = (start, count);
            }
        } else {
            self.ranges = [(0, 0); 3];
        }
        Ok(self.runs)
    }

    pub(crate) fn submitted(&mut self) {
        self.clock.submitted();
        if self.runs {
            self.origins = self.pending_origins;
            self.direction = self.pending_direction;
            std::mem::swap(&mut self.stamps, &mut self.pending_stamps);
            std::mem::swap(&mut self.row_placed, &mut self.pending_row_placed);
            self.placed_revision = self.pending_placed_revision;
            self.last_stamp = self.pending_stamp.take();
            self.blend = self.pending_blend;
            self.ground_needs_refresh = false;
        }
        self.runs = false;
    }

    pub(crate) fn runs(&self, index: usize) -> bool {
        if !self.runs {
            return false;
        }
        match index {
            0..=2 => self.ranges[index].1 > 0,
            3 => {
                self.ground_needs_refresh
                    || self.pending_blend.runs
                    || self.ranges.iter().any(|range| range.1 > 0)
            }
            4 => self.ground_needs_refresh || self.ranges[2].1 > 0,
            _ => false,
        }
    }

    pub(crate) fn ranges(&self) -> [(u32, u32); 3] {
        self.ranges
    }

    /// How much of the way to the new sum of depths the ground field goes in this frame.
    pub(crate) fn ground_share(&self) -> f32 {
        self.pending_blend.share
    }

    pub(crate) fn pending_origins(&self) -> [[f64; 2]; 3] {
        self.pending_origins
    }

    pub(crate) fn pending_direction(&self) -> [f32; 3] {
        self.pending_direction
    }

    pub(crate) fn active_origins(&self) -> [[f64; 2]; 3] {
        if self.runs {
            self.pending_origins
        } else {
            self.origins
        }
    }

    pub(crate) fn active_direction(&self) -> [f32; 3] {
        if self.runs {
            self.pending_direction
        } else {
            self.direction
        }
    }

    pub(crate) fn is_active(&self) -> bool {
        self.runs || self.clock.committed().is_some()
    }

    pub(crate) fn row_stamps(&self) -> &[Vec<RowStamp>; 3] {
        &self.stamps
    }
}

pub(crate) fn placed_strip_rows(tick_duration: f64, age: f64, size: u32) -> u32 {
    if size <= 1 {
        return size;
    }
    crate::weather::rows_to_update(tick_duration, age, size).clamp(1, size - 1)
}

fn update_sun_rows(
    rows: &mut [RowStamp],
    row_placed: &mut [u64],
    stamp: RowStamp,
    placed_revision: u64,
    elapsed: f64,
    maximum_age: f64,
) -> (u32, u32) {
    let size =
        u32::try_from(rows.len()).expect("row count is bounded by the admitted texture extent");
    let count = if elapsed >= maximum_age {
        size
    } else {
        crate::weather::rows_to_update(elapsed, maximum_age, size)
    };
    write_oldest_sun_rows(rows, row_placed, stamp, placed_revision, count)
}

pub(crate) fn batch_sun_rows(
    rows: &mut [RowStamp],
    row_placed: &mut [u64],
    stamp: RowStamp,
    placed_revision: u64,
    age: f64,
) -> (u32, u32) {
    let size = u32::try_from(rows.len()).expect("texture row count");
    let newest = rows.iter().map(|row| row.time).fold(0.0, f64::max);
    let elapsed = (stamp.time - newest).max(0.0);
    let due = rows
        .iter()
        .filter(|row| stamp.time - row.time >= age)
        .count();
    if due == 0 && elapsed + 1e-9 < age * 0.5 {
        return (0, 0);
    }
    // The usual rotating quota amortizes dispatches. A shorter age or an
    // irregular submission must also catch up every already due row.
    let due = u32::try_from(due).expect("at most the texture row count");
    let count = crate::weather::rows_to_update(elapsed, age, size).max(due);
    write_oldest_sun_rows(rows, row_placed, stamp, placed_revision, count)
}

fn write_oldest_sun_rows(
    rows: &mut [RowStamp],
    row_placed: &mut [u64],
    stamp: RowStamp,
    placed_revision: u64,
    count: u32,
) -> (u32, u32) {
    debug_assert_eq!(rows.len(), row_placed.len());
    let size =
        u32::try_from(rows.len()).expect("row count is bounded by the admitted texture extent");
    if count == 0 {
        return (0, 0);
    }
    if count >= size {
        rows.fill(stamp);
        row_placed.fill(placed_revision);
        return (0, size);
    }
    // A refresh wave can straddle the end of the wrapping texture. Start at
    // its circular boundary, ordering by (tick, placed_revision) so repeated
    // ticks advance across stale placed rows without rewriting the same strip.
    let key = |i: usize| (rows[i].tick, row_placed[i]);
    let oldest = (0..rows.len()).map(key).min().unwrap_or((0, 0));
    let first = (0..rows.len())
        .position(|i| key(i) == oldest && key((i + rows.len() - 1) % rows.len()) != oldest)
        .unwrap_or(0);
    let start = u32::try_from(first).expect("selected row belongs to the admitted extent");
    for i in 0..count {
        let index = ((start + i) % size) as usize;
        rows[index] = stamp;
        row_placed[index] = placed_revision;
    }
    (start, count)
}
