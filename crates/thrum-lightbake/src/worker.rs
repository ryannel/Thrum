//! Out-of-process bake worker execution and detached low-priority job supervision.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use thrum_asset::ContentHash;

use crate::BakeError;
use crate::atomic::{now_ms, read_json, read_json_optional, write_atomic, write_json_atomic};
use crate::geometry::BakeSceneSpec;
use crate::job::{
    BakeProductRecord, FailureReason, ForegroundSignalKind, JobSpec, JobState, JobSummary,
    PublishedPointer, SceneQueueState, StatusFile, WorkerMode,
};
use crate::lightmap::LightmapBakeSession;
use crate::process::{
    exit_outcome_from_std, ignore_sigterm_in_current_process, lower_current_process_priority,
    send_kill, send_terminate,
};
use crate::snapshot::{SnapshotManifest, read_and_verify_snapshot};

const CANCEL_ESCALATION_GRACE: Duration = Duration::from_millis(250);

/// Supervise `initial_job_dir` and any subsequent pending job for the same scene, completely off
/// the foreground path.
///
/// The supervisor stays the direct parent of each worker process so it can:
/// - reap exact worker exit codes and signals (`ExitOutcome::Code` / `ExitOutcome::Signal`) and
///   persist them atomically to `status.json` even after the requester process has exited;
/// - enforce `SIGKILL` cancellation escalation on wedged/SIGTERM-ignoring workers even after an
///   out-of-process `cancel` command has exited;
/// - advance the scene's `pending` slot to `running` once the current job ends.
///
/// # Errors
/// Returns an error if reading `spec.json` or writing supervisor records fails.
pub fn supervise_job_dir(initial_job_dir: &Path) -> Result<(), BakeError> {
    lower_current_process_priority();

    let exe = std::env::current_exe().map_err(|source| BakeError::io(initial_job_dir, source))?;
    let mut current_job_dir = initial_job_dir.to_path_buf();

    loop {
        let spec: JobSpec = read_json(&current_job_dir.join("spec.json"))?;
        let status_path = current_job_dir.join("status.json");
        write_atomic(
            &current_job_dir.join("supervisor.pid"),
            std::process::id().to_string().as_bytes(),
            false,
        )?;

        if is_cancelled(&current_job_dir) {
            mark_terminal_cancelled(&spec, &status_path);
        } else {
            run_supervised_child(&exe, &current_job_dir, &spec, &status_path)?;
        }

        match promote_pending_job(&spec)? {
            Some(next_job_dir) => {
                current_job_dir = next_job_dir;
            }
            None => return Ok(()),
        }
    }
}

fn run_supervised_child(
    exe: &Path,
    job_dir: &Path,
    spec: &JobSpec,
    status_path: &Path,
) -> Result<(), BakeError> {
    let mut child = Command::new(exe)
        .arg("run")
        .arg(job_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|source| BakeError::io(exe, source))?;
    let worker_pid = child.id();
    write_atomic(
        &job_dir.join("worker.pid"),
        worker_pid.to_string().as_bytes(),
        false,
    )?;

    let mut cancel_seen_at: Option<Instant> = None;
    let exit_status = loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|source| BakeError::io(job_dir, source))?
        {
            break status;
        }
        if is_cancelled(job_dir) {
            match cancel_seen_at {
                None => {
                    send_terminate(worker_pid);
                    cancel_seen_at = Some(Instant::now());
                }
                Some(since) if since.elapsed() >= CANCEL_ESCALATION_GRACE => {
                    send_kill(worker_pid);
                    break child
                        .wait()
                        .map_err(|source| BakeError::io(job_dir, source))?;
                }
                Some(_) => {}
            }
        }
        thread::sleep(Duration::from_millis(20));
    };

    let mut record = read_json_optional::<StatusFile>(status_path)?.unwrap_or(StatusFile {
        job_id: spec.job_id.clone(),
        scene_id: spec.scene_id.clone(),
        lighting_revision: spec.lighting_revision.clone(),
        state: JobState::Running,
        last_heartbeat_ms: now_ms(),
        chunks_completed: 0,
        scratch_bytes_peak: 0,
        paused_for_foreground: false,
        failure_reason: None,
        published_product_hash: None,
    });

    if record.state == JobState::Running {
        if is_cancelled(job_dir) {
            record.state = JobState::Cancelled;
            record.failure_reason = None;
        } else {
            record.state = JobState::Failed;
            record.failure_reason = Some(FailureReason::WorkerCrashed {
                exit: exit_outcome_from_std(exit_status),
            });
        }
        record.last_heartbeat_ms = now_ms();
        write_json_atomic(status_path, &record)?;
    }
    Ok(())
}

fn mark_terminal_cancelled(spec: &JobSpec, status_path: &Path) {
    let mut record = read_json_optional::<StatusFile>(status_path)
        .ok()
        .flatten()
        .unwrap_or(StatusFile {
            job_id: spec.job_id.clone(),
            scene_id: spec.scene_id.clone(),
            lighting_revision: spec.lighting_revision.clone(),
            state: JobState::Cancelled,
            last_heartbeat_ms: now_ms(),
            chunks_completed: 0,
            scratch_bytes_peak: 0,
            paused_for_foreground: false,
            failure_reason: None,
            published_product_hash: None,
        });
    record.state = JobState::Cancelled;
    record.last_heartbeat_ms = now_ms();
    drop(write_json_atomic(status_path, &record));
}

fn promote_pending_job(finished_spec: &JobSpec) -> Result<Option<PathBuf>, BakeError> {
    let latest_path = finished_spec
        .store_root
        .join("scenes")
        .join(&finished_spec.scene_id)
        .join("latest.json");
    let Some(mut queue) = read_json_optional::<SceneQueueState>(&latest_path)? else {
        return Ok(None);
    };
    if let Some(pending) = queue.pending.take() {
        let next_job_dir = finished_spec.store_root.join("jobs").join(&pending.job_id);
        let next_status_path = next_job_dir.join("status.json");
        if is_cancelled(&next_job_dir) {
            if let Ok(Some(mut st)) = read_json_optional::<StatusFile>(&next_status_path)
                && st.state == JobState::Pending
            {
                st.state = JobState::Cancelled;
                st.last_heartbeat_ms = now_ms();
                drop(write_json_atomic(&next_status_path, &st));
            }
            if queue
                .running
                .as_ref()
                .is_some_and(|r| r.job_id == finished_spec.job_id)
            {
                queue.running = None;
            }
            write_json_atomic(&latest_path, &queue)?;
            return Ok(None);
        }

        if let Ok(Some(mut st)) = read_json_optional::<StatusFile>(&next_status_path)
            && st.state == JobState::Pending
        {
            st.state = JobState::Running;
            st.last_heartbeat_ms = now_ms();
            write_json_atomic(&next_status_path, &st)?;
        }
        queue.running = Some(JobSummary {
            job_id: pending.job_id,
            lighting_revision: pending.lighting_revision,
            worker_pid: Some(std::process::id()),
        });
        write_json_atomic(&latest_path, &queue)?;
        return Ok(Some(next_job_dir));
    }

    if queue
        .running
        .as_ref()
        .is_some_and(|r| r.job_id == finished_spec.job_id)
    {
        queue.running = None;
        write_json_atomic(&latest_path, &queue)?;
    }
    Ok(None)
}

/// Execute one bake job from `job_dir/spec.json` at the lowest platform scheduling priority.
///
/// # Errors
/// Returns an error if `spec.json` cannot be read or writing status records fails.
pub fn run_job_dir(job_dir: &Path) -> Result<(), BakeError> {
    lower_current_process_priority();

    let spec: JobSpec = read_json(&job_dir.join("spec.json"))?;
    let mut status = StatusFile {
        job_id: spec.job_id.clone(),
        scene_id: spec.scene_id.clone(),
        lighting_revision: spec.lighting_revision.clone(),
        state: JobState::Running,
        last_heartbeat_ms: now_ms(),
        chunks_completed: 0,
        scratch_bytes_peak: 0,
        paused_for_foreground: false,
        failure_reason: None,
        published_product_hash: None,
    };
    let status_path = job_dir.join("status.json");
    write_json_atomic(&status_path, &status)?;

    let outcome = execute_mode(job_dir, &spec, &mut status, &status_path);
    if let Err(error) = outcome {
        status.state = JobState::Failed;
        status.last_heartbeat_ms = now_ms();
        status.failure_reason = Some(match error {
            BakeError::ScratchAllowanceExceeded {
                allowance_bytes,
                attempted_bytes,
            } => FailureReason::ScratchAllowanceExceeded {
                allowance_bytes,
                attempted_bytes,
            },
            BakeError::InvalidInput(msg) => FailureReason::SnapshotError(msg.to_owned()),
            other => FailureReason::Io(other.to_string()),
        });
        write_json_atomic(&status_path, &status)?;
    }
    Ok(())
}

fn execute_mode(
    job_dir: &Path,
    spec: &JobSpec,
    status: &mut StatusFile,
    status_path: &Path,
) -> Result<(), BakeError> {
    match &spec.worker_mode {
        WorkerMode::Stall => {
            // Keep the initial heartbeat untouched so `last_heartbeat_age_ms` grows visibly.
            loop {
                if is_cancelled(job_dir) {
                    status.state = JobState::Cancelled;
                    write_json_atomic(status_path, status)?;
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
        WorkerMode::StallIgnoreTerm => {
            ignore_sigterm_in_current_process();
            // Simulate a worker wedged inside a compute step: ignores SIGTERM and never polls cancel.
            loop {
                thread::sleep(Duration::from_secs(60));
            }
        }
        WorkerMode::Crash {
            exit_code,
            write_partial_scratch,
        } => {
            if *write_partial_scratch {
                let mut scratch =
                    ScratchBudget::new(&spec.scratch_dir, spec.scratch_allowance_bytes)?;
                drop(scratch.write_chunk("partial.bin", &[0xAB; 64]));
                let tmp_product = spec
                    .store_root
                    .join("products")
                    .join("tmp")
                    .join(format!("{}-partial.tmp", spec.job_id));
                drop(write_atomic(
                    &tmp_product,
                    b"partial-product-never-renamed",
                    false,
                ));
            }
            std::process::exit(*exit_code);
        }
        WorkerMode::ExceedScratch {
            chunk_bytes,
            chunks,
        } => {
            let mut scratch = ScratchBudget::new(&spec.scratch_dir, spec.scratch_allowance_bytes)?;
            let payload = vec![0x5Au8; *chunk_bytes];
            for index in 0..*chunks {
                if is_cancelled(job_dir) {
                    status.state = JobState::Cancelled;
                    status.last_heartbeat_ms = now_ms();
                    write_json_atomic(status_path, status)?;
                    return Ok(());
                }
                scratch.write_chunk(&format!("chunk-{index:04}.bin"), &payload)?;
                status.chunks_completed = index + 1;
                status.scratch_bytes_peak = scratch.used_bytes();
                status.last_heartbeat_ms = now_ms();
                write_json_atomic(status_path, status)?;
            }
            finish_and_publish(job_dir, spec, status, status_path, None)
        }
        WorkerMode::WaitForGate {
            gate_file,
            chunk_bytes,
        } => {
            while !gate_file.exists() {
                if is_cancelled(job_dir) {
                    status.state = JobState::Cancelled;
                    status.last_heartbeat_ms = now_ms();
                    write_json_atomic(status_path, status)?;
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(15));
            }
            if *chunk_bytes > 0 {
                let mut scratch =
                    ScratchBudget::new(&spec.scratch_dir, spec.scratch_allowance_bytes)?;
                let payload = vec![0x3Cu8; *chunk_bytes];
                scratch.write_chunk("chunk-0000.bin", &payload)?;
                status.chunks_completed = 1;
                status.scratch_bytes_peak = scratch.used_bytes();
                status.last_heartbeat_ms = now_ms();
                write_json_atomic(status_path, status)?;
            }
            finish_and_publish(job_dir, spec, status, status_path, None)
        }
        WorkerMode::Complete {
            delay_ms,
            chunks,
            chunk_bytes,
        } => {
            let mut scratch = ScratchBudget::new(&spec.scratch_dir, spec.scratch_allowance_bytes)?;
            let payload = vec![0x11u8; *chunk_bytes];
            for index in 0..*chunks {
                if is_cancelled(job_dir) {
                    status.state = JobState::Cancelled;
                    status.last_heartbeat_ms = now_ms();
                    write_json_atomic(status_path, status)?;
                    return Ok(());
                }
                if *delay_ms > 0 {
                    thread::sleep(Duration::from_millis(*delay_ms));
                }
                if *chunk_bytes > 0 {
                    scratch.write_chunk(&format!("chunk-{index:04}.bin"), &payload)?;
                }
                status.chunks_completed = index + 1;
                status.scratch_bytes_peak = scratch.used_bytes();
                status.last_heartbeat_ms = now_ms();
                write_json_atomic(status_path, status)?;
            }
            finish_and_publish(job_dir, spec, status, status_path, None)
        }
        WorkerMode::BakeLightmap {
            chunk_texels,
            chunk_delay_ms,
        } => execute_bake_lightmap(
            job_dir,
            spec,
            status,
            status_path,
            *chunk_texels,
            *chunk_delay_ms,
        ),
    }
}

fn execute_bake_lightmap(
    job_dir: &Path,
    spec: &JobSpec,
    status: &mut StatusFile,
    status_path: &Path,
    chunk_texels: u32,
    chunk_delay_ms: u64,
) -> Result<(), BakeError> {
    let manifest: SnapshotManifest = read_json(&spec.snapshot_manifest)?;
    let verified = read_and_verify_snapshot(&spec.store_root, &manifest)?;
    let scene_spec = BakeSceneSpec::from_metadata_bytes(&verified.metadata_bytes)?;
    let rev_hash = ContentHash::from_hex(&spec.lighting_revision)
        .ok_or(BakeError::InvalidInput("malformed job lighting revision"))?;

    // Build per-mesh BLASes, instance TLAS, light sources, coverage record, and reusable
    // traversal scratch ONCE per snapshot and reuse them across every chunk.
    let mut session = LightmapBakeSession::prepare(&scene_spec, &verified.files, rev_hash)?;
    let mut scratch = ScratchBudget::new(&spec.scratch_dir, spec.scratch_allowance_bytes)?;
    let step = chunk_texels.max(1) as usize;

    while !session.is_complete() {
        if is_cancelled(job_dir) {
            status.state = JobState::Cancelled;
            status.paused_for_foreground = false;
            status.last_heartbeat_ms = now_ms();
            write_json_atomic(status_path, status)?;
            return Ok(());
        }
        if is_superseded(spec)? {
            status.state = JobState::Superseded;
            status.paused_for_foreground = false;
            status.last_heartbeat_ms = now_ms();
            write_json_atomic(status_path, status)?;
            return Ok(());
        }

        // Yield at chunk boundaries whenever any foreground signal is active.
        while any_foreground_signal_active(&spec.store_root) {
            if is_cancelled(job_dir) {
                status.state = JobState::Cancelled;
                status.paused_for_foreground = false;
                status.last_heartbeat_ms = now_ms();
                write_json_atomic(status_path, status)?;
                return Ok(());
            }
            if !status.paused_for_foreground {
                status.paused_for_foreground = true;
                status.last_heartbeat_ms = now_ms();
                write_json_atomic(status_path, status)?;
            }
            thread::sleep(Duration::from_millis(15));
        }

        if status.paused_for_foreground {
            status.paused_for_foreground = false;
        }

        // Re-check supersession after resuming from a foreground pause before tracing more work.
        if is_superseded(spec)? {
            status.state = JobState::Superseded;
            status.paused_for_foreground = false;
            status.last_heartbeat_ms = now_ms();
            write_json_atomic(status_path, status)?;
            return Ok(());
        }

        let traced = session.trace_chunk(step);
        if traced == 0 {
            break;
        }

        let progress_payload = format!(
            "{{\"completed_texels\":{},\"total_texels\":{},\"rays_traced\":{}}}\n",
            session.completed_texels(),
            session.total_texels(),
            session.rays_traced(),
        );
        scratch.overwrite_file("chunk-progress.json", progress_payload.as_bytes())?;

        status.chunks_completed += 1;
        status.scratch_bytes_peak = status.scratch_bytes_peak.max(scratch.used_bytes());
        status.last_heartbeat_ms = now_ms();
        write_json_atomic(status_path, status)?;

        if chunk_delay_ms > 0 {
            thread::sleep(Duration::from_millis(chunk_delay_ms));
        }
    }

    // Final yield/cancel/supersede check before denoising and atomic publication.
    while any_foreground_signal_active(&spec.store_root) {
        if is_cancelled(job_dir) {
            status.state = JobState::Cancelled;
            status.paused_for_foreground = false;
            status.last_heartbeat_ms = now_ms();
            write_json_atomic(status_path, status)?;
            return Ok(());
        }
        if !status.paused_for_foreground {
            status.paused_for_foreground = true;
            status.last_heartbeat_ms = now_ms();
            write_json_atomic(status_path, status)?;
        }
        thread::sleep(Duration::from_millis(15));
    }
    status.paused_for_foreground = false;

    if is_cancelled(job_dir) {
        status.state = JobState::Cancelled;
        status.last_heartbeat_ms = now_ms();
        write_json_atomic(status_path, status)?;
        return Ok(());
    }
    if is_superseded(spec)? {
        status.state = JobState::Superseded;
        status.last_heartbeat_ms = now_ms();
        write_json_atomic(status_path, status)?;
        return Ok(());
    }

    let product = session.finish();
    let product_bytes = product.to_bytes()?;
    scratch.overwrite_file("staged-lightmap.bin", &product_bytes)?;
    status.scratch_bytes_peak = status.scratch_bytes_peak.max(scratch.used_bytes());
    finish_and_publish(job_dir, spec, status, status_path, Some(&product_bytes))
}

fn any_foreground_signal_active(store_root: &Path) -> bool {
    let dir = store_root.join("foreground-signals");
    ForegroundSignalKind::ALL
        .iter()
        .any(|kind| dir.join(format!("{}.active", kind.file_stem())).is_file())
}

fn finish_and_publish(
    job_dir: &Path,
    spec: &JobSpec,
    status: &mut StatusFile,
    status_path: &Path,
    lightmap_bytes: Option<&[u8]>,
) -> Result<(), BakeError> {
    if is_cancelled(job_dir) {
        status.state = JobState::Cancelled;
        status.last_heartbeat_ms = now_ms();
        write_json_atomic(status_path, status)?;
        return Ok(());
    }

    let manifest: SnapshotManifest = read_json(&spec.snapshot_manifest)?;
    let verified = read_and_verify_snapshot(&spec.store_root, &manifest)?;

    if is_superseded(spec)? {
        status.state = JobState::Superseded;
        status.last_heartbeat_ms = now_ms();
        write_json_atomic(status_path, status)?;
        return Ok(());
    }

    let tmp_dir = spec.store_root.join("products").join("tmp");
    fs::create_dir_all(&tmp_dir).map_err(|source| BakeError::io(&tmp_dir, source))?;
    let by_rev_dir = spec.store_root.join("products").join("by-revision");
    fs::create_dir_all(&by_rev_dir).map_err(|source| BakeError::io(&by_rev_dir, source))?;

    let lightmap_filename = lightmap_bytes.map(|_| format!("{}.lightmap", spec.lighting_revision));
    let mut staged_lightmap_tmp: Option<PathBuf> = None;
    if let (Some(bytes), Some(filename)) = (lightmap_bytes, lightmap_filename.as_ref()) {
        let lm_tmp = tmp_dir.join(format!(
            "{}-{}.lightmap.tmp",
            spec.job_id,
            std::process::id()
        ));
        fs::write(&lm_tmp, bytes).map_err(|source| BakeError::io(&lm_tmp, source))?;
        let _ = filename;
        staged_lightmap_tmp = Some(lm_tmp);
    }

    let published_at_ms = now_ms();
    let product = BakeProductRecord {
        scene_id: spec.scene_id.clone(),
        job_id: spec.job_id.clone(),
        lighting_revision: spec.lighting_revision.clone(),
        snapshot_read_digest: verified.read_digest.to_hex(),
        snapshot_file_hashes: manifest.files,
        chunks_completed: status.chunks_completed,
        published_at_ms,
        lightmap_product_file: lightmap_filename.clone(),
    };
    let product_bytes = serde_json::to_vec_pretty(&product)?;
    let product_hash = ContentHash::of(&product_bytes).to_hex();

    let tmp_path = tmp_dir.join(format!("{}-{}.bake.tmp", spec.job_id, std::process::id()));
    let final_path = by_rev_dir.join(format!("{}.bake", spec.lighting_revision));
    fs::write(&tmp_path, &product_bytes).map_err(|source| BakeError::io(&tmp_path, source))?;

    // Re-check supersession and cancellation right before atomic publication.
    if is_cancelled(job_dir) {
        drop(fs::remove_file(&tmp_path));
        if let Some(lm_tmp) = staged_lightmap_tmp {
            drop(fs::remove_file(&lm_tmp));
        }
        status.state = JobState::Cancelled;
        status.last_heartbeat_ms = now_ms();
        write_json_atomic(status_path, status)?;
        return Ok(());
    }
    if is_superseded(spec)? {
        drop(fs::remove_file(&tmp_path));
        if let Some(lm_tmp) = staged_lightmap_tmp {
            drop(fs::remove_file(&lm_tmp));
        }
        status.state = JobState::Superseded;
        status.last_heartbeat_ms = now_ms();
        write_json_atomic(status_path, status)?;
        return Ok(());
    }

    // Rename the binary lightmap payload into place BEFORE exposing `<rev>.bake` and `published.json`.
    if let (Some(lm_tmp), Some(filename)) = (staged_lightmap_tmp, lightmap_filename) {
        let lm_final = by_rev_dir.join(filename);
        fs::rename(&lm_tmp, &lm_final).map_err(|source| BakeError::io(&lm_final, source))?;
    }
    fs::rename(&tmp_path, &final_path).map_err(|source| BakeError::io(&final_path, source))?;

    let pointer = PublishedPointer {
        scene_id: spec.scene_id.clone(),
        job_id: spec.job_id.clone(),
        lighting_revision: spec.lighting_revision.clone(),
        product_hash: product_hash.clone(),
        published_at_ms,
    };
    let pointer_path = spec
        .store_root
        .join("scenes")
        .join(&spec.scene_id)
        .join("published.json");
    write_json_atomic(&pointer_path, &pointer)?;

    status.state = JobState::Completed;
    status.last_heartbeat_ms = now_ms();
    status.published_product_hash = Some(product_hash);
    write_json_atomic(status_path, status)?;
    Ok(())
}

fn is_cancelled(job_dir: &Path) -> bool {
    job_dir.join("cancel").is_file()
}

fn is_superseded(spec: &JobSpec) -> Result<bool, BakeError> {
    let latest_path = spec
        .store_root
        .join("scenes")
        .join(&spec.scene_id)
        .join("latest.json");
    let Some(latest) = read_json_optional::<SceneQueueState>(&latest_path)? else {
        return Ok(false);
    };
    Ok(latest.latest_revision != spec.lighting_revision)
}

/// Strictly enforced scratch directory byte budget.
struct ScratchBudget {
    dir: PathBuf,
    allowance_bytes: u64,
    used_bytes: u64,
}

impl ScratchBudget {
    fn new(dir: &Path, allowance_bytes: u64) -> Result<Self, BakeError> {
        fs::create_dir_all(dir).map_err(|source| BakeError::io(dir, source))?;
        let used_bytes = directory_bytes(dir)?;
        Ok(Self {
            dir: dir.to_path_buf(),
            allowance_bytes,
            used_bytes,
        })
    }

    fn used_bytes(&self) -> u64 {
        self.used_bytes
    }

    fn write_chunk(&mut self, name: &str, bytes: &[u8]) -> Result<(), BakeError> {
        let chunk_len = bytes.len() as u64;
        let attempted = self.used_bytes.saturating_add(chunk_len);
        if attempted > self.allowance_bytes {
            return Err(BakeError::ScratchAllowanceExceeded {
                allowance_bytes: self.allowance_bytes,
                attempted_bytes: attempted,
            });
        }
        let path = self.dir.join(name);
        fs::write(&path, bytes).map_err(|source| BakeError::io(&path, source))?;
        self.used_bytes = attempted;
        Ok(())
    }

    fn overwrite_file(&mut self, name: &str, bytes: &[u8]) -> Result<(), BakeError> {
        let path = self.dir.join(name);
        let prev_len = fs::metadata(&path).map_or(0, |m| m.len());
        let new_len = bytes.len() as u64;
        let attempted = self
            .used_bytes
            .saturating_sub(prev_len)
            .saturating_add(new_len);
        if attempted > self.allowance_bytes {
            return Err(BakeError::ScratchAllowanceExceeded {
                allowance_bytes: self.allowance_bytes,
                attempted_bytes: attempted,
            });
        }
        fs::write(&path, bytes).map_err(|source| BakeError::io(&path, source))?;
        self.used_bytes = attempted;
        Ok(())
    }
}

/// Recursively sum the byte lengths of regular files inside `dir`.
///
/// # Errors
/// Returns an I/O error if reading directory entries or file metadata fails.
pub fn directory_bytes(dir: &Path) -> Result<u64, BakeError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(source) => return Err(BakeError::io(dir, source)),
    };
    let mut total = 0u64;
    for entry in entries {
        let entry = entry.map_err(|source| BakeError::io(dir, source))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|source| BakeError::io(&path, source))?;
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        } else if meta.is_dir() {
            total = total.saturating_add(directory_bytes(&path)?);
        }
    }
    Ok(total)
}
