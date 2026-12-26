//! Optional pass-boundary GPU timestamp batches. Unsupported devices allocate
//! nothing and still encode the same rendering work. Readback is asynchronous;
//! the owning host polls its device/event loop and bounds outstanding batches.

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
};

use crate::{capabilities::DeviceCapabilities, pass_key::PassKey};

mod owners;
pub use owners::{
    ContributedPass, INTERFACE_SYSTEM, MAX_PASS_OWNERS, PassOwners, RENDERER_SYSTEM, SKY_SYSTEM,
    SPRITES_SYSTEM,
};
pub(crate) use owners::{ContributionOwners, FusedPassRole, ScenePassContext, TimedOwners};
mod query_sets;
pub use query_sets::create_timestamp_query_set;
#[cfg(all(
    feature = "creation-counters",
    any(target_os = "macos", target_os = "ios")
))]
pub use query_sets::{TimestampQueryRequestStage, with_timestamp_query_request_probe};

/// The timing bucket a pass declares. Every graph pass names one, and the frame
/// timing feed sums each bucket by it, never by a pass's name, so a renamed pass
/// keeps its bucket and a new pass cannot be left out of every bucket.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum TimingCategory {
    /// Near Sun shadow map and its caster-list build.
    ShadowNear,
    /// Far Sun shadow map, horizon heights and atmospheric shadow heights.
    ShadowFar,
    /// Local-light cluster build.
    Clusters,
    /// Opaque-phase work: forward, contribution compute, stars and camera culling.
    Forward,
    /// Transform history publication.
    History,
    /// Exposure resolve and the display tone stage.
    Tone,
    /// Atmospheric transmittance preparation.
    AtmosphereTransmittance,
    /// Multiple scattering and ground irradiance preparation.
    AtmosphereMultipleGround,
    /// Sky-view, DFG and reflection preparation.
    AtmosphereSky,
    /// Diffuse irradiance preparation.
    AtmosphereDiffuse,
    /// Aerial perspective preparation.
    AtmosphereAerial,
    /// Temporal inputs and temporal upscaling.
    Temporal,
    /// Contributed effect passes, before and after opaque.
    Effects,
    /// Every pass of a secondary scene view.
    SecondaryViews,
    /// The 2D sprite scene's draws and compute.
    Sprites,
    /// The surface consumer, reported apart from the scene sum.
    Surface,
    /// Copies, readbacks, native segments and acceleration builds, which the
    /// graph records without timestamp writes and reports as unmeasured, and
    /// the readback copy's own diagnostic brackets.
    Transfer,
}

impl TimingCategory {
    /// Every category, in profiler order.
    pub const ALL: [Self; 17] = [
        Self::ShadowNear,
        Self::ShadowFar,
        Self::Clusters,
        Self::Forward,
        Self::History,
        Self::Tone,
        Self::AtmosphereTransmittance,
        Self::AtmosphereMultipleGround,
        Self::AtmosphereSky,
        Self::AtmosphereDiffuse,
        Self::AtmosphereAerial,
        Self::Temporal,
        Self::Effects,
        Self::SecondaryViews,
        Self::Sprites,
        Self::Surface,
        Self::Transfer,
    ];

    /// Whether this bucket is an atmosphere preparation stage.
    #[must_use]
    pub const fn is_atmosphere(self) -> bool {
        matches!(
            self,
            Self::AtmosphereTransmittance
                | Self::AtmosphereMultipleGround
                | Self::AtmosphereSky
                | Self::AtmosphereDiffuse
                | Self::AtmosphereAerial
        )
    }
}

/// One pass duration, separate from CPU encode time or display latency.
#[derive(Clone, Debug, PartialEq)]
pub struct PassTiming {
    /// Caller-assigned diagnostic name in encoding order.
    pub name: Arc<str>,
    /// The bucket the pass declared.
    pub category: TimingCategory,
    /// GPU timestamp delta in nanoseconds; may be zero at backend precision.
    pub nanoseconds: f64,
}

/// Where one timed pass lies: its two counters as offsets from the first timed pass's begin, the
/// start of the timed span. `end - begin` is the pass's duration. A pass may begin before the span
/// starts or end after it ends; the offsets are given as measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassEndpoints {
    /// Nanoseconds from the start of the timed span to the pass's first counter.
    pub begin: f64,
    /// Nanoseconds from the start of the timed span to the pass's second counter.
    pub end: f64,
}

/// Completed scene timestamps with each pass's name and declared bucket. Missing
/// optional passes are absent; unsupported or faulted batches are `None` in
/// `FrameSample`. Buckets sum by declared category; no name or ordinal selects one.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneGpuTimings(Arc<TimingRecord>);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TimingRecord {
    frame: Option<TimingFrame>,
    passes: Vec<PassTiming>,
    /// Index-matched to `passes` when the record came from counters; empty otherwise.
    endpoints: Vec<PassEndpoints>,
    /// Index-matched to `passes` when the record came from counters; empty otherwise.
    owners: Vec<PassOwners>,
    unmeasured: Vec<Arc<str>>,
    not_run: Vec<Arc<str>>,
    cleared: Vec<Arc<str>>,
    effect_boundary: Option<f64>,
    timed_pass_span: Option<f64>,
    timed_pass_start: Option<f64>,
}

/// Named pass execution, preserving the difference between a skip and a zero timestamp delta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PassExecution {
    /// Executed and measured in nanoseconds.
    Timed(f64),
    /// Declared in this graph but skipped at runtime.
    NotRun,
    /// Executed without timestamp counters.
    Unmeasured,
    /// Ran as a clear with no rasterising work; it reserved no timestamp pair,
    /// and its cost lies inside the timed span.
    Cleared,
}

impl TimingRecord {
    pub(crate) fn with_capacity(passes: usize, graph_passes: usize) -> Self {
        Self {
            frame: None,
            passes: Vec::with_capacity(passes),
            endpoints: Vec::with_capacity(passes),
            owners: Vec::with_capacity(passes),
            unmeasured: Vec::with_capacity(graph_passes),
            not_run: Vec::with_capacity(graph_passes),
            cleared: Vec::with_capacity(graph_passes),
            effect_boundary: None,
            timed_pass_span: None,
            timed_pass_start: None,
        }
    }

    pub(crate) fn unmeasured(&mut self, names: impl Iterator<Item = Arc<str>>) {
        self.unmeasured.extend(names);
    }

    pub(crate) fn skippable_passes(&mut self, names: impl Iterator<Item = Arc<str>>) {
        for name in names {
            if !self.passes.iter().any(|pass| pass.name == name) {
                self.not_run.push(name);
            }
        }
    }

    pub(crate) fn set_effect_boundary(&mut self, value: Option<f64>) {
        self.effect_boundary = value;
    }

    fn get(&self, name: &str) -> Option<f64> {
        self.passes
            .iter()
            .find(|pass| pass.name.as_ref() == name)
            .map(|pass| pass.nanoseconds)
    }
}

/// Recorded timing fields for constructing a [`SceneGpuTimings`] without a GPU readback.
#[derive(Clone, Debug, Default)]
pub struct RecordedSceneTimings {
    /// Submission identity from the timing batch, if any.
    pub frame: Option<TimingFrame>,
    /// Executed timed passes in encoding order.
    pub passes: Vec<PassTiming>,
    /// Recorded pass endpoints, index-matched to `passes` (empty when absent).
    pub endpoints: Vec<PassEndpoints>,
    /// Participating system owners, index-matched to `passes` (empty when absent).
    pub owners: Vec<PassOwners>,
    /// Measured GPU span in nanoseconds, if a timed pass reached the output end.
    pub timed_pass_span: Option<f64>,
    /// Declared passes skipped in this frame.
    pub not_run: Vec<Arc<str>>,
    /// Declared passes that ran as clears without rasterising work.
    pub cleared: Vec<Arc<str>>,
    /// Declared passes recorded without timestamp queries.
    pub unmeasured: Vec<Arc<str>>,
}

impl SceneGpuTimings {
    /// Construct a completed timing record from explicit fields without opening a GPU device.
    #[must_use]
    pub fn from_recorded(recorded: RecordedSceneTimings) -> Self {
        Self(Arc::new(TimingRecord {
            frame: recorded.frame,
            passes: recorded.passes,
            endpoints: recorded.endpoints,
            owners: recorded.owners,
            unmeasured: recorded.unmeasured,
            not_run: recorded.not_run,
            cleared: recorded.cleared,
            effect_boundary: None,
            timed_pass_span: recorded.timed_pass_span,
            timed_pass_start: None,
        }))
    }

    pub(crate) fn new(passes: &[PassTiming]) -> Self {
        let mut record = TimingRecord::with_capacity(passes.len(), 0);
        record.passes.extend_from_slice(passes);
        Self(Arc::new(record))
    }

    pub(crate) fn detach(&mut self) {
        Arc::make_mut(&mut self.0);
    }

    /// Identity recorded by the timestamp batch when its frame was submitted.
    /// Standalone diagnostics that construct a sample from pass values have no identity.
    #[must_use]
    pub fn frame(&self) -> Option<TimingFrame> {
        self.0.frame
    }
    /// First timed pass begin to output consumer end, including intervening work.
    /// Queued writes before the first pass are outside the interval.
    #[must_use]
    pub fn timed_pass_span_nanoseconds(&self) -> Option<f64> {
        self.0.timed_pass_span
    }
    /// When the first timed pass began by the device's clock, in nanoseconds. A segment that the platform
    /// times for itself lies beside the passes by this.
    #[must_use]
    pub fn timed_pass_start_nanoseconds(&self) -> Option<f64> {
        self.0.timed_pass_start
    }
    /// Upper bracket from the preceding timed pass's end through the first late pass.
    /// Includes a requested refraction copy, the pass boundary and that render pass's work.
    /// This overlaps `passes()` and must never be added to the scene sum.
    #[must_use]
    pub fn effect_boundary_nanoseconds(&self) -> Option<f64> {
        self.0.effect_boundary
    }
    /// Execution of a named pass, absent only when it is outside this frame's graph.
    #[must_use]
    pub fn execution(&self, name: &str) -> Option<PassExecution> {
        if let Some(value) = self.get(name) {
            Some(PassExecution::Timed(value))
        } else if self.0.not_run.iter().any(|n| n.as_ref() == name) {
            Some(PassExecution::NotRun)
        } else if self.0.cleared.iter().any(|n| n.as_ref() == name) {
            Some(PassExecution::Cleared)
        } else if (name == RESOLVE_PASS && self.0.frame.is_some())
            || self.0.unmeasured.iter().any(|n| n.as_ref() == name)
        {
            Some(PassExecution::Unmeasured)
        } else {
            None
        }
    }
    /// Timed passes that ran as clears without rasterising work, in recording order.
    #[must_use]
    pub fn cleared_passes(&self) -> &[Arc<str>] {
        &self.0.cleared
    }
    /// Declared compute passes skipped in this frame, under their executor names.
    #[must_use]
    pub fn not_run_passes(&self) -> &[Arc<str>] {
        &self.0.not_run
    }

    /// Actual executed, timed graph passes (including the surface consumer).
    pub fn passes(&self) -> &[PassTiming] {
        &self.0.passes
    }

    /// Where each timed pass lies in the timed span, index-matched to [`Self::passes`], from the
    /// counters its duration was taken from. Empty for timings built from durations alone.
    #[must_use]
    pub fn pass_endpoints(&self) -> &[PassEndpoints] {
        &self.0.endpoints
    }

    /// The systems each timed pass recorded, index-matched to [`Self::passes`], from the pass's
    /// declaration and kept with its timing slot. Empty for timings built from durations alone.
    #[must_use]
    pub fn pass_owners(&self) -> &[PassOwners] {
        &self.0.owners
    }

    /// Declared passes this frame recorded without a timestamp pair, under their graph names.
    #[must_use]
    pub fn unmeasured_passes(&self) -> &[Arc<str>] {
        &self.0.unmeasured
    }

    /// A measured pass, or `None` when absent. Zero is a valid measured delta.
    pub fn get(&self, name: &str) -> Option<f64> {
        self.0.get(name)
    }

    /// Scene pass sum; surface is reported separately. Untimed commands are
    /// outside this sum, never inferred as zero.
    pub fn sum(&self) -> f64 {
        self.0
            .passes
            .iter()
            .filter(|p| p.category != TimingCategory::Surface)
            .map(|p| p.nanoseconds)
            .sum()
    }

    /// Every measured pass that declared `category`; zero when none executed.
    #[must_use]
    pub fn bucket(&self, category: TimingCategory) -> f64 {
        self.sum_where(|c| c == category)
    }

    fn sum_where(&self, predicate: impl Fn(TimingCategory) -> bool) -> f64 {
        self.0
            .passes
            .iter()
            .filter(|p| predicate(p.category))
            .map(|p| p.nanoseconds)
            .sum()
    }

    /// Near shadow map and its optional caster-list build.
    pub fn shadow_near(&self) -> f64 {
        self.bucket(TimingCategory::ShadowNear)
    }
    /// Far shadow map, horizon heights and atmospheric shadow heights.
    pub fn shadow_far(&self) -> f64 {
        self.bucket(TimingCategory::ShadowFar)
    }
    /// Local-light cluster build, zero when not executed.
    pub fn clusters(&self) -> f64 {
        self.bucket(TimingCategory::Clusters)
    }
    /// Opaque-phase work including contribution, stars and camera culling.
    pub fn forward(&self) -> f64 {
        self.bucket(TimingCategory::Forward)
    }
    /// Transform history publication, zero for an empty prefix.
    pub fn history(&self) -> f64 {
        self.bucket(TimingCategory::History)
    }
    /// Exposure resolve and SDR tone stage.
    pub fn tone(&self) -> f64 {
        self.bucket(TimingCategory::Tone)
    }
    /// All executed atmosphere preparation stages.
    pub fn atmosphere(&self) -> f64 {
        self.sum_where(TimingCategory::is_atmosphere)
    }
    /// Atmospheric transmittance preparation.
    pub fn transmittance(&self) -> f64 {
        self.bucket(TimingCategory::AtmosphereTransmittance)
    }
    /// Multiple scattering and ground irradiance preparation.
    pub fn multiple_ground(&self) -> f64 {
        self.bucket(TimingCategory::AtmosphereMultipleGround)
    }
    /// Sky-view and reflection preparation.
    pub fn sky(&self) -> f64 {
        self.bucket(TimingCategory::AtmosphereSky)
    }
    /// Diffuse irradiance preparation.
    pub fn diffuse(&self) -> f64 {
        self.bucket(TimingCategory::AtmosphereDiffuse)
    }
    /// Aerial perspective preparation.
    pub fn aerial(&self) -> f64 {
        self.bucket(TimingCategory::AtmosphereAerial)
    }
    /// Named values for serializers, without imposing a serialization dependency.
    /// Executed transfers and query resolution without counters have `None` values.
    pub fn values(&self) -> std::collections::BTreeMap<&str, Option<f64>> {
        self.0
            .passes
            .iter()
            .map(|p| (p.name.as_ref(), Some(p.nanoseconds)))
            .chain(self.0.unmeasured.iter().map(|n| (n.as_ref(), None)))
            .chain(self.0.frame.map(|_| (RESOLVE_PASS, None)))
            .collect()
    }
}

const RESOLVE_PASS: &str = "timestamp query resolve/readback";

/// Identity of a frame whose GPU pass timestamps were recorded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimingFrame {
    /// The renderer's device generation.
    pub device_generation: u64,
    /// The host's frame submission order.
    pub submission_order: u64,
}

/// Why a gathered GPU timestamp batch produced no timing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimingRefusal {
    /// A counter was zero.
    Zero,
    /// A counter was the backend error sentinel.
    Sentinel,
    /// A pass ended before it began.
    Inverted,
    /// A pair replays counters from an earlier batch.
    Repeated,
    /// The batch belonged to a device that was replaced.
    RetiredDevice,
    /// The frame encoder was abandoned before it was submitted.
    Discarded,
    /// Render completion or query readback failed.
    Readback,
    /// The recorded pass layout or frame identity did not agree with the frame.
    Layout,
    /// Consumers still hold every prepared timing record for this slot.
    ReportsHeld,
    /// The render completed while its slot's report storage still held an
    /// earlier report, so the optional report was not resolved.
    ReportCapacity,
}

impl TimingRefusal {
    pub(crate) const ALL: [Self; Self::ReportCapacity as usize + 1] = [
        Self::Zero,
        Self::Sentinel,
        Self::Inverted,
        Self::Repeated,
        Self::RetiredDevice,
        Self::Discarded,
        Self::Readback,
        Self::Layout,
        Self::ReportsHeld,
        Self::ReportCapacity,
    ];
}

/// Cumulative outcomes for GPU frame timing in one host.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TimingStats {
    /// Batches submitted or discarded after reserving timestamp queries.
    pub gathered: u64,
    /// Batches published to a completed frame sample.
    pub published: u64,
    /// Submitted batches still in render or readback.
    pub pending: usize,
    refused: [u64; TimingRefusal::ReportCapacity as usize + 1],
}

impl TimingStats {
    /// Number of batches refused for this reason.
    #[must_use]
    pub fn refused(&self, reason: TimingRefusal) -> u64 {
        self.refused[reason as usize]
    }

    /// Number of batches refused across all reasons.
    #[must_use]
    pub fn total_refused(&self) -> u64 {
        self.refused.iter().sum()
    }

    /// The reason counted since `before`, when exactly one refusal was added.
    pub(crate) fn refusal_since(&self, before: &Self) -> Option<TimingRefusal> {
        TimingRefusal::ALL
            .into_iter()
            .find(|reason| self.refused(*reason) > before.refused(*reason))
    }

    pub(crate) fn refuse(&mut self, reason: TimingRefusal) {
        self.refused[reason as usize] += 1;
    }
}

/// Cross-batch timestamp checks for one frame host. Counters are compared
/// exactly, never by order across batches: a browser's resolved timeline can
/// step backwards or forwards between command buffers, so a later batch may
/// legitimately read earlier counters than a batch already collected.
#[derive(Default)]
pub(crate) struct FrameCounters {
    /// Exact pairs of batches still in flight, with their submission.
    overlapping_pairs: HashMap<[u64; 2], u64>,
    pub(crate) pair: u32,
    /// Pass index and earlier submission of the first repeated pair, the
    /// batch's repeated pairs and its pairs. A replay of the batch's own query
    /// set names its own submission.
    pub(crate) last_repeat: Option<(u32, u64)>,
    pub(crate) repeats: u32,
    /// Earliest start and latest end of the last collected batch's accepted pairs.
    pub(crate) span: Option<[u64; 2]>,
}

impl FrameCounters {
    pub(crate) fn reset(&mut self) {
        self.overlapping_pairs.clear();
    }

    /// Keep the pairs of batches from `oldest_pending` on, and room for the
    /// pending batches' pairs.
    pub(crate) fn submit(&mut self, oldest_pending: Option<u64>, pending_capacity: usize) {
        if let Some(oldest) = oldest_pending {
            self.overlapping_pairs.retain(|_, order| *order >= oldest);
            // Reserve before publication, including the new batch's capacity.
            self.overlapping_pairs.reserve(pending_capacity);
        } else {
            self.overlapping_pairs.clear();
        }
    }

    /// Check one pair of submission `order`. `resolved` holds the counters the
    /// same query slots of this query set returned last time: a query the GPU
    /// did not write resolves to that value again.
    pub(crate) fn observe(
        &mut self,
        order: u64,
        start: u64,
        end: u64,
        resolved: &mut [u64; 2],
    ) -> Result<(), TimingError> {
        let index = self.pair;
        self.pair += 1;
        let previous = std::mem::replace(resolved, [start, end]);
        validate_pair(start, end, 0)?;
        let replayed =
            (previous[0] != 0 && previous[0] == start) || (previous[1] != 0 && previous[1] == end);
        let duplicate = self
            .overlapping_pairs
            .get(&[start, end])
            .copied()
            .filter(|previous| *previous != order);
        if replayed || duplicate.is_some() {
            self.repeats += 1;
            self.last_repeat
                .get_or_insert((index, duplicate.unwrap_or(order)));
            return Err(TimingError::InvalidTimestamp {
                reason: TimingRefusal::Repeated,
                start,
                end,
            });
        }
        self.overlapping_pairs.insert([start, end], order);
        self.span = Some(self.span.map_or([start, end], |[first, last]| {
            [first.min(start), last.max(end)]
        }));
        Ok(())
    }
}

/// Expected timing admission or lifecycle failures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimingError {
    /// Zero/overflowing query count or invalid timestamp period.
    InvalidCapacity,
    /// The enabled device has no timestamp counter set.
    TimestampQueriesUnavailable,
    /// Metal has no room for the requested timestamp query sets in this process.
    TimestampQuerySetsExhausted,
    /// All reserved pass pairs are used.
    Capacity,
    /// Pending readback cannot be overwritten or resolved twice.
    Busy,
    /// Mapping failed, e.g. on device loss. Recreate on the next generation.
    MapFailed,
    /// An old device callback/batch cannot publish into the current generation.
    StaleGeneration,
    /// Timestamp order or sentinel was invalid; never fabricate a duration.
    InvalidTimestamp {
        /// Reason the raw pair is unusable.
        reason: TimingRefusal,
        /// Raw beginning counter.
        start: u64,
        /// Raw ending counter.
        end: u64,
    },
}

impl std::fmt::Display for TimingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidCapacity => f.write_str("Timestamp query capacity or period is invalid"),
            Self::TimestampQueriesUnavailable => f.write_str("Timestamp queries are unavailable"),
            Self::TimestampQuerySetsExhausted => {
                f.write_str("Metal process ran out of timestamp query sets")
            }
            Self::Capacity => f.write_str("All timestamp query pairs are in use"),
            Self::Busy => f.write_str("A timestamp readback is already pending"),
            Self::MapFailed => f.write_str("Timestamp readback mapping failed"),
            Self::StaleGeneration => {
                f.write_str("Timestamp batch belongs to a retired device generation")
            }
            Self::InvalidTimestamp { reason, start, end } => {
                write!(
                    f,
                    "Invalid timestamp interval from {start} to {end}: {reason:?}"
                )
            }
        }
    }
}

impl std::error::Error for TimingError {}

struct Enabled {
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
    period: f64,
    capacity: u32,
    names: PassNames,
    frame: Option<TimingFrame>,
    collected: Collected,
    completion: Completion,
    phase: Phase,
    /// The pass whose counters invalidated the last collected batch.
    refused_pass: Option<Arc<str>>,
    /// Timed passes the recording batch ran without rasterising work, in
    /// recording order. They reserve no queries and owe no pair.
    cleared: PassNames,
    /// The cleared passes of the last collected batch.
    collected_cleared: PassNames,
}

impl Enabled {
    fn new(device: &wgpu::Device, capacity: u32, period: f64) -> Self {
        let size = u64::from(capacity) * 2 * u64::from(wgpu::QUERY_SIZE);
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("thrum timestamp resolve"),
            size,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("thrum timestamp readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            resolve,
            readback,
            period,
            capacity,
            names: PassNames::with_capacity(capacity as usize),
            frame: None,
            collected: Collected::with_capacity(capacity as usize),
            completion: Completion::new(),
            phase: Phase::Recording,
            refused_pass: None,
            cleared: PassNames::with_capacity(capacity as usize),
            collected_cleared: PassNames::with_capacity(capacity as usize),
        }
    }

    fn map_readback(&mut self, encoder: &mut wgpu::CommandEncoder, bytes: u64) {
        let mut ticket = self.completion.arm();
        self.phase = Phase::Mapping;
        encoder.map_buffer_on_submit(
            &self.readback,
            wgpu::MapMode::Read,
            0..bytes,
            move |result| ticket.complete(result.is_ok()),
        );
    }
}

enum Phase {
    Recording,
    Rendering,
    Mapping,
}

const WAITING: u8 = 0;
const READY: u8 = 1;
const FAILED: u8 = 2;

// One sequential producer at a time: render completion, then map completion.
// Each timing owner has its own mailbox, retained across batches.
struct Completion(Arc<AtomicU8>);

impl Completion {
    fn new() -> Self {
        Self(Arc::new(AtomicU8::new(WAITING)))
    }

    fn arm(&self) -> CompletionTicket {
        self.0.store(WAITING, Ordering::Release);
        CompletionTicket(Some(Arc::clone(&self.0)))
    }

    fn ready(&self) -> Result<bool, TimingError> {
        match self.0.load(Ordering::Acquire) {
            WAITING => Ok(false),
            READY => Ok(true),
            _ => Err(TimingError::MapFailed),
        }
    }
}

// A callback dropped without delivery reports the same failure as a disconnected
// channel. Taking its handle MUST precede the terminal store: the owner may
// immediately rearm while this disarmed ticket is still being destroyed.
struct CompletionTicket(Option<Arc<AtomicU8>>);

impl CompletionTicket {
    fn complete(&mut self, succeeded: bool) {
        let state = self.0.take().expect("completion is delivered once");
        state.store(if succeeded { READY } else { FAILED }, Ordering::Release);
    }
}

impl Drop for CompletionTicket {
    fn drop(&mut self) {
        if let Some(state) = &self.0 {
            state.store(FAILED, Ordering::Release);
        }
    }
}

// Keep the owned labels across batches. A static graph records the same pass
// names every frame, so only its first batch allocates label storage.
struct PassNames {
    slots: Vec<Arc<str>>,
    categories: Vec<TimingCategory>,
    /// The systems each pass's declaration names.
    owners: Vec<PassOwners>,
    /// Passes whose reserved pair is not read: they encoded no draw.
    voided: Vec<bool>,
    active: usize,
}
impl PassNames {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            slots: Vec::with_capacity(capacity),
            categories: Vec::with_capacity(capacity),
            owners: Vec::with_capacity(capacity),
            voided: Vec::with_capacity(capacity),
            active: 0,
        }
    }

    /// Mark the last pushed pass, which must be `name`, as encoding no draw.
    fn void_last(&mut self, name: &str) -> bool {
        let Some(index) = self.active.checked_sub(1) else {
            return false;
        };
        if self.slots[index].as_ref() != name {
            return false;
        }
        self.voided[index] = true;
        true
    }

    fn is_void(&self, index: usize) -> bool {
        self.voided[..self.active]
            .get(index)
            .copied()
            .unwrap_or(false)
    }

    fn push(
        &mut self,
        name: &str,
        category: TimingCategory,
        owners: &PassOwners,
        own: impl FnOnce() -> Arc<str>,
    ) {
        let index = self.active;
        if let Some(slot) = self.slots.get_mut(index) {
            if slot.as_ref() != name {
                *slot = own();
            }
            self.categories[index] = category;
            // A static graph hands the same shared set every frame: keep it without touching
            // its count. A pass name reused by other contributors takes the new set.
            if !self.owners[index].same_storage(owners) {
                self.owners[index] = owners.clone();
            }
            self.voided[index] = false;
        } else {
            self.slots.push(own());
            self.categories.push(category);
            self.owners.push(owners.clone());
            self.voided.push(false);
        }
        self.active += 1;
    }

    fn clear(&mut self) {
        self.active = 0;
    }

    fn is_empty(&self) -> bool {
        self.active == 0
    }

    fn len(&self) -> usize {
        self.active
    }

    fn names(&self) -> &[Arc<str>] {
        &self.slots[..self.active]
    }

    fn iter(&self) -> impl Iterator<Item = (&Arc<str>, TimingCategory)> {
        self.slots[..self.active]
            .iter()
            .zip(self.categories[..self.active].iter().copied())
    }

    fn owners(&self) -> &[PassOwners] {
        &self.owners[..self.active]
    }
}

/// A single bounded reusable timestamp batch; it may be reused after results
/// are collected. Disabled batches produce `None` rather than fake zero timings.
pub struct GpuTimings {
    generation: u64,
    query: Option<wgpu::QuerySet>,
    enabled: Option<Enabled>,
    last_counter: u64,
    /// The systems of the scene being recorded, by pass.
    owners: TimedOwners,
}
impl GpuTimings {
    /// The passes one batch can time; zero for a disabled batch.
    pub(crate) fn capacity(&self) -> u32 {
        self.enabled.as_ref().map_or(0, |enabled| enabled.capacity)
    }

    pub(crate) fn effect_boundary(&self, name: &str) -> Option<f64> {
        let enabled = self.enabled.as_ref()?;
        let collected = &enabled.collected;
        let (index, pass) = collected
            .results
            .iter()
            .enumerate()
            .find(|(_, pass)| pass.name.as_ref() == name)?;
        Some(collected.preceding_gaps[index]? + pass.nanoseconds)
    }

    pub(crate) fn ready_to_resolve(&self) -> bool {
        self.enabled.as_ref().is_some_and(|e| {
            matches!(e.phase, Phase::Rendering) && e.completion.ready() == Ok(true)
        })
    }

    /// Nanoseconds from the end of one pass to the start of the next in the
    /// last collected batch. Overlapping intervals produce a negative gap.
    pub fn gap_between(&self, before: &str, after: &str) -> Option<f64> {
        let enabled = self.enabled.as_ref()?;
        let collected = &enabled.collected;
        let index =
            collected.results.windows(2).position(|pair| {
                pair[0].name.as_ref() == before && pair[1].name.as_ref() == after
            })? + 1;
        collected.preceding_gaps[index]
    }

    /// Allocate bounded query/resolve/readback storage on the executor's device.
    /// Feature absent from the *enabled device* is a successful disabled path.
    ///
    /// # Errors
    ///
    /// Returns an error if the query count or timestamp period is invalid, or
    /// if the device cannot allocate its timestamp query set.
    pub fn new(
        capabilities: &DeviceCapabilities,
        queue: &wgpu::Queue,
        max_passes: u32,
    ) -> Result<Self, TimingError> {
        let [timings] = Self::for_slots(capabilities, queue, [max_passes])?;
        Ok(timings)
    }

    // Admit all slots together: a refused host leaves no query sets behind.
    pub(crate) fn for_slots<const N: usize>(
        capabilities: &DeviceCapabilities,
        queue: &wgpu::Queue,
        max_passes: [u32; N],
    ) -> Result<[Self; N], TimingError> {
        let generation = capabilities.generation();
        if !capabilities
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
        {
            return Ok(max_passes.map(|_| Self {
                generation,
                query: None,
                enabled: None,
                last_counter: 0,
                owners: TimedOwners::default(),
            }));
        }
        let period = f64::from(queue.get_timestamp_period());
        if !period.is_finite() || period <= 0.0 {
            return Err(TimingError::InvalidCapacity);
        }
        let counts = max_passes.map(|passes| passes.checked_mul(2).unwrap_or(0));
        let device = capabilities.device();
        let queries = query_sets::allocate(device, "thrum pass timestamps", counts)?;
        let mut capacities = max_passes.into_iter();
        Ok(queries.map(|query| Self {
            generation,
            query: Some(query),
            enabled: Some(Enabled::new(
                device,
                capacities.next().expect("one capacity per query set"),
                period,
            )),
            last_counter: 0,
            owners: TimedOwners::default(),
        }))
    }

    /// A spare readback for a native frame slot. It has no query set of its own.
    pub(crate) fn spare_readback(&self, device: &wgpu::Device) -> Self {
        Self {
            generation: self.generation,
            query: None,
            enabled: self
                .enabled
                .as_ref()
                .map(|batch| Enabled::new(device, batch.capacity, batch.period)),
            last_counter: 0,
            owners: TimedOwners::default(),
        }
    }

    /// Rotate only the readback resources after submitting the resolve. The
    /// next render reuses the same queries, ordered after the resolve on the queue.
    pub(crate) fn swap_readback(&mut self, spare: &mut Self) {
        std::mem::swap(&mut self.enabled, &mut spare.enabled);
    }

    pub(crate) fn recover_readback(&mut self, device: &wgpu::Device) {
        if let Some(batch) = &mut self.enabled {
            *batch = Enabled::new(device, batch.capacity, batch.period);
        }
    }

    fn check_generation(&self, generation: u64) -> Result<(), TimingError> {
        if self.generation != generation {
            return Err(TimingError::StaleGeneration);
        }
        Ok(())
    }
    /// Whether actual timestamp-query resources exist.
    pub fn is_enabled(&self) -> bool {
        self.enabled.is_some()
    }
    /// Check that a whole prepared pass group fits before encoding any pass.
    /// Disabled timestamp batches need no query capacity.
    pub(crate) fn check_passes(&self, generation: u64, additional: u32) -> Result<(), TimingError> {
        self.check_generation(generation)?;
        let Some(enabled) = &self.enabled else {
            return Ok(());
        };
        if !matches!(enabled.phase, Phase::Recording) {
            return Err(TimingError::Busy);
        }
        let additional = usize::try_from(additional).map_err(|_| TimingError::Capacity)?;
        let needed = enabled
            .names
            .len()
            .checked_add(additional)
            .ok_or(TimingError::Capacity)?;
        if needed > usize::try_from(enabled.capacity).map_err(|_| TimingError::Capacity)? {
            return Err(TimingError::Capacity);
        }
        Ok(())
    }
    /// Reserve the next pair and attach its writes to exactly one encoded pass.
    /// Caller must end that pass before resolving this batch.
    ///
    /// # Errors
    ///
    /// Returns an error for a stale generation, busy batch or full capacity.
    pub fn pass_writes(
        &mut self,
        generation: u64,
        name: impl AsRef<str>,
        category: TimingCategory,
    ) -> Result<Option<wgpu::RenderPassTimestampWrites<'_>>, TimingError> {
        Ok(self
            .reserve_pass(generation, name.as_ref(), category, None, None, || {
                Arc::from(name.as_ref())
            })?
            .map(|(query_set, index)| wgpu::RenderPassTimestampWrites {
                query_set,
                beginning_of_pass_write_index: Some(index * 2),
                end_of_pass_write_index: Some(index * 2 + 1),
            }))
    }

    /// Reserve automatic timing writes for one compute pass.
    /// # Errors
    /// Returns an error for a stale generation, busy batch or full capacity.
    pub fn compute_writes(
        &mut self,
        generation: u64,
        name: impl AsRef<str>,
        category: TimingCategory,
    ) -> Result<Option<wgpu::ComputePassTimestampWrites<'_>>, TimingError> {
        Ok(self
            .reserve_pass(generation, name.as_ref(), category, None, None, || {
                Arc::from(name.as_ref())
            })?
            .map(|(query_set, index)| wgpu::ComputePassTimestampWrites {
                query_set,
                beginning_of_pass_write_index: Some(index * 2),
                end_of_pass_write_index: Some(index * 2 + 1),
            }))
    }

    /// Resolve the passes reserved from here on against the systems of the scene being recorded.
    /// A disabled batch keeps nothing.
    pub(crate) fn time_scene(
        &mut self,
        contribution: &ContributionOwners,
        scene: ScenePassContext,
    ) {
        if self.enabled.is_some() {
            self.owners.time_scene(contribution, scene);
        }
    }

    /// Reserve the next pair for a compiled pass. `recorded` names the systems that record it this
    /// frame, where the recorder knows them; otherwise its key and the scene do.
    pub(crate) fn reserve_compiled_pass(
        &mut self,
        generation: u64,
        name: &Arc<str>,
        category: TimingCategory,
        key: Option<PassKey>,
        recorded: Option<&PassOwners>,
    ) -> Result<Option<(&wgpu::QuerySet, u32)>, TimingError> {
        self.reserve_pass(generation, name, category, key, recorded, || {
            Arc::clone(name)
        })
    }

    /// Reserve the next pair for `name`. A pass with neither `key` nor `recorded` owners has
    /// unknown systems.
    fn reserve_pass(
        &mut self,
        generation: u64,
        name: &str,
        category: TimingCategory,
        key: Option<PassKey>,
        recorded: Option<&PassOwners>,
        own: impl FnOnce() -> Arc<str>,
    ) -> Result<Option<(&wgpu::QuerySet, u32)>, TimingError> {
        self.check_generation(generation)?;
        let Some(enabled) = &mut self.enabled else {
            return Ok(None);
        };
        if !matches!(enabled.phase, Phase::Recording) {
            return Err(TimingError::Busy);
        }
        let index = u32::try_from(enabled.names.len()).map_err(|_| TimingError::Capacity)?;
        if index >= enabled.capacity {
            return Err(TimingError::Capacity);
        }
        let query = self.query.as_ref().ok_or(TimingError::Busy)?;
        let owners = match recorded {
            Some(owners) => owners,
            None => self.owners.of(key),
        };
        enabled.names.push(name, category, owners, own);
        Ok(Some((query, index)))
    }
    /// Record that a timed pass ran without rasterising work and reserved no
    /// queries: a clear-only render pass writes no trustworthy timestamp pair
    /// on tile-based GPUs, so the batch owes no pair for it. Validation accepts
    /// it only in place of the pass the frame's layout expects there.
    ///
    /// # Errors
    ///
    /// Returns an error for a stale generation, busy batch or full capacity.
    pub(crate) fn record_cleared_pass(
        &mut self,
        generation: u64,
        name: &Arc<str>,
        category: TimingCategory,
    ) -> Result<(), TimingError> {
        self.check_generation(generation)?;
        let Some(enabled) = &mut self.enabled else {
            return Ok(());
        };
        if !matches!(enabled.phase, Phase::Recording) {
            return Err(TimingError::Busy);
        }
        if enabled.cleared.len() >= enabled.capacity as usize {
            return Err(TimingError::Capacity);
        }
        enabled
            .cleared
            .push(name, category, self.owners.of(None), || Arc::clone(name));
        Ok(())
    }

    /// The pass `name` just recorded with a reserved pair encoded no draw. Its
    /// pair is never read, and the batch lists it as cleared in its place.
    pub(crate) fn void_last_pass(
        &mut self,
        generation: u64,
        name: &Arc<str>,
    ) -> Result<(), TimingError> {
        self.check_generation(generation)?;
        let Some(enabled) = &mut self.enabled else {
            return Ok(());
        };
        if !matches!(enabled.phase, Phase::Recording) || !enabled.names.void_last(name) {
            return Err(TimingError::Busy);
        }
        if enabled.cleared.len() >= enabled.capacity as usize {
            return Err(TimingError::Capacity);
        }
        let category = enabled.names.categories[enabled.names.len() - 1];
        enabled
            .cleared
            .push(name, category, self.owners.of(None), || Arc::clone(name));
        Ok(())
    }

    /// The results and cleared passes of the last collected batch.
    pub(crate) fn collected(&self) -> Option<(&[PassTiming], &[Arc<str>])> {
        self.enabled.as_ref().map(|enabled| {
            (
                &enabled.collected.results[..],
                enabled.collected_cleared.names(),
            )
        })
    }

    /// Release pass reservations after dropping their unsubmitted encoder.
    /// Call before `finish_render`; submitted work must complete and be collected
    /// normally. Stored labels are retained for allocation-free reuse when the
    /// next batch records the same pass names.
    ///
    /// # Errors
    ///
    /// Returns an error for a stale generation or pending render/readback batch,
    /// leaving its reservations unchanged.
    pub fn discard_unsubmitted(&mut self, generation: u64) -> Result<(), TimingError> {
        self.discard_recorded(generation).map(|_| ())
    }

    pub(crate) fn discard_recorded(&mut self, generation: u64) -> Result<bool, TimingError> {
        self.check_generation(generation)?;
        let Some(enabled) = &mut self.enabled else {
            return Ok(false);
        };
        if !matches!(enabled.phase, Phase::Recording) {
            return Err(TimingError::Busy);
        }
        let recorded = !enabled.names.is_empty() || !enabled.cleared.is_empty();
        enabled.names.clear();
        enabled.cleared.clear();
        Ok(recorded)
    }
    /// Finish recording timestamps on the render command buffer. The executor
    /// submits normally; completion notification is only a nonblocking message.
    /// This certifies counter readiness, never temporal-history acceptance.
    ///
    /// # Errors
    ///
    /// Returns an error for a stale generation or unresolved prior batch.
    pub fn finish_render(
        &mut self,
        generation: u64,
        encoder: &wgpu::CommandEncoder,
    ) -> Result<(), TimingError> {
        self.check_generation(generation)?;
        let Some(enabled) = &mut self.enabled else {
            return Ok(());
        };
        if !matches!(enabled.phase, Phase::Recording) {
            return Err(TimingError::Busy);
        }
        if enabled.names.is_empty() {
            enabled.cleared.clear();
            return Ok(());
        }
        let mut ticket = enabled.completion.arm();
        enabled.phase = Phase::Rendering;
        encoder.on_submitted_work_done(move || {
            ticket.complete(true);
        });
        Ok(())
    }
    pub(crate) fn finish_frame(
        &mut self,
        frame: TimingFrame,
        encoder: &wgpu::CommandEncoder,
    ) -> Result<bool, TimingError> {
        self.finish_render(frame.device_generation, encoder)?;
        if let Some(enabled) = &mut self.enabled
            && matches!(enabled.phase, Phase::Rendering)
        {
            enabled.frame = Some(frame);
            return Ok(true);
        }
        Ok(false)
    }

    /// Drop a rendered batch without resolving it, once its render callback
    /// has run, so the query set can be reused. `Ok(false)` while the render is
    /// still pending: the callback would otherwise mark a later batch ready.
    ///
    /// # Errors
    ///
    /// Returns an error for a stale generation or a failed completion.
    pub(crate) fn abandon_rendered(&mut self, generation: u64) -> Result<bool, TimingError> {
        self.check_generation(generation)?;
        let Some(enabled) = &mut self.enabled else {
            return Ok(true);
        };
        if !matches!(enabled.phase, Phase::Rendering) {
            return Err(TimingError::Busy);
        }
        let ready = enabled.completion.ready();
        if matches!(ready, Ok(false)) {
            return Ok(false);
        }
        enabled.phase = Phase::Recording;
        enabled.names.clear();
        enabled.cleared.clear();
        enabled.frame = None;
        ready.map(|_| true)
    }

    pub(crate) fn pending_frame(&self) -> Option<TimingFrame> {
        self.enabled.as_ref()?.frame
    }

    pub(crate) fn clear_frame(&mut self) {
        if let Some(enabled) = &mut self.enabled {
            enabled.frame = None;
        }
    }

    /// Encode resolve/copy in a *later* host-owned command buffer, only after
    /// the render completion callback. Returns false without encoding or waiting
    /// while completion is pending (or timing is disabled). This avoids the
    /// documented Metal stale-counter fault from same-submission resolution.
    /// Mapping is deferred until the host submits this resolve command buffer.
    ///
    /// # Errors
    ///
    /// Returns an error for a stale generation, busy batch or failed completion.
    pub fn resolve_if_ready(
        &mut self,
        generation: u64,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<bool, TimingError> {
        self.check_generation(generation)?;
        let Some(enabled) = &mut self.enabled else {
            return Ok(false);
        };
        if matches!(enabled.phase, Phase::Mapping) {
            return Err(TimingError::Busy);
        }
        if enabled.names.is_empty() {
            return Ok(false);
        }
        let Phase::Rendering = enabled.phase else {
            return Err(TimingError::Busy);
        };
        match enabled.completion.ready() {
            Ok(false) => return Ok(false),
            Err(error) => {
                enabled.phase = Phase::Recording;
                enabled.names.clear();
                enabled.cleared.clear();
                return Err(error);
            }
            Ok(true) => {}
        }
        enabled.phase = Phase::Recording;
        std::mem::swap(&mut enabled.cleared, &mut enabled.collected_cleared);
        enabled.cleared.clear();
        let count = u32::try_from(enabled.names.len())
            .ok()
            .and_then(|n| n.checked_mul(2))
            .ok_or(TimingError::InvalidCapacity)?;
        let bytes = u64::from(count) * u64::from(wgpu::QUERY_SIZE);
        let query = self.query.as_ref().ok_or(TimingError::Busy)?;
        encoder.resolve_query_set(query, 0..count, &enabled.resolve, 0);
        encoder.copy_buffer_to_buffer(&enabled.resolve, 0, &enabled.readback, 0, bytes);
        enabled.map_readback(encoder, bytes);
        Ok(true)
    }
    /// Nonblocking collection. `None` means unsupported, no batch, or not ready;
    /// use `is_enabled` to distinguish unsupported. The host polls its device.
    /// Results borrow reusable storage until the next mutable timing operation.
    /// The current generation is checked before old callbacks can publish data.
    ///
    /// # Errors
    ///
    /// Returns an error for a stale generation, readback fault or invalid timestamp.
    ///
    /// # Panics
    ///
    /// Panics only if the bounded query buffer no longer contains the recorded
    /// 64-bit timestamp pairs, which would violate the internal buffer invariant.
    pub fn try_collect(&mut self, generation: u64) -> Result<Option<&[PassTiming]>, TimingError> {
        self.check_generation(generation)?;
        let Some(enabled) = &mut self.enabled else {
            return Ok(None);
        };
        let floor = self.last_counter;
        Self::collect(enabled, |_, start, end| {
            validate_pair(start, end, floor)?;
            self.last_counter = self.last_counter.max(end);
            Ok(())
        })
    }

    /// Collect a frame host's batch. `resolved` is the counters the query set
    /// that recorded this batch returned last time, one entry per pair; it is
    /// updated with this batch's counters.
    pub(crate) fn collect_in_submission_order(
        &mut self,
        generation: u64,
        counters: &mut FrameCounters,
        resolved: &mut [[u64; 2]],
        order: u64,
    ) -> Result<Option<&[PassTiming]>, TimingError> {
        self.check_generation(generation)?;
        let Some(enabled) = &mut self.enabled else {
            return Ok(None);
        };
        counters.pair = 0;
        counters.repeats = 0;
        counters.span = None;
        let mut unrecorded = [0; 2];
        Self::collect(enabled, |index, start, end| {
            counters.pair = u32::try_from(index).unwrap_or(u32::MAX);
            let slot = resolved.get_mut(index).unwrap_or(&mut unrecorded);
            counters.observe(order, start, end, slot)
        })
    }

    fn collect(
        enabled: &mut Enabled,
        observe: impl FnMut(usize, u64, u64) -> Result<(), TimingError>,
    ) -> Result<Option<&[PassTiming]>, TimingError> {
        let Phase::Mapping = enabled.phase else {
            return Ok(None);
        };
        match enabled.completion.ready() {
            Ok(false) => return Ok(None),
            Err(error) => {
                enabled.phase = Phase::Recording;
                enabled.names.clear();
                return Err(error);
            }
            Ok(true) => {}
        }
        enabled.phase = Phase::Recording;
        let bytes = u64::try_from(enabled.names.len())
            .ok()
            .and_then(|n| n.checked_mul(2 * u64::from(wgpu::QUERY_SIZE)))
            .ok_or(TimingError::InvalidCapacity)?;
        let Ok(values) = enabled.readback.slice(0..bytes).get_mapped_range() else {
            enabled.names.clear();
            return Err(TimingError::MapFailed);
        };
        let read = enabled
            .collected
            .read(&enabled.names, &values, enabled.period, observe);
        drop(values);
        enabled.readback.unmap();
        enabled.refused_pass = read.as_ref().err().map(|(_, name)| Arc::clone(name));
        enabled.names.clear();
        read.map_err(|(error, _)| error)?;
        Ok(Some(&enabled.collected.results))
    }

    /// The pass whose counters invalidated the last collected batch.
    pub(crate) fn take_refused_pass(&mut self) -> Option<Arc<str>> {
        self.enabled.as_mut()?.refused_pass.take()
    }

    pub(crate) fn move_frame_results(&mut self, record: &mut TimingRecord) {
        let enabled = self.enabled.as_mut().expect("collected a timed frame");
        record.frame = enabled.frame.take();
        enabled
            .collected
            .move_into(record, enabled.collected_cleared.names());
    }
}

/// One collected batch's per-pass results, retained across batches so a static graph reuses
/// their storage. It holds no device object, so the timing feed is tested without one.
pub(crate) struct Collected {
    results: Vec<PassTiming>,
    endpoints: Vec<PassEndpoints>,
    owners: Vec<PassOwners>,
    preceding_gaps: Vec<Option<f64>>,
    timed_pass_span: Option<f64>,
    timed_pass_start: Option<f64>,
}

impl Collected {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            results: Vec::with_capacity(capacity),
            endpoints: Vec::with_capacity(capacity),
            owners: Vec::with_capacity(capacity),
            preceding_gaps: Vec::with_capacity(capacity),
            timed_pass_span: None,
            timed_pass_start: None,
        }
    }

    fn clear(&mut self) {
        self.results.clear();
        self.endpoints.clear();
        self.owners.clear();
        self.preceding_gaps.clear();
        self.timed_pass_span = None;
        self.timed_pass_start = None;
    }

    /// Read one batch's counters, two little-endian `u64` per reserved pair in reservation
    /// order. Each timed pass keeps its name, bucket and the owners its slot was reserved with.
    /// On a refusal nothing is kept, and the refused pass's name is returned with the error.
    fn read(
        &mut self,
        names: &PassNames,
        values: &[u8],
        period: f64,
        mut observe: impl FnMut(usize, u64, u64) -> Result<(), TimingError>,
    ) -> Result<(), (TimingError, Arc<str>)> {
        self.clear();
        let mut first_start = None;
        let mut previous_end = None;
        // Even if one pair invalidates the report, observe the other pairs so
        // a later submission cannot replay them.
        let mut refused: Option<(TimingError, usize)> = None;
        let owners = names.owners();
        for (index, (name, category)) in names.iter().enumerate() {
            if names.is_void(index) {
                continue;
            }
            let base = index * 16;
            let start =
                u64::from_le_bytes(values[base..base + 8].try_into().expect("query scalar"));
            let end = u64::from_le_bytes(
                values[base + 8..base + 16]
                    .try_into()
                    .expect("query scalar"),
            );
            if let Err(error) = observe(index, start, end) {
                refused.get_or_insert((error, index));
                continue;
            }
            if refused.is_some() {
                continue;
            }
            first_start.get_or_insert(start);
            self.timed_pass_start = first_start.map(|ticks| ticks as f64 * period);
            if category == TimingCategory::Surface {
                self.timed_pass_span = first_start
                    .and_then(|first| end.checked_sub(first))
                    .map(|ticks| ticks as f64 * period);
            }
            self.preceding_gaps.push(previous_end.map(|previous| {
                let ticks = if start >= previous {
                    (start - previous) as f64
                } else {
                    -((previous - start) as f64)
                };
                ticks * period
            }));
            previous_end = Some(end);
            let first = first_start.unwrap_or(start);
            let offset = |ticks: u64| {
                let ticks = if ticks >= first {
                    (ticks - first) as f64
                } else {
                    -((first - ticks) as f64)
                };
                ticks * period
            };
            self.endpoints.push(PassEndpoints {
                begin: offset(start),
                end: offset(end),
            });
            self.owners.push(owners[index].clone());
            self.results.push(PassTiming {
                name: Arc::clone(name),
                category,
                nanoseconds: (end - start) as f64 * period,
            });
        }
        if let Some((error, index)) = refused {
            self.clear();
            return Err((error, Arc::clone(&names.names()[index])));
        }
        Ok(())
    }

    /// Hand this batch's results to a published record, taking the record's old storage back
    /// for the next batch.
    fn move_into(&mut self, record: &mut TimingRecord, cleared: &[Arc<str>]) {
        record.unmeasured.clear();
        record.not_run.clear();
        record.cleared.clear();
        record.cleared.extend(cleared.iter().cloned());
        record.effect_boundary = None;
        record.timed_pass_span = self.timed_pass_span;
        record.timed_pass_start = self.timed_pass_start;
        std::mem::swap(&mut self.results, &mut record.passes);
        std::mem::swap(&mut self.endpoints, &mut record.endpoints);
        std::mem::swap(&mut self.owners, &mut record.owners);
        self.results.clear();
        self.endpoints.clear();
        self.owners.clear();
    }
}

/// Own reusable records independently of the frame samples that borrow them.
/// A retained sample keeps its record immutable until its last clone is dropped.
pub(crate) struct TimingRecords(Vec<Arc<TimingRecord>>);

impl TimingRecords {
    pub(crate) fn new(count: usize, passes: usize, graph_passes: usize) -> Self {
        Self(
            (0..count)
                .map(|_| Arc::new(TimingRecord::with_capacity(passes, graph_passes)))
                .collect(),
        )
    }

    pub(crate) fn publish(
        &mut self,
        populate: impl FnOnce(&mut TimingRecord),
    ) -> Option<SceneGpuTimings> {
        let entry = self
            .0
            .iter_mut()
            .find(|entry| Arc::strong_count(entry) == 1)?;
        let record = Arc::get_mut(entry).expect("only the pool owns this record");
        populate(record);
        Some(SceneGpuTimings(Arc::clone(entry)))
    }
}

pub(crate) fn validate_pair(start: u64, end: u64, last_counter: u64) -> Result<(), TimingError> {
    let reason = if start == 0 || end == 0 {
        TimingRefusal::Zero
    } else if start == u64::MAX || end == u64::MAX {
        TimingRefusal::Sentinel
    } else if start > end {
        TimingRefusal::Inverted
    } else if last_counter != 0 && (start < last_counter || end <= last_counter) {
        TimingRefusal::Repeated
    } else {
        return Ok(());
    };
    Err(TimingError::InvalidTimestamp { reason, start, end })
}

#[cfg(any(test, feature = "test-support"))]
pub(crate) mod held_mapping;

#[cfg(test)]
pub(crate) mod tests;
