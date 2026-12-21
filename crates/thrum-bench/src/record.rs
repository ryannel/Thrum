//! Benchmark record schema, validation and stage-partition arithmetic.
//!
//! No figure in this crate is a target, budget or pass mark. Records capture measured
//! baselines and distributions under recorded machine load, rejecting incomplete or
//! unconfirmed attempts into a separate failed-attempts list.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{error::BenchError, report::GroupKey};

/// Current on-disk schema version for [`BenchmarkRecord`].
pub const SCHEMA_VERSION: u32 = 1;

/// Whether a timed edit-loop observation started from an empty cache or a warm session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunWarmth {
    /// Fresh scratch project with an empty Cargo target directory.
    Cold,
    /// Warm running session with a prepared project and cache.
    Warm,
}

/// Which surface was changed in an edit-loop observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditKind {
    /// Cold start from template creation with no post-start file edit.
    None,
    /// A `.ron` gameplay-tuning content record read by a rule.
    Parameter,
    /// A `.ron` surface-look content record read by a frame function.
    Material,
    /// Simulation rule code in `src/rules.rs`.
    Rule,
    /// A `.wgsl` sprite shader hook under `assets/`.
    Shader,
    /// A sprite-sheet `.png` asset under `assets/`.
    Asset,
}

/// The five surrounding-loop actions timed separately from cold and warm edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopAction {
    /// Running a multi-frame turn from a marked tick and rewinding.
    Experiment,
    /// Pairing a candidate turn against a pinned baseline.
    Comparison,
    /// Saving a faulty edit through receiving a structured diagnostic naming cause and location.
    Diagnosis,
    /// Saving a valid replacement after diagnosis through its verified changed submission.
    Recovery,
    /// Producing a verified playable export on the target.
    Presentation,
}

/// The six named stages between a file save and the first changed submitted frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageName {
    /// Writing and closing the edited file on disk.
    Save,
    /// File watcher detecting the save on disk.
    SeenByWatcher,
    /// Checking and compiling changed Rust code (single wall-clock envelope when concurrent).
    Compile,
    /// Cooking changed assets and updating the catalog/store.
    Cook,
    /// Publishing or handing off the promoted build, content, shader or assets to the live host.
    Publish,
    /// Submitting the first frame that reflects the promoted change.
    FirstChangedSubmission,
}

impl StageName {
    /// Every edit-loop stage in canonical order.
    pub const ALL: [Self; 6] = [
        Self::Save,
        Self::SeenByWatcher,
        Self::Compile,
        Self::Cook,
        Self::Publish,
        Self::FirstChangedSubmission,
    ];
}

/// A measured or explicitly unstamped stage span.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum StageSpan {
    /// Measured wall-clock span in milliseconds, optionally anchored to `[start_ms, end_ms]`
    /// relative to the row's outer start stamp.
    Measured {
        /// Span duration in milliseconds.
        duration_ms: f64,
        /// Optional offset from the row's outer start stamp.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start_ms: Option<f64>,
        /// Optional offset from the row's outer start stamp.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end_ms: Option<f64>,
    },
    /// Intermediate stage that the public tool or engine did not stamp on this path.
    /// Never represented as zero.
    NotMeasured {
        /// Non-empty explanation of why this stage has no stamp on this path.
        reason: String,
    },
}

impl StageSpan {
    /// Construct a duration-only measured span.
    pub fn measured(duration_ms: f64) -> Self {
        Self::Measured {
            duration_ms,
            start_ms: None,
            end_ms: None,
        }
    }

    /// Construct an interval-anchored measured span relative to the row start.
    pub fn measured_interval(start_ms: f64, end_ms: f64) -> Self {
        Self::Measured {
            duration_ms: end_ms - start_ms,
            start_ms: Some(start_ms),
            end_ms: Some(end_ms),
        }
    }

    /// Construct a `not_measured` stage span with a required reason.
    pub fn not_measured(reason: impl Into<String>) -> Self {
        Self::NotMeasured {
            reason: reason.into(),
        }
    }

    /// Return the measured duration in milliseconds if stamped, or `None` if `not_measured`.
    pub fn measured_ms(&self) -> Option<f64> {
        match self {
            Self::Measured { duration_ms, .. } => Some(*duration_ms),
            Self::NotMeasured { .. } => None,
        }
    }
}

/// Raw promotion timing stamps reported by `thrum mcp` `reload` (`step_ms`).
#[expect(
    clippy::struct_field_names,
    reason = "explicit millisecond unit suffix in serialized benchmark schema"
)]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReloadStamps {
    /// Asset cook duration reported in `step_ms.cook_ms`.
    pub cook_ms: f64,
    /// Isolated rules check duration reported in `step_ms.check_ms`.
    pub check_ms: f64,
    /// Compilation duration reported in `step_ms.compile_ms`.
    pub compile_ms: f64,
    /// Host handoff / publish duration reported in `step_ms.handoff_ms`.
    pub handoff_ms: f64,
    /// Total promotion duration reported in `step_ms.total_ms`.
    pub step_total_ms: f64,
}

impl ReloadStamps {
    /// Single wall-clock envelope for concurrent `check_ms` and `compile_ms`,
    /// bounded by `step_total_ms - cook_ms - handoff_ms` so concurrent work is not double-counted.
    pub fn compile_envelope_ms(self) -> f64 {
        let budget = (self.step_total_ms - self.cook_ms - self.handoff_ms).max(0.0);
        self.check_ms.max(self.compile_ms).min(budget)
    }
}

/// All six named stage spans for a cold or warm edit-loop row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EditStages {
    /// File write and close on disk.
    pub save: StageSpan,
    /// Filesystem watcher noticing the saved file.
    pub seen_by_watcher: StageSpan,
    /// Rules check and Rust compilation (single wall-clock envelope when concurrent).
    pub compile: StageSpan,
    /// Asset cooking and store update.
    pub cook: StageSpan,
    /// Publishing or handing off the promoted change to the live host.
    pub publish: StageSpan,
    /// First submitted frame that reflects the promoted change.
    pub first_changed_submission: StageSpan,
}

impl EditStages {
    /// Build stage spans for a warm edit from `thrum mcp` `reload`'s `step_ms` stamps,
    /// leaving unstamped intermediate stages explicitly `not_measured` with reasons.
    pub fn from_reload_stamps(
        stamps: ReloadStamps,
        save_reason: impl Into<String>,
        watcher_reason: impl Into<String>,
        submission_reason: impl Into<String>,
    ) -> Self {
        Self {
            save: StageSpan::not_measured(save_reason),
            seen_by_watcher: StageSpan::not_measured(watcher_reason),
            compile: StageSpan::measured(stamps.compile_envelope_ms()),
            cook: StageSpan::measured(stamps.cook_ms),
            publish: StageSpan::measured(stamps.handoff_ms),
            first_changed_submission: StageSpan::not_measured(submission_reason),
        }
    }

    /// Build stage spans for a cold start where `thrum new` through `thrum mcp` `start`
    /// does not emit per-stage inner stamps.
    pub fn cold_unmeasured(reason: impl Into<String>) -> Self {
        let reason = reason.into();
        Self {
            save: StageSpan::not_measured(reason.clone()),
            seen_by_watcher: StageSpan::not_measured(reason.clone()),
            compile: StageSpan::not_measured(reason.clone()),
            cook: StageSpan::not_measured(reason.clone()),
            publish: StageSpan::not_measured(reason.clone()),
            first_changed_submission: StageSpan::not_measured(reason),
        }
    }

    /// Look up one stage span by [`StageName`].
    pub fn get(&self, stage: StageName) -> &StageSpan {
        match stage {
            StageName::Save => &self.save,
            StageName::SeenByWatcher => &self.seen_by_watcher,
            StageName::Compile => &self.compile,
            StageName::Cook => &self.cook,
            StageName::Publish => &self.publish,
            StageName::FirstChangedSubmission => &self.first_changed_submission,
        }
    }
}

/// Non-overlapping partition of `total_ms` into covered measured stage time and `remainder_ms`.
#[expect(
    clippy::struct_field_names,
    reason = "explicit millisecond unit suffix in serialized benchmark schema"
)]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StagePartition {
    /// Deduplicated wall-clock time covered by measured stage spans (`<= total_ms`).
    pub measured_covered_ms: f64,
    /// Overlapping wall-clock time collapsed so concurrent spans are not double-counted.
    pub overlap_ms: f64,
    /// Named remainder accounting for unstamped stages, gaps and outer overhead.
    pub remainder_ms: f64,
}

/// Validate all six stage spans and partition `total_ms` without double-counting overlap.
///
/// # Errors
/// Returns [`BenchError::InvalidStageSpan`] if `total_ms` is non-positive, an unstamped stage
/// omits a non-empty reason, an interval is malformed or measured spans exceed `total_ms`.
pub fn partition_stages(total_ms: f64, stages: &EditStages) -> Result<StagePartition, BenchError> {
    if !total_ms.is_finite() || total_ms <= 0.0 {
        return Err(BenchError::InvalidStageSpan(
            "outer total_ms must be finite and positive".to_owned(),
        ));
    }

    let mut intervals: Vec<(f64, f64)> = Vec::new();
    let mut raw_interval_sum = 0.0_f64;
    let mut duration_only_sum = 0.0_f64;

    for stage in StageName::ALL {
        match stages.get(stage) {
            StageSpan::NotMeasured { reason } => {
                if reason.trim().is_empty() {
                    return Err(BenchError::InvalidStageSpan(format!(
                        "stage {stage:?} is not_measured without a non-empty reason"
                    )));
                }
            }
            StageSpan::Measured {
                duration_ms,
                start_ms,
                end_ms,
            } => {
                if !duration_ms.is_finite() || *duration_ms < 0.0 {
                    return Err(BenchError::InvalidStageSpan(format!(
                        "stage {stage:?} has non-finite or negative duration_ms"
                    )));
                }
                match (start_ms, end_ms) {
                    (Some(start), Some(end)) => {
                        if !start.is_finite()
                            || !end.is_finite()
                            || *start < 0.0
                            || *end < *start
                            || *end > total_ms + 1e-6
                        {
                            return Err(BenchError::InvalidStageSpan(format!(
                                "stage {stage:?} interval [{start}, {end}] is outside [0, {total_ms}]"
                            )));
                        }
                        let span = end - start;
                        if (span - duration_ms).abs() > 1e-3 {
                            return Err(BenchError::InvalidStageSpan(format!(
                                "stage {stage:?} duration_ms ({duration_ms}) disagrees with interval ({span})"
                            )));
                        }
                        raw_interval_sum += span;
                        intervals.push((*start, end.min(total_ms)));
                    }
                    (None, None) => {
                        duration_only_sum += *duration_ms;
                    }
                    _ => {
                        return Err(BenchError::InvalidStageSpan(format!(
                            "stage {stage:?} must provide both start_ms and end_ms or neither"
                        )));
                    }
                }
            }
        }
    }

    let union_ms = merge_intervals(&mut intervals);
    let interval_overlap_ms = (raw_interval_sum - union_ms).max(0.0);
    let combined = union_ms + duration_only_sum;
    if combined > total_ms + 1e-3 {
        return Err(BenchError::InvalidStageSpan(format!(
            "measured stage spans ({combined:.3} ms) exceed outer total_ms ({total_ms:.3} ms)"
        )));
    }
    let measured_covered_ms = combined.min(total_ms);
    let remainder_ms = (total_ms - measured_covered_ms).max(0.0);
    Ok(StagePartition {
        measured_covered_ms,
        overlap_ms: interval_overlap_ms,
        remainder_ms,
    })
}

fn merge_intervals(intervals: &mut [(f64, f64)]) -> f64 {
    if intervals.is_empty() {
        return 0.0;
    }
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    let mut covered = 0.0_f64;
    let mut cur_start = intervals[0].0;
    let mut cur_end = intervals[0].1;
    for &(start, end) in &intervals[1..] {
        if start <= cur_end {
            cur_end = cur_end.max(end);
        } else {
            covered += cur_end - cur_start;
            cur_start = start;
            cur_end = end;
        }
    }
    covered + (cur_end - cur_start)
}

/// Separate time columns for engine wait, model time and person time.
#[expect(
    clippy::struct_field_names,
    reason = "explicit millisecond unit suffix in serialized benchmark schema"
)]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimeColumns {
    /// Engine and tool wait in milliseconds (matches outer `total_ms`).
    pub engine_wait_ms: f64,
    /// Model thinking/generation time in milliseconds (`None` for scripted runs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_time_ms: Option<f64>,
    /// Human operator time in milliseconds (`None` for scripted runs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person_time_ms: Option<f64>,
}

impl TimeColumns {
    /// Construct time columns for a scripted run where model and person time are empty.
    pub fn scripted(engine_wait_ms: f64) -> Self {
        Self {
            engine_wait_ms,
            model_time_ms: None,
            person_time_ms: None,
        }
    }
}

/// Recorded Mac load beside an observation, following `GATE-TIME`'s runnable-threads measure.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MachineLoad {
    /// Mean runnable threads outside the benchmark process during the observation.
    pub runnable_threads: f64,
    /// Host logical processor count.
    pub processors: u32,
    /// Number of samples taken during the observation.
    pub samples: u32,
    /// Optional 1-minute OS load average snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_avg_1m: Option<f64>,
}

impl MachineLoad {
    /// Runnable threads divided by processor count.
    pub fn runnable_per_processor(self) -> f64 {
        if self.processors == 0 {
            f64::INFINITY
        } else {
            self.runnable_threads / f64::from(self.processors)
        }
    }

    /// True when this observation's recorded load exceeds the record's stated load limit.
    pub fn exceeds_limit(self, limit: LoadLimit) -> bool {
        self.runnable_per_processor() > limit.max_runnable_per_processor
    }
}

/// Load threshold above which an observation is retained and marked `unjudged`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoadLimit {
    /// Maximum runnable-threads-per-processor ratio considered uncontested (`1.0` matches `GATE-TIME`).
    pub max_runnable_per_processor: f64,
}

impl Default for LoadLimit {
    fn default() -> Self {
        Self {
            max_runnable_per_processor: 1.0,
        }
    }
}

/// Proof that a submitted frame was actually produced by a live hardware adapter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameVerification {
    /// Reported GPU backend (`Metal`, `BrowserWebGpu`, etc.).
    pub adapter_backend: String,
    /// Must be `false` for a completed hardware-target observation.
    pub fallback: bool,
    /// Capture session identifier from `picture`.
    pub session: u64,
    /// Monotonic submission counter from `picture`.
    pub submission: u64,
    /// Committed simulation tick of the captured frame.
    pub tick: u64,
    /// Committed world digest of the captured frame.
    pub digest: String,
    /// Submitted PNG dimensions `[width, height]`.
    pub extent: [u32; 2],
    /// SHA-256 hex digest of the submitted PNG bytes.
    pub png_sha256: String,
    /// Pre-edit capture session identifier (diagnostic metadata).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_edit_session: Option<u64>,
    /// True when the render host restarted or reloaded its Wasm module, resetting `submission`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_restarted: Option<bool>,
    /// Pre-edit submission counter (required on warm edits and recovery).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_edit_submission: Option<u64>,
    /// Pre-edit PNG SHA-256 hex digest (required on warm edits and recovery).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_edit_png_sha256: Option<String>,
    /// Pre-edit committed world digest (used to verify simulation vs presentation edits).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_edit_digest: Option<String>,
    /// Drawn asset generation after promotion (required on `asset` edits).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assets_generation: Option<u64>,
    /// Drawn asset generation before promotion (required on `asset` edits).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_edit_assets_generation: Option<u64>,
    /// Drawn asset manifest hash after promotion (required on `asset` edits).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assets_manifest: Option<String>,
    /// Drawn asset manifest hash before promotion (required on `asset` edits).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_edit_assets_manifest: Option<String>,
    /// Number of Rust units compiled during promotion (0 expected for data/shader/asset reloads).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compiled_units: Option<u32>,
}

/// Proof that a `diagnosis` observation returned a structured diagnostic while keeping the world intact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosisProof {
    /// Reported cause message explaining why the faulty edit was refused.
    pub cause: String,
    /// Source file path named by the diagnostic.
    pub file: String,
    /// 1-based source line number named by the diagnostic.
    pub line: u32,
    /// Optional 1-based source column number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    /// Optional error code (for example `T0601` or `T0617`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    /// Committed tick before saving the faulty edit.
    pub prior_tick: u64,
    /// Committed tick after diagnosis (must equal `prior_tick`).
    pub post_tick: u64,
    /// Committed world digest before saving the faulty edit.
    pub prior_digest: String,
    /// Committed world digest after diagnosis (must equal `prior_digest`).
    pub post_digest: String,
}

/// Proof that a `presentation` observation produced a verified playable export.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresentationProof {
    /// Export target (`mac` or `web`).
    pub export_target: String,
    /// Path or label of the verified `.thrum-export.json` record.
    pub record_path: String,
    /// Exported bundle size in bytes (`> 0`).
    pub bundle_bytes: u64,
    /// Whether the export record reports a release build (`true`).
    pub release: bool,
}

/// Input payload for validating and recording a cold or warm edit-loop attempt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EditAttempt {
    /// Unique identifier for this observation within the record.
    pub observation_id: String,
    /// Cold or warm run.
    pub warmth: RunWarmth,
    /// What surface was edited (`None` for cold starts).
    pub edit_kind: EditKind,
    /// Target device name (`mac-metal`, `chrome-webgpu`, etc.).
    pub device: String,
    /// Scene identifier.
    pub scene: String,
    /// Outer elapsed time from start action to verified submitted frame.
    pub total_ms: Option<f64>,
    /// Optional model thinking time (`None` for scripted runs).
    #[serde(default)]
    pub model_time_ms: Option<f64>,
    /// Optional human operator time (`None` for scripted runs).
    #[serde(default)]
    pub person_time_ms: Option<f64>,
    /// Recorded machine load beside the observation.
    pub load: Option<MachineLoad>,
    /// Stage spans for the six edit stages.
    pub stages: Option<EditStages>,
    /// Optional raw `step_ms` stamps reported by `thrum mcp` `reload`.
    #[serde(default)]
    pub reload_stamps: Option<ReloadStamps>,
    /// Submitted-frame verification metadata.
    pub frame: Option<FrameVerification>,
    /// Optional tool status flag (`"waiting_for_tab"` or `"unconfirmed"` rejects completion).
    #[serde(default)]
    pub status_flag: Option<String>,
    /// Optional error message if the attempt failed before completing.
    #[serde(default)]
    pub error: Option<String>,
}

/// Input payload for validating and recording one of the five surrounding-loop actions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoopAttempt {
    /// Unique identifier for this observation within the record.
    pub observation_id: String,
    /// Which surrounding-loop action was timed.
    pub action: LoopAction,
    /// Target device name (`mac-metal`, `chrome-webgpu`, etc.).
    pub device: String,
    /// Scene identifier.
    pub scene: String,
    /// Outer elapsed time in milliseconds.
    pub total_ms: Option<f64>,
    /// Optional model thinking time (`None` for scripted runs).
    #[serde(default)]
    pub model_time_ms: Option<f64>,
    /// Optional human operator time (`None` for scripted runs).
    #[serde(default)]
    pub person_time_ms: Option<f64>,
    /// Recorded machine load beside the observation.
    pub load: Option<MachineLoad>,
    /// Submitted-frame verification (required for `recovery`, optional/used for `experiment`/`comparison`).
    #[serde(default)]
    pub frame: Option<FrameVerification>,
    /// Structured diagnosis proof (required for `diagnosis`).
    #[serde(default)]
    pub diagnosis: Option<DiagnosisProof>,
    /// Playable export proof (required for `presentation`).
    #[serde(default)]
    pub presentation: Option<PresentationProof>,
    /// Optional tool status flag (`"waiting_for_tab"` or `"unconfirmed"` rejects completion).
    #[serde(default)]
    pub status_flag: Option<String>,
    /// Optional error message if the attempt failed before completing.
    #[serde(default)]
    pub error: Option<String>,
}

/// Discriminated payload of a validated completed row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "row_type", rename_all = "snake_case")]
pub enum RowKind {
    /// A completed cold-start or warm-edit observation.
    Edit {
        /// Cold or warm run.
        warmth: RunWarmth,
        /// Edited surface (`none` for cold starts).
        edit_kind: EditKind,
        /// Stage spans for all six stages.
        stages: EditStages,
        /// Deduplicated partition of `total_ms` into covered stages and `remainder_ms`.
        partition: StagePartition,
        /// Raw `step_ms` stamps reported by `thrum mcp` `reload`, if present.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reload_stamps: Option<ReloadStamps>,
        /// Verified submitted-frame metadata.
        frame: FrameVerification,
    },
    /// A completed surrounding-loop observation.
    Loop {
        /// Which surrounding-loop action was timed.
        action: LoopAction,
        /// Verified submitted-frame metadata (required for `recovery`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<FrameVerification>,
        /// Verified structured diagnostic proof (required for `diagnosis`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diagnosis: Option<DiagnosisProof>,
        /// Verified playable export proof (required for `presentation`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        presentation: Option<PresentationProof>,
    },
}

/// One validated completed observation in a [`BenchmarkRecord`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompletedRow {
    /// Unique identifier for this observation within the record.
    pub observation_id: String,
    /// Target device name.
    pub device: String,
    /// Scene identifier.
    pub scene: String,
    /// Outer elapsed time in milliseconds.
    pub total_ms: f64,
    /// Separate columns for engine wait, model time and person time.
    pub times: TimeColumns,
    /// Recorded machine load beside this observation.
    pub load: MachineLoad,
    /// Edit or surrounding-loop row payload.
    pub kind: RowKind,
}

impl CompletedRow {
    /// Return the exact grouping key for this row.
    pub fn group_key(&self) -> GroupKey {
        match &self.kind {
            RowKind::Edit {
                warmth, edit_kind, ..
            } => GroupKey::Edit {
                warmth: *warmth,
                edit_kind: *edit_kind,
                device: self.device.clone(),
                scene: self.scene.clone(),
            },
            RowKind::Loop { action, .. } => GroupKey::Loop {
                action: *action,
                device: self.device.clone(),
                scene: self.scene.clone(),
            },
        }
    }
}

/// An incomplete, unconfirmed or rejected attempt retained separately from completed rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FailedAttempt {
    /// Unique identifier for this observation within the record.
    pub observation_id: String,
    /// Group key this attempt belonged to.
    pub group_key: GroupKey,
    /// Target device name.
    pub device: String,
    /// Scene identifier.
    pub scene: String,
    /// Machine-readable rejection state (for example `waiting_for_tab`, `unconfirmed`, `incomplete_diagnosis`).
    pub state: String,
    /// Human-readable reason explaining why the attempt was rejected.
    pub reason: String,
    /// Recorded machine load if available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load: Option<MachineLoad>,
}

/// A complete benchmark record containing validated completed rows and separate failed attempts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkRecord {
    /// Schema version (`SCHEMA_VERSION`).
    pub schema_version: u32,
    /// Git commit SHA this benchmark ran on.
    pub commit: String,
    /// Stated machine-load limit above which observations are marked `unjudged`.
    pub load_limit: LoadLimit,
    /// Validated completed observations.
    pub completed: Vec<CompletedRow>,
    /// Rejected, incomplete or unconfirmed attempts kept apart from `completed`.
    pub failed_attempts: Vec<FailedAttempt>,
}

impl BenchmarkRecord {
    /// Create a new empty benchmark record for a commit and load limit.
    pub fn new(commit: impl Into<String>, load_limit: LoadLimit) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            commit: commit.into(),
            load_limit,
            completed: Vec::new(),
            failed_attempts: Vec::new(),
        }
    }

    /// Validate a cold or warm edit attempt. Valid rows enter `completed`; invalid,
    /// `waiting_for_tab` or `unconfirmed` attempts are retained in `failed_attempts` and return `Err`.
    ///
    /// # Errors
    /// Returns [`BenchError::InvalidObservation`] or [`BenchError::InvalidStageSpan`] when the
    /// attempt cannot be accepted as a completed observation.
    pub fn record_edit_attempt(&mut self, attempt: EditAttempt) -> Result<(), BenchError> {
        let group_key = GroupKey::Edit {
            warmth: attempt.warmth,
            edit_kind: attempt.edit_kind,
            device: attempt.device.clone(),
            scene: attempt.scene.clone(),
        };
        match validate_edit_attempt(&attempt) {
            Ok(row) => {
                self.completed.push(row);
                Ok(())
            }
            Err(error) => {
                let (state, reason) = rejection_parts(&error);
                self.failed_attempts.push(FailedAttempt {
                    observation_id: attempt.observation_id,
                    group_key,
                    device: attempt.device,
                    scene: attempt.scene,
                    state,
                    reason,
                    load: attempt.load,
                });
                Err(error)
            }
        }
    }

    /// Validate a surrounding-loop attempt. Valid rows enter `completed`; rejected attempts
    /// are retained in `failed_attempts` and return `Err`.
    ///
    /// # Errors
    /// Returns [`BenchError::InvalidObservation`] when the attempt cannot be accepted as a
    /// completed observation.
    pub fn record_loop_attempt(&mut self, attempt: LoopAttempt) -> Result<(), BenchError> {
        let group_key = GroupKey::Loop {
            action: attempt.action,
            device: attempt.device.clone(),
            scene: attempt.scene.clone(),
        };
        match validate_loop_attempt(&attempt) {
            Ok(row) => {
                self.completed.push(row);
                Ok(())
            }
            Err(error) => {
                let (state, reason) = rejection_parts(&error);
                self.failed_attempts.push(FailedAttempt {
                    observation_id: attempt.observation_id,
                    group_key,
                    device: attempt.device,
                    scene: attempt.scene,
                    state,
                    reason,
                    load: attempt.load,
                });
                Err(error)
            }
        }
    }
}

/// Raw attempt bundle written by a driver and validated into a [`BenchmarkRecord`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RawRunBundle {
    /// Git commit SHA the run executed on.
    pub commit: String,
    /// Stated machine-load limit.
    #[serde(default)]
    pub load_limit: LoadLimit,
    /// Cold and warm edit attempts.
    #[serde(default)]
    pub edit_attempts: Vec<EditAttempt>,
    /// Surrounding-loop attempts.
    #[serde(default)]
    pub loop_attempts: Vec<LoopAttempt>,
    /// Optional metadata map carried alongside the run.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, serde_json::Value>,
}

impl RawRunBundle {
    /// Validate every edit and loop attempt into a [`BenchmarkRecord`], retaining any rejected
    /// attempt in `failed_attempts` instead of dropping it.
    pub fn into_record(self) -> BenchmarkRecord {
        let mut record = BenchmarkRecord::new(self.commit, self.load_limit);
        for attempt in self.edit_attempts {
            drop(record.record_edit_attempt(attempt));
        }
        for attempt in self.loop_attempts {
            drop(record.record_loop_attempt(attempt));
        }
        record
    }
}

fn rejection_parts(error: &BenchError) -> (String, String) {
    match error {
        BenchError::InvalidObservation { state, reason } => ((*state).to_owned(), reason.clone()),
        BenchError::InvalidStageSpan(reason) => ("invalid_stage_span".to_owned(), reason.clone()),
        other => ("error".to_owned(), other.to_string()),
    }
}

fn check_common_status(status_flag: Option<&str>, error: Option<&str>) -> Result<(), BenchError> {
    if let Some(flag) = status_flag {
        let normalized = flag.trim();
        if normalized == "waiting_for_tab" {
            return Err(BenchError::invalid_observation(
                "waiting_for_tab",
                "attempt reported waiting_for_tab instead of a live submitted frame",
            ));
        }
        if normalized == "unconfirmed" {
            return Err(BenchError::invalid_observation(
                "unconfirmed",
                "attempt reported unconfirmed reload",
            ));
        }
        if !normalized.is_empty() && normalized != "ok" {
            return Err(BenchError::invalid_observation(
                "failed_status",
                format!("attempt reported non-ok status flag: {normalized}"),
            ));
        }
    }
    if let Some(err) = error
        && !err.trim().is_empty()
    {
        return Err(BenchError::invalid_observation("error", err.trim()));
    }
    Ok(())
}

fn check_total_ms(total_ms: Option<f64>) -> Result<f64, BenchError> {
    let Some(total) = total_ms else {
        return Err(BenchError::invalid_observation(
            "missing_total_ms",
            "completed observation is missing outer total_ms",
        ));
    };
    if !total.is_finite() || total <= 0.0 {
        return Err(BenchError::invalid_observation(
            "invalid_total_ms",
            format!("outer total_ms must be finite and positive, got {total}"),
        ));
    }
    Ok(total)
}

fn check_optional_time(label: &str, value: Option<f64>) -> Result<(), BenchError> {
    if let Some(ms) = value
        && (!ms.is_finite() || ms < 0.0)
    {
        return Err(BenchError::invalid_observation(
            "invalid_time_column",
            format!("{label} must be finite and non-negative, got {ms}"),
        ));
    }
    Ok(())
}

fn check_load(load: Option<MachineLoad>) -> Result<MachineLoad, BenchError> {
    let Some(load) = load else {
        return Err(BenchError::invalid_observation(
            "missing_load",
            "observation is missing recorded machine load",
        ));
    };
    if !load.runnable_threads.is_finite()
        || load.runnable_threads < 0.0
        || load.processors == 0
        || load.samples == 0
    {
        return Err(BenchError::invalid_observation(
            "invalid_load",
            "machine load must have finite runnable_threads >= 0, processors > 0 and samples > 0",
        ));
    }
    Ok(load)
}

fn check_frame_base(
    frame: &FrameVerification,
    require_tick_at_least_one: bool,
) -> Result<(), BenchError> {
    if frame.adapter_backend.trim().is_empty() {
        return Err(BenchError::invalid_observation(
            "missing_frame_verification",
            "frame verification is missing adapter_backend",
        ));
    }
    if frame.fallback {
        return Err(BenchError::invalid_observation(
            "fallback_adapter",
            "frame verification reported fallback=true",
        ));
    }
    if frame.submission == 0 {
        return Err(BenchError::invalid_observation(
            "missing_frame_verification",
            "frame verification requires submission >= 1",
        ));
    }
    if require_tick_at_least_one && frame.tick == 0 {
        return Err(BenchError::invalid_observation(
            "missing_frame_verification",
            "cold start frame verification requires committed tick >= 1",
        ));
    }
    if frame.digest.trim().is_empty() {
        return Err(BenchError::invalid_observation(
            "missing_frame_verification",
            "frame verification is missing world digest",
        ));
    }
    if frame.extent[0] == 0 || frame.extent[1] == 0 {
        return Err(BenchError::invalid_observation(
            "missing_frame_verification",
            "frame verification requires non-zero extent",
        ));
    }
    if frame.png_sha256.trim().is_empty() {
        return Err(BenchError::invalid_observation(
            "missing_frame_verification",
            "frame verification is missing non-empty png_sha256",
        ));
    }
    Ok(())
}

fn check_changed_submission(frame: &FrameVerification) -> Result<(), BenchError> {
    let Some(pre_sub) = frame.pre_edit_submission else {
        return Err(BenchError::invalid_observation(
            "missing_changed_submission",
            "warm/recovery frame verification is missing pre_edit_submission",
        ));
    };
    let restarted = frame.host_restarted.unwrap_or(false);
    if !restarted && frame.submission <= pre_sub {
        return Err(BenchError::invalid_observation(
            "unchanged_submission",
            format!(
                "submission ({}) did not advance past pre_edit_submission ({pre_sub}) on a kept host",
                frame.submission
            ),
        ));
    }
    let Some(pre_png) = frame.pre_edit_png_sha256.as_deref() else {
        return Err(BenchError::invalid_observation(
            "missing_changed_submission",
            "warm/recovery frame verification is missing pre_edit_png_sha256",
        ));
    };
    if pre_png.trim().is_empty() || pre_png == frame.png_sha256 {
        return Err(BenchError::invalid_observation(
            "unchanged_pixels",
            "submitted PNG hash did not change after edit",
        ));
    }
    Ok(())
}

fn validate_edit_attempt(attempt: &EditAttempt) -> Result<CompletedRow, BenchError> {
    if attempt.device.trim().is_empty() || attempt.scene.trim().is_empty() {
        return Err(BenchError::invalid_observation(
            "missing_identity",
            "observation must name non-empty device and scene",
        ));
    }
    match (attempt.warmth, attempt.edit_kind) {
        (RunWarmth::Cold, EditKind::None) => {}
        (RunWarmth::Cold, other) => {
            return Err(BenchError::invalid_observation(
                "invalid_edit_kind",
                format!("cold row must have edit_kind=none, got {other:?}"),
            ));
        }
        (RunWarmth::Warm, EditKind::None) => {
            return Err(BenchError::invalid_observation(
                "invalid_edit_kind",
                "warm row must name an edit kind (parameter, material, rule, shader or asset)",
            ));
        }
        (RunWarmth::Warm, _) => {}
    }

    check_common_status(attempt.status_flag.as_deref(), attempt.error.as_deref())?;
    let total_ms = check_total_ms(attempt.total_ms)?;
    check_optional_time("model_time_ms", attempt.model_time_ms)?;
    check_optional_time("person_time_ms", attempt.person_time_ms)?;
    let load = check_load(attempt.load)?;

    let Some(frame) = attempt.frame.clone() else {
        return Err(BenchError::invalid_observation(
            "missing_frame_verification",
            "edit observation is missing submitted-frame verification metadata",
        ));
    };
    check_frame_base(&frame, attempt.warmth == RunWarmth::Cold)?;
    if attempt.warmth == RunWarmth::Warm {
        check_changed_submission(&frame)?;
        validate_warm_edit_semantics(attempt.edit_kind, &frame)?;
    }

    let Some(stages) = attempt.stages.clone() else {
        return Err(BenchError::invalid_observation(
            "missing_stages",
            "edit observation is missing stage spans",
        ));
    };
    let partition = partition_stages(total_ms, &stages)?;

    Ok(CompletedRow {
        observation_id: attempt.observation_id.clone(),
        device: attempt.device.clone(),
        scene: attempt.scene.clone(),
        total_ms,
        times: TimeColumns {
            engine_wait_ms: total_ms,
            model_time_ms: attempt.model_time_ms,
            person_time_ms: attempt.person_time_ms,
        },
        load,
        kind: RowKind::Edit {
            warmth: attempt.warmth,
            edit_kind: attempt.edit_kind,
            stages,
            partition,
            reload_stamps: attempt.reload_stamps,
            frame,
        },
    })
}

fn validate_warm_edit_semantics(
    edit_kind: EditKind,
    frame: &FrameVerification,
) -> Result<(), BenchError> {
    match edit_kind {
        EditKind::None => Ok(()),
        EditKind::Asset => {
            let (Some(before_gen), Some(after_gen)) =
                (frame.pre_edit_assets_generation, frame.assets_generation)
            else {
                return Err(BenchError::invalid_observation(
                    "missing_asset_proof",
                    "asset edit requires pre_edit_assets_generation and assets_generation",
                ));
            };
            if after_gen <= before_gen {
                return Err(BenchError::invalid_observation(
                    "unchanged_asset_generation",
                    format!(
                        "drawn asset generation ({after_gen}) did not advance past {before_gen}"
                    ),
                ));
            }
            let (Some(before_manifest), Some(after_manifest)) = (
                frame.pre_edit_assets_manifest.as_deref(),
                frame.assets_manifest.as_deref(),
            ) else {
                return Err(BenchError::invalid_observation(
                    "missing_asset_proof",
                    "asset edit requires pre_edit_assets_manifest and assets_manifest",
                ));
            };
            if after_manifest.trim().is_empty() || after_manifest == before_manifest {
                return Err(BenchError::invalid_observation(
                    "unchanged_asset_manifest",
                    "drawn asset manifest did not change after asset edit",
                ));
            }
            Ok(())
        }
        EditKind::Rule | EditKind::Parameter => {
            let Some(pre_digest) = frame.pre_edit_digest.as_deref() else {
                return Err(BenchError::invalid_observation(
                    "missing_digest_proof",
                    "rule and parameter edits require pre_edit_digest",
                ));
            };
            if pre_digest == frame.digest {
                return Err(BenchError::invalid_observation(
                    "unchanged_world_digest",
                    "rule or parameter edit did not change committed world digest at stepped tick",
                ));
            }
            Ok(())
        }
        EditKind::Shader | EditKind::Material => {
            let Some(pre_digest) = frame.pre_edit_digest.as_deref() else {
                return Err(BenchError::invalid_observation(
                    "missing_digest_proof",
                    "presentation-only shader and material edits require pre_edit_digest",
                ));
            };
            if pre_digest != frame.digest {
                return Err(BenchError::invalid_observation(
                    "unexpected_world_digest_change",
                    "presentation-only shader or material edit changed committed world digest",
                ));
            }
            Ok(())
        }
    }
}

fn validate_loop_attempt(attempt: &LoopAttempt) -> Result<CompletedRow, BenchError> {
    if attempt.device.trim().is_empty() || attempt.scene.trim().is_empty() {
        return Err(BenchError::invalid_observation(
            "missing_identity",
            "loop observation must name non-empty device and scene",
        ));
    }
    check_common_status(attempt.status_flag.as_deref(), attempt.error.as_deref())?;
    let total_ms = check_total_ms(attempt.total_ms)?;
    check_optional_time("model_time_ms", attempt.model_time_ms)?;
    check_optional_time("person_time_ms", attempt.person_time_ms)?;
    let load = check_load(attempt.load)?;

    match attempt.action {
        LoopAction::Diagnosis => {
            let Some(diag) = &attempt.diagnosis else {
                return Err(BenchError::invalid_observation(
                    "incomplete_diagnosis",
                    "diagnosis row is missing structured diagnosis proof",
                ));
            };
            if diag.cause.trim().is_empty() {
                return Err(BenchError::invalid_observation(
                    "incomplete_diagnosis",
                    "diagnosis row requires a non-empty fault cause",
                ));
            }
            if diag.file.trim().is_empty() || diag.line == 0 {
                return Err(BenchError::invalid_observation(
                    "incomplete_diagnosis",
                    "diagnosis row requires a source location (non-empty file and line >= 1)",
                ));
            }
            if diag.prior_tick != diag.post_tick || diag.prior_digest != diag.post_digest {
                return Err(BenchError::invalid_observation(
                    "world_not_intact",
                    "diagnosis row did not preserve live world tick and digest",
                ));
            }
        }
        LoopAction::Recovery => {
            let Some(frame) = &attempt.frame else {
                return Err(BenchError::invalid_observation(
                    "missing_frame_verification",
                    "recovery row requires verified changed submitted frame",
                ));
            };
            check_frame_base(frame, false)?;
            check_changed_submission(frame)?;
        }
        LoopAction::Presentation => {
            let Some(pres) = &attempt.presentation else {
                return Err(BenchError::invalid_observation(
                    "missing_presentation_proof",
                    "presentation row requires verified playable export proof",
                ));
            };
            if pres.export_target.trim().is_empty()
                || pres.record_path.trim().is_empty()
                || pres.bundle_bytes == 0
                || !pres.release
            {
                return Err(BenchError::invalid_observation(
                    "invalid_presentation_proof",
                    "presentation row requires non-empty export target, record path, bundle_bytes > 0 and release=true",
                ));
            }
        }
        LoopAction::Experiment | LoopAction::Comparison => {
            if let Some(frame) = &attempt.frame {
                check_frame_base(frame, false)?;
            }
        }
    }

    Ok(CompletedRow {
        observation_id: attempt.observation_id.clone(),
        device: attempt.device.clone(),
        scene: attempt.scene.clone(),
        total_ms,
        times: TimeColumns {
            engine_wait_ms: total_ms,
            model_time_ms: attempt.model_time_ms,
            person_time_ms: attempt.person_time_ms,
        },
        load,
        kind: RowKind::Loop {
            action: attempt.action,
            frame: attempt.frame.clone(),
            diagnosis: attempt.diagnosis.clone(),
            presentation: attempt.presentation.clone(),
        },
    })
}
