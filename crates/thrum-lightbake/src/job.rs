//! Bake job service, queue state, status records, and atomic product activation.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use thrum_asset::ContentHash;

use crate::BakeError;
use crate::atomic::{now_ms, read_json, read_json_optional, write_atomic, write_json_atomic};
use crate::lightmap::LightmapProduct;
use crate::process::{ExitOutcome, ProcessProbe, probe_process, send_continue, send_terminate};
use crate::snapshot::{SceneInput, capture_snapshot, validate_identifier};

static JOB_SERIAL: AtomicU64 = AtomicU64::new(1);

/// Configuration for a [`BakeService`] operating on a dedicated bake store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BakeConfig {
    /// Separate bake store directory, beside (never inside) any cook store.
    pub store_root: PathBuf,
    /// Path to the out-of-process `thrum-lightbake-worker` executable.
    pub worker_binary: PathBuf,
    /// Default scratch byte allowance for each bake job.
    pub default_scratch_allowance_bytes: u64,
    /// Default chunk size in bytes for bounded worker writes.
    pub default_chunk_bytes: usize,
}

impl BakeConfig {
    /// Validate configuration invariants up front.
    pub(crate) fn validate(&self) -> Result<(), BakeError> {
        if self.store_root.as_os_str().is_empty() {
            return Err(BakeError::InvalidConfig("store_root must not be empty"));
        }
        if self.worker_binary.as_os_str().is_empty() {
            return Err(BakeError::InvalidConfig("worker_binary must not be empty"));
        }
        if self.default_chunk_bytes == 0 {
            return Err(BakeError::InvalidConfig(
                "default_chunk_bytes must be non-zero",
            ));
        }
        // Refuse a directory that already holds cook-store markers so bake products never share
        // the cook store or its lock.
        for marker in ["LOCK", "HEAD", "EPOCH", "cas"] {
            if self.store_root.join(marker).exists() {
                return Err(BakeError::InvalidConfig(
                    "store_root must be a separate bake store, not a cook store",
                ));
            }
        }
        Ok(())
    }
}

/// Foreground activity signal that pauses the out-of-process baker at the next chunk boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForegroundSignalKind {
    /// Interactive user input.
    Input,
    /// Asset or scene save.
    Save,
    /// Code or shader compilation.
    Compile,
    /// Asset cook.
    Cook,
    /// Active simulation or playtest.
    Simulation,
    /// Visual or diagnostic capture.
    Capture,
    /// Measured CPU/memory/thermal resource pressure.
    ResourcePressure,
}

impl ForegroundSignalKind {
    /// All foreground signal kinds in canonical order.
    pub const ALL: [Self; 7] = [
        Self::Input,
        Self::Save,
        Self::Compile,
        Self::Cook,
        Self::Simulation,
        Self::Capture,
        Self::ResourcePressure,
    ];

    /// Stable filename stem for this signal marker.
    #[must_use]
    pub const fn file_stem(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Save => "save",
            Self::Compile => "compile",
            Self::Cook => "cook",
            Self::Simulation => "simulation",
            Self::Capture => "capture",
            Self::ResourcePressure => "resource_pressure",
        }
    }
}

/// Worker execution mode: controlled WP1 fault-injection modes or the real directional lightmap baker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkerMode {
    /// Read the snapshot, write `chunks` bounded scratch chunks, and publish a product.
    Complete {
        /// Optional delay per chunk in milliseconds.
        delay_ms: u64,
        /// Number of bounded chunks to execute.
        chunks: u32,
        /// Bytes written to scratch per chunk.
        chunk_bytes: usize,
    },
    /// Record an initial heartbeat and then stall indefinitely without updating it.
    Stall,
    /// Ignore `SIGTERM` and stall indefinitely without polling cancel, proving `SIGKILL` escalation.
    StallIgnoreTerm,
    /// Exit abruptly with `exit_code` without publishing a product.
    Crash {
        /// Non-zero exit status code.
        exit_code: i32,
        /// Whether to stage partial scratch and temp product bytes before crashing.
        write_partial_scratch: bool,
    },
    /// Attempt to write `chunks` chunks of `chunk_bytes` into scratch until the allowance fails it.
    ExceedScratch {
        /// Bytes per attempted scratch chunk.
        chunk_bytes: usize,
        /// Number of chunks to attempt.
        chunks: u32,
    },
    /// Start running with zero work done until `gate_file` appears, then finish and publish.
    WaitForGate {
        /// Path whose creation releases the worker to finish its work.
        gate_file: PathBuf,
        /// Bytes written to scratch once released.
        chunk_bytes: usize,
    },
    /// Trace the snapshot's directional L1 SH lightmaps in bounded chunks, yielding on foreground
    /// signals and publishing the complete product atomically.
    BakeLightmap {
        /// Maximum covered texels traced per bounded chunk.
        chunk_texels: u32,
        /// Optional inter-chunk pause in milliseconds (used by yielding/supersession tests).
        #[serde(default)]
        chunk_delay_ms: u64,
    },
}

/// Request to start or enqueue a bake job for one scene snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BakeRequest {
    /// Scene inputs to snapshot by content hash before starting the worker.
    pub input: SceneInput,
    /// Optional per-job scratch byte allowance overriding [`BakeConfig::default_scratch_allowance_bytes`].
    pub scratch_allowance_bytes: Option<u64>,
    /// Controlled worker mode for this job.
    pub worker_mode: WorkerMode,
}

/// Lightweight handle returned immediately when a bake job is requested.
///
/// Holding or dropping a `JobRef` never blocks, joins, or kills the worker process.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobRef {
    /// Unique identifier for this bake job.
    pub job_id: String,
    /// Logical scene identifier.
    pub scene_id: String,
    /// Hex-encoded BLAKE3 lighting revision of the job's immutable snapshot.
    pub lighting_revision: String,
    /// Out-of-process job runner PID if the job was started immediately (`None` while pending).
    pub worker_pid: Option<u32>,
}

impl JobRef {
    /// Parse the job's lighting revision as a [`ContentHash`].
    ///
    /// # Errors
    /// Returns [`BakeError::InvalidInput`] if the stored hex string is malformed.
    pub fn revision_hash(&self) -> Result<ContentHash, BakeError> {
        ContentHash::from_hex(&self.lighting_revision)
            .ok_or(BakeError::InvalidInput("malformed lighting revision"))
    }
}

/// Lifecycle state of a bake job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobState {
    /// Queued behind an active job for the same scene.
    Pending,
    /// Worker process is active.
    Running,
    /// Worker finished and atomically published its product.
    Completed,
    /// Worker failed (crash, scratch allowance exceeded, or I/O failure).
    Failed,
    /// Caller cancelled the job.
    Cancelled,
    /// A newer lighting revision replaced this job before it became current.
    Superseded,
}

/// Structured reason for a failed bake job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FailureReason {
    /// Worker would have exceeded its scratch folder byte allowance.
    ScratchAllowanceExceeded {
        /// Configured byte limit.
        allowance_bytes: u64,
        /// Attempted total scratch bytes.
        attempted_bytes: u64,
    },
    /// Worker exited unexpectedly without completing.
    WorkerCrashed {
        /// Observed exit code or terminating signal.
        exit: ExitOutcome,
    },
    /// Snapshot verification or reading failed.
    SnapshotError(String),
    /// Filesystem or serialization error inside the worker.
    Io(String),
}

/// Point-in-time status snapshot read from a job's record without waiting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobStatus {
    /// Unique job identifier.
    pub job_id: String,
    /// Logical scene identifier.
    pub scene_id: String,
    /// Hex-encoded lighting revision.
    pub lighting_revision: String,
    /// Current lifecycle state.
    pub state: JobState,
    /// Worker OS process ID, if spawned.
    pub worker_pid: Option<u32>,
    /// Wall-clock milliseconds since epoch of the worker's last sign of life.
    pub last_heartbeat_ms: u64,
    /// Age in milliseconds since `last_heartbeat_ms` when `status()` was called.
    pub last_heartbeat_age_ms: u64,
    /// Number of bounded work chunks completed by the worker.
    pub chunks_completed: u32,
    /// Peak bytes observed in the job's scratch folder.
    pub scratch_bytes_peak: u64,
    /// True while the worker is paused at a chunk boundary for an active foreground signal.
    #[serde(default)]
    pub paused_for_foreground: bool,
    /// Structured failure reason when `state == JobState::Failed`.
    pub failure_reason: Option<FailureReason>,
    /// Hex-encoded hash of the published product bytes, if published.
    pub published_product_hash: Option<String>,
}

/// Summary of one job slot in a scene's queue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobSummary {
    /// Job identifier.
    pub job_id: String,
    /// Hex-encoded lighting revision.
    pub lighting_revision: String,
    /// Supervisor or worker PID if running.
    pub worker_pid: Option<u32>,
}

/// Per-scene queue state: at most one running job and one pending job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneQueueState {
    /// Hex-encoded lighting revision of the newest request for this scene.
    pub latest_revision: String,
    /// Currently running job, if any.
    pub running: Option<JobSummary>,
    /// Single pending job waiting behind `running`, if any.
    pub pending: Option<JobSummary>,
}

/// Published bake product metadata stored atomically in the separate bake store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BakeProductRecord {
    /// Logical scene identifier.
    pub scene_id: String,
    /// Job that produced this product.
    pub job_id: String,
    /// Hex-encoded lighting revision this product was baked from.
    pub lighting_revision: String,
    /// Hex-encoded BLAKE3 digest of all bytes the worker read from the immutable snapshot.
    pub snapshot_read_digest: String,
    /// Exact snapshot file hashes from the manifest.
    pub snapshot_file_hashes: BTreeMap<String, String>,
    /// Number of work chunks completed.
    pub chunks_completed: u32,
    /// Publication timestamp in milliseconds since Unix epoch.
    pub published_at_ms: u64,
    /// Optional filename in `products/by-revision/` holding the binary directional lightmap (`THRLMP01`).
    #[serde(default)]
    pub lightmap_product_file: Option<String>,
}

/// On-disk immutable job specification written by the requester before spawning the supervisor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct JobSpec {
    pub(crate) job_id: String,
    pub(crate) scene_id: String,
    pub(crate) lighting_revision: String,
    pub(crate) store_root: PathBuf,
    pub(crate) snapshot_manifest: PathBuf,
    pub(crate) scratch_dir: PathBuf,
    pub(crate) scratch_allowance_bytes: u64,
    pub(crate) worker_mode: WorkerMode,
}

/// On-disk status record written by the worker/supervisor (or initially by the requester before spawn).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StatusFile {
    pub(crate) job_id: String,
    pub(crate) scene_id: String,
    pub(crate) lighting_revision: String,
    pub(crate) state: JobState,
    pub(crate) last_heartbeat_ms: u64,
    pub(crate) chunks_completed: u32,
    pub(crate) scratch_bytes_peak: u64,
    #[serde(default)]
    pub(crate) paused_for_foreground: bool,
    pub(crate) failure_reason: Option<FailureReason>,
    pub(crate) published_product_hash: Option<String>,
}

/// On-disk current-product pointer for a scene, atomically replaced on publication.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PublishedPointer {
    pub(crate) scene_id: String,
    pub(crate) job_id: String,
    pub(crate) lighting_revision: String,
    pub(crate) product_hash: String,
    pub(crate) published_at_ms: u64,
}

/// Non-blocking service for submitting, inspecting, cancelling, and activating bake jobs.
///
/// The service shares no lock and no pipe with any worker process. Every method completes
/// immediately without polling, sleeping, or waiting on worker progress or exit.
#[derive(Clone, Debug)]
pub struct BakeService {
    config: BakeConfig,
}

impl BakeService {
    /// Construct a bake service after validating its configuration.
    ///
    /// Does not start any worker or scan any scene files.
    ///
    /// # Errors
    /// Returns [`BakeError::InvalidConfig`] if any configured path or chunk size is invalid.
    pub fn new(mut config: BakeConfig) -> Result<Self, BakeError> {
        config.validate()?;
        if config.store_root.is_relative()
            && let Ok(cwd) = std::env::current_dir()
        {
            config.store_root = cwd.join(&config.store_root);
        }
        Ok(Self { config })
    }

    /// Return the configured bake store root.
    pub fn store_root(&self) -> &Path {
        &self.config.store_root
    }

    /// Snapshot the scene inputs by content hash and start or enqueue a bake job.
    ///
    /// Returns a [`JobRef`] immediately while the worker has done no work. If a job is already
    /// running for the scene, this request becomes the single pending job (replacing any older
    /// pending job) and does not spawn a second worker.
    ///
    /// # Errors
    /// Returns an error if the scene identifier is invalid, snapshotting fails, or spawning the
    /// detached supervisor process fails.
    pub fn request(&self, request: BakeRequest) -> Result<JobRef, BakeError> {
        let scene_id = request.input.scene_id.clone();
        validate_identifier(&scene_id)?;
        let snapshot = capture_snapshot(&self.config.store_root, &request.input)?;
        let revision_hex = snapshot.lighting_revision.to_hex();

        drop(self.cleanup_scratch());

        let serial = JOB_SERIAL.fetch_add(1, Ordering::Relaxed);
        let job_id = format!("job-{}-{}-{serial}", std::process::id(), now_ms());
        let job_dir = self.job_dir(&job_id);
        let scratch_dir = job_dir.join("scratch");
        fs::create_dir_all(&scratch_dir).map_err(|source| BakeError::io(&scratch_dir, source))?;

        let allowance = request
            .scratch_allowance_bytes
            .unwrap_or(self.config.default_scratch_allowance_bytes);
        let spec = JobSpec {
            job_id: job_id.clone(),
            scene_id: scene_id.clone(),
            lighting_revision: revision_hex.clone(),
            store_root: self.config.store_root.clone(),
            snapshot_manifest: snapshot.manifest_path,
            scratch_dir,
            scratch_allowance_bytes: allowance,
            worker_mode: request.worker_mode,
        };
        write_json_atomic(&job_dir.join("spec.json"), &spec)?;

        let existing_queue = self.live_scene_queue(&scene_id)?;
        let running_slot = existing_queue.as_ref().and_then(|q| q.running.clone());
        let old_pending = existing_queue.and_then(|q| q.pending);

        if let Some(running) = running_slot {
            if let Some(old) = old_pending {
                self.mark_pending_superseded(&old.job_id);
            }
            let status = StatusFile {
                job_id: job_id.clone(),
                scene_id: scene_id.clone(),
                lighting_revision: revision_hex.clone(),
                state: JobState::Pending,
                last_heartbeat_ms: now_ms(),
                chunks_completed: 0,
                scratch_bytes_peak: 0,
                paused_for_foreground: false,
                failure_reason: None,
                published_product_hash: None,
            };
            write_json_atomic(&job_dir.join("status.json"), &status)?;
            let next_queue = SceneQueueState {
                latest_revision: revision_hex.clone(),
                running: Some(running),
                pending: Some(JobSummary {
                    job_id: job_id.clone(),
                    lighting_revision: revision_hex.clone(),
                    worker_pid: None,
                }),
            };
            write_json_atomic(&self.scene_latest_path(&scene_id), &next_queue)?;
            return Ok(JobRef {
                job_id,
                scene_id,
                lighting_revision: revision_hex,
                worker_pid: None,
            });
        }

        // If an earlier running job exited without promoting an orphaned pending job, supersede it
        // now so its status and scratch folder are never leaked.
        if let Some(old) = old_pending {
            self.mark_pending_superseded(&old.job_id);
        }

        let initial_status = StatusFile {
            job_id: job_id.clone(),
            scene_id: scene_id.clone(),
            lighting_revision: revision_hex.clone(),
            state: JobState::Running,
            last_heartbeat_ms: now_ms(),
            chunks_completed: 0,
            scratch_bytes_peak: 0,
            paused_for_foreground: false,
            failure_reason: None,
            published_product_hash: None,
        };
        write_json_atomic(&job_dir.join("status.json"), &initial_status)?;

        // Name the new revision before the worker starts. A worker that still finds the previous one
        // here takes itself for superseded and stops.
        write_json_atomic(
            &self.scene_latest_path(&scene_id),
            &SceneQueueState {
                latest_revision: revision_hex.clone(),
                running: None,
                pending: None,
            },
        )?;
        let supervisor_pid = self.spawn_supervisor(&job_dir)?;
        write_atomic(
            &job_dir.join("supervisor.pid"),
            supervisor_pid.to_string().as_bytes(),
            false,
        )?;

        let next_queue = SceneQueueState {
            latest_revision: revision_hex.clone(),
            running: Some(JobSummary {
                job_id: job_id.clone(),
                lighting_revision: revision_hex.clone(),
                worker_pid: Some(supervisor_pid),
            }),
            pending: None,
        };
        write_json_atomic(&self.scene_latest_path(&scene_id), &next_queue)?;

        Ok(JobRef {
            job_id,
            scene_id,
            lighting_revision: revision_hex,
            worker_pid: Some(supervisor_pid),
        })
    }

    /// Read the job's latest status record once without blocking, polling, or locking.
    ///
    /// # Errors
    /// Returns [`BakeError::JobNotFound`] if the job record does not exist, or an I/O / JSON error.
    pub fn status(&self, job: &JobRef) -> Result<JobStatus, BakeError> {
        validate_identifier(&job.job_id)?;
        let job_dir = self.job_dir(&job.job_id);
        let status_path = job_dir.join("status.json");
        let Some(mut record) = read_json_optional::<StatusFile>(&status_path)? else {
            return Err(BakeError::JobNotFound(job.job_id.clone()));
        };
        let worker_pid = read_pid_file(&job_dir, "worker.pid");
        let supervisor_pid = read_pid_file(&job_dir, "supervisor.pid").or(job.worker_pid);
        let cancel_requested = job_dir.join("cancel").is_file();

        if record.state == JobState::Pending && cancel_requested {
            record.state = JobState::Cancelled;
            record.last_heartbeat_ms = now_ms();
            drop(write_json_atomic(&status_path, &record));
        } else if record.state == JobState::Running
            && let Some(sup_pid) = supervisor_pid
        {
            match probe_process(sup_pid) {
                ProcessProbe::Running => {}
                ProcessProbe::Exited(exit) => {
                    if let Some(refreshed) = read_json_optional::<StatusFile>(&status_path)? {
                        record = refreshed;
                    }
                    if record.state == JobState::Running {
                        if cancel_requested {
                            record.state = JobState::Cancelled;
                        } else {
                            record.state = JobState::Failed;
                            record.failure_reason = Some(FailureReason::WorkerCrashed { exit });
                        }
                        record.last_heartbeat_ms = now_ms();
                        drop(write_json_atomic(&status_path, &record));
                    }
                }
                ProcessProbe::Gone => {
                    if let Some(refreshed) = read_json_optional::<StatusFile>(&status_path)? {
                        record = refreshed;
                    }
                    if record.state == JobState::Running {
                        if cancel_requested {
                            record.state = JobState::Cancelled;
                        } else {
                            record.state = JobState::Failed;
                            record.failure_reason = Some(FailureReason::WorkerCrashed {
                                exit: ExitOutcome::Unknown,
                            });
                        }
                        record.last_heartbeat_ms = now_ms();
                        drop(write_json_atomic(&status_path, &record));
                    }
                }
            }
        }

        let now = now_ms();
        Ok(JobStatus {
            job_id: record.job_id,
            scene_id: record.scene_id,
            lighting_revision: record.lighting_revision,
            state: record.state,
            worker_pid: worker_pid.or(supervisor_pid),
            last_heartbeat_ms: record.last_heartbeat_ms,
            last_heartbeat_age_ms: now.saturating_sub(record.last_heartbeat_ms),
            chunks_completed: record.chunks_completed,
            scratch_bytes_peak: record.scratch_bytes_peak,
            paused_for_foreground: record.paused_for_foreground,
            failure_reason: record.failure_reason,
            published_product_hash: record.published_product_hash,
        })
    }

    /// Mark a job cancelled and signal its worker without waiting for it to exit.
    ///
    /// # Errors
    /// Returns [`BakeError::JobNotFound`] if the job directory does not exist, or an I/O error.
    pub fn cancel(&self, job: &JobRef) -> Result<(), BakeError> {
        validate_identifier(&job.job_id)?;
        let job_dir = self.job_dir(&job.job_id);
        if !job_dir.is_dir() {
            return Err(BakeError::JobNotFound(job.job_id.clone()));
        }
        write_atomic(&job_dir.join("cancel"), b"cancelled\n", false)?;

        let status_path = job_dir.join("status.json");
        if let Ok(Some(mut status)) = read_json_optional::<StatusFile>(&status_path)
            && status.state == JobState::Pending
        {
            status.state = JobState::Cancelled;
            status.last_heartbeat_ms = now_ms();
            drop(write_json_atomic(&status_path, &status));
            let latest_path = self.scene_latest_path(&status.scene_id);
            if let Ok(Some(mut queue)) = read_json_optional::<SceneQueueState>(&latest_path)
                && queue
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.job_id == job.job_id)
            {
                queue.pending = None;
                drop(write_json_atomic(&latest_path, &queue));
            }
            return Ok(());
        }

        if let Some(pid) = read_pid_file(&job_dir, "worker.pid") {
            send_terminate(pid);
        }
        // Wake a stopped supervisor so it immediately observes the cancel marker and escalates to
        // SIGKILL off the foreground path even if this caller exits immediately.
        if let Some(sup_pid) = read_pid_file(&job_dir, "supervisor.pid").or(job.worker_pid) {
            send_continue(sup_pid);
        }
        Ok(())
    }

    /// Read the scene's current queue (at most one running and one pending job) without waiting.
    ///
    /// # Errors
    /// Returns an error if the scene identifier is invalid or reading the queue record fails.
    pub fn scene_queue(&self, scene_id: &str) -> Result<Option<SceneQueueState>, BakeError> {
        validate_identifier(scene_id)?;
        self.live_scene_queue(scene_id)
    }

    /// Read the currently published product for `scene_id`, if it matches the latest revision.
    ///
    /// # Errors
    /// Returns an error if the scene identifier is invalid or reading the product record fails.
    pub fn current_product(&self, scene_id: &str) -> Result<Option<BakeProductRecord>, BakeError> {
        validate_identifier(scene_id)?;
        let Some(pointer) =
            read_json_optional::<PublishedPointer>(&self.scene_published_path(scene_id))?
        else {
            return Ok(None);
        };
        if let Some(latest) =
            read_json_optional::<SceneQueueState>(&self.scene_latest_path(scene_id))?
            && latest.latest_revision != pointer.lighting_revision
        {
            return Ok(None);
        }
        let rev = ContentHash::from_hex(&pointer.lighting_revision)
            .ok_or(BakeError::InvalidInput("malformed published revision"))?;
        self.product_for_revision(rev)
    }

    /// Read a published product by its exact lighting revision.
    ///
    /// # Errors
    /// Returns an error if reading or decoding the product record fails.
    pub fn product_for_revision(
        &self,
        revision: ContentHash,
    ) -> Result<Option<BakeProductRecord>, BakeError> {
        let path = self.product_path(&revision.to_hex());
        read_json_optional(&path)
    }

    /// Decode a published directional lightmap binary (`THRLMP01`) by its exact lighting revision.
    ///
    /// # Errors
    /// Returns an error if reading or decoding the lightmap product fails.
    pub fn load_lightmap_product(
        &self,
        revision: ContentHash,
    ) -> Result<Option<LightmapProduct>, BakeError> {
        let Some(record) = self.product_for_revision(revision)? else {
            return Ok(None);
        };
        let Some(filename) = record.lightmap_product_file else {
            return Ok(None);
        };
        let path = self
            .config
            .store_root
            .join("products")
            .join("by-revision")
            .join(filename);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(BakeError::io(&path, source)),
        };
        LightmapProduct::from_bytes(&bytes).map(Some)
    }

    /// Raise a non-blocking foreground activity signal so any running lightmap worker yields at
    /// its next chunk boundary without waiting.
    ///
    /// # Errors
    /// Returns an I/O error if writing the signal marker fails.
    pub fn set_foreground_signal(&self, kind: ForegroundSignalKind) -> Result<(), BakeError> {
        let path = self.foreground_signal_path(kind);
        write_atomic(&path, kind.file_stem().as_bytes(), false)
    }

    /// Clear a previously raised foreground activity signal so paused workers can resume.
    ///
    /// # Errors
    /// Returns an I/O error if removing the signal marker fails for a reason other than absence.
    pub fn clear_foreground_signal(&self, kind: ForegroundSignalKind) -> Result<(), BakeError> {
        let path = self.foreground_signal_path(kind);
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(BakeError::io(&path, source)),
        }
    }

    /// List all currently active foreground activity signals in canonical order.
    #[must_use]
    pub fn active_foreground_signals(&self) -> Vec<ForegroundSignalKind> {
        ForegroundSignalKind::ALL
            .into_iter()
            .filter(|&kind| self.foreground_signal_path(kind).is_file())
            .collect()
    }

    fn foreground_signal_path(&self, kind: ForegroundSignalKind) -> PathBuf {
        self.config
            .store_root
            .join("foreground-signals")
            .join(format!("{}.active", kind.file_stem()))
    }

    /// Activate a bake product for `scene_id`, refusing any revision that does not match both
    /// the scene's current lighting revision and the scene's latest requested revision.
    ///
    /// # Errors
    /// Returns [`BakeError::RevisionMismatch`] if the product is stale or mismatched, or
    /// [`BakeError::ProductNotFound`] if no product is published for `product_revision`.
    pub fn activate(
        &self,
        scene_id: &str,
        expected_scene_revision: ContentHash,
        product_revision: ContentHash,
    ) -> Result<BakeProductRecord, BakeError> {
        validate_identifier(scene_id)?;
        if product_revision != expected_scene_revision {
            return Err(BakeError::RevisionMismatch {
                expected: expected_scene_revision,
                found: product_revision,
            });
        }
        if let Some(latest) =
            read_json_optional::<SceneQueueState>(&self.scene_latest_path(scene_id))?
            && let Some(latest_rev) = ContentHash::from_hex(&latest.latest_revision)
            && latest_rev != product_revision
        {
            return Err(BakeError::RevisionMismatch {
                expected: latest_rev,
                found: product_revision,
            });
        }
        let Some(product) = self.product_for_revision(product_revision)? else {
            return Err(BakeError::ProductNotFound(product_revision));
        };
        let embedded = ContentHash::from_hex(&product.lighting_revision)
            .ok_or(BakeError::InvalidInput("malformed product revision"))?;
        if embedded != expected_scene_revision {
            return Err(BakeError::RevisionMismatch {
                expected: expected_scene_revision,
                found: embedded,
            });
        }
        Ok(product)
    }

    /// Remove scratch directories of finished, failed, cancelled, or superseded jobs.
    ///
    /// Never touches an active job's scratch directory and never runs from a game or cook.
    ///
    /// # Errors
    /// Returns an I/O error if enumerating the jobs directory fails.
    pub fn cleanup_scratch(&self) -> Result<usize, BakeError> {
        let jobs_dir = self.config.store_root.join("jobs");
        let entries = match fs::read_dir(&jobs_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(source) => return Err(BakeError::io(&jobs_dir, source)),
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let job_dir = entry.path();
            let scratch = job_dir.join("scratch");
            if !scratch.is_dir() {
                continue;
            }
            let active = match read_json_optional::<StatusFile>(&job_dir.join("status.json")) {
                Ok(Some(status)) if status.state == JobState::Running => {
                    read_pid_file(&job_dir, "supervisor.pid")
                        .is_some_and(|pid| probe_process(pid) == ProcessProbe::Running)
                }
                Ok(Some(status)) if status.state == JobState::Pending => {
                    !job_dir.join("cancel").is_file()
                }
                _ => false,
            };
            if !active && fs::remove_dir_all(&scratch).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Path to one job's directory inside the separate bake store.
    pub fn job_dir(&self, job_id: &str) -> PathBuf {
        self.config.store_root.join("jobs").join(job_id)
    }

    fn scene_latest_path(&self, scene_id: &str) -> PathBuf {
        self.config
            .store_root
            .join("scenes")
            .join(scene_id)
            .join("latest.json")
    }

    fn scene_published_path(&self, scene_id: &str) -> PathBuf {
        self.config
            .store_root
            .join("scenes")
            .join(scene_id)
            .join("published.json")
    }

    fn product_path(&self, revision_hex: &str) -> PathBuf {
        self.config
            .store_root
            .join("products")
            .join("by-revision")
            .join(format!("{revision_hex}.bake"))
    }

    fn spawn_supervisor(&self, job_dir: &Path) -> Result<u32, BakeError> {
        let child = Command::new(&self.config.worker_binary)
            .arg("supervise")
            .arg(job_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|source| BakeError::io(&self.config.worker_binary, source))?;
        let pid = child.id();
        // Drop the Child handle immediately without waiting; no pipe or lock is held.
        drop(child);
        Ok(pid)
    }

    fn live_scene_queue(&self, scene_id: &str) -> Result<Option<SceneQueueState>, BakeError> {
        let Some(mut queue) =
            read_json_optional::<SceneQueueState>(&self.scene_latest_path(scene_id))?
        else {
            return Ok(None);
        };
        if let Some(ref running) = queue.running {
            let job_dir = self.job_dir(&running.job_id);
            let status_path = job_dir.join("status.json");
            let status_running = read_json_optional::<StatusFile>(&status_path)?
                .is_some_and(|s| s.state == JobState::Running);
            let sup_pid = read_pid_file(&job_dir, "supervisor.pid").or(running.worker_pid);
            let pid_running = sup_pid.is_some_and(|pid| match probe_process(pid) {
                ProcessProbe::Running => true,
                ProcessProbe::Exited(exit) => {
                    persist_supervisor_crash(&job_dir, &status_path, exit);
                    false
                }
                ProcessProbe::Gone => {
                    persist_supervisor_crash(&job_dir, &status_path, ExitOutcome::Unknown);
                    false
                }
            });
            if !(status_running && pid_running) {
                queue.running = None;
            }
        }
        if let Some(ref pending) = queue.pending {
            let job_dir = self.job_dir(&pending.job_id);
            let pending_live = !job_dir.join("cancel").is_file()
                && read_json_optional::<StatusFile>(&job_dir.join("status.json"))?
                    .is_some_and(|s| s.state == JobState::Pending);
            if !pending_live {
                queue.pending = None;
            }
        }
        Ok(Some(queue))
    }

    fn mark_pending_superseded(&self, job_id: &str) {
        let status_path = self.job_dir(job_id).join("status.json");
        if let Ok(mut status) = read_json::<StatusFile>(&status_path)
            && status.state == JobState::Pending
        {
            status.state = JobState::Superseded;
            status.last_heartbeat_ms = now_ms();
            drop(write_json_atomic(&status_path, &status));
        }
    }
}

fn persist_supervisor_crash(job_dir: &Path, status_path: &Path, exit: ExitOutcome) {
    if let Ok(Some(mut record)) = read_json_optional::<StatusFile>(status_path)
        && record.state == JobState::Running
    {
        if job_dir.join("cancel").is_file() {
            record.state = JobState::Cancelled;
        } else {
            record.state = JobState::Failed;
            record.failure_reason = Some(FailureReason::WorkerCrashed { exit });
        }
        record.last_heartbeat_ms = now_ms();
        drop(write_json_atomic(status_path, &record));
    }
}

pub(crate) fn read_pid_file(job_dir: &Path, name: &str) -> Option<u32> {
    fs::read_to_string(job_dir.join(name))
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
}
