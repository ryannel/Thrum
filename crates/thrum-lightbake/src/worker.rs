//! Out-of-process bake worker execution with bounded scratch and atomic product publication.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use thrum_asset::ContentHash;

use crate::BakeError;
use crate::atomic::{now_ms, read_json, read_json_optional, write_atomic, write_json_atomic};
use crate::job::{
    BakeProductRecord, FailureReason, JobSpec, JobState, PublishedPointer, SceneQueueState,
    StatusFile, WorkerMode,
};
use crate::process::lower_current_process_priority;
use crate::snapshot::{SnapshotManifest, read_and_verify_snapshot};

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
            // If all chunks somehow fit under the allowance, still complete cleanly.
            finish_and_publish(job_dir, spec, status, status_path)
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
            finish_and_publish(job_dir, spec, status, status_path)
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
            finish_and_publish(job_dir, spec, status, status_path)
        }
    }
}

fn finish_and_publish(
    job_dir: &Path,
    spec: &JobSpec,
    status: &mut StatusFile,
    status_path: &Path,
) -> Result<(), BakeError> {
    if is_cancelled(job_dir) {
        status.state = JobState::Cancelled;
        status.last_heartbeat_ms = now_ms();
        write_json_atomic(status_path, status)?;
        return Ok(());
    }

    let manifest: SnapshotManifest = read_json(&spec.snapshot_manifest)?;
    let (read_digest, _) = read_and_verify_snapshot(&spec.store_root, &manifest)?;

    if is_superseded(spec)? {
        status.state = JobState::Superseded;
        status.last_heartbeat_ms = now_ms();
        write_json_atomic(status_path, status)?;
        return Ok(());
    }

    let published_at_ms = now_ms();
    let product = BakeProductRecord {
        scene_id: spec.scene_id.clone(),
        job_id: spec.job_id.clone(),
        lighting_revision: spec.lighting_revision.clone(),
        snapshot_read_digest: read_digest.to_hex(),
        snapshot_file_hashes: manifest.files,
        chunks_completed: status.chunks_completed,
        published_at_ms,
    };
    let product_bytes = serde_json::to_vec_pretty(&product)?;
    let product_hash = ContentHash::of(&product_bytes).to_hex();

    // Stage into products/tmp and atomically rename into products/by-revision/<rev>.bake.
    let tmp_dir = spec.store_root.join("products").join("tmp");
    fs::create_dir_all(&tmp_dir).map_err(|source| BakeError::io(&tmp_dir, source))?;
    let by_rev_dir = spec.store_root.join("products").join("by-revision");
    fs::create_dir_all(&by_rev_dir).map_err(|source| BakeError::io(&by_rev_dir, source))?;

    let tmp_path = tmp_dir.join(format!("{}-{}.bake.tmp", spec.job_id, std::process::id()));
    let final_path = by_rev_dir.join(format!("{}.bake", spec.lighting_revision));
    fs::write(&tmp_path, &product_bytes).map_err(|source| BakeError::io(&tmp_path, source))?;

    // Re-check supersession and cancellation right before atomic publication.
    if is_cancelled(job_dir) {
        drop(fs::remove_file(&tmp_path));
        status.state = JobState::Cancelled;
        status.last_heartbeat_ms = now_ms();
        write_json_atomic(status_path, status)?;
        return Ok(());
    }
    if is_superseded(spec)? {
        drop(fs::remove_file(&tmp_path));
        status.state = JobState::Superseded;
        status.last_heartbeat_ms = now_ms();
        write_json_atomic(status_path, status)?;
        return Ok(());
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
}

/// Sum the byte lengths of regular files inside `dir`.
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
        let meta = entry
            .metadata()
            .map_err(|source| BakeError::io(entry.path(), source))?;
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        }
    }
    Ok(total)
}
