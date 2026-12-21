//! WP1.1 CPU tests for out-of-process bake job isolation, failure handling, supersession,
//! single-running/single-pending queue discipline, and immutable scene snapshots.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use thrum_asset::ContentHash;
use thrum_lightbake::{
    BakeConfig, BakeError, BakeRequest, BakeService, ExitOutcome, FailureReason, JobRef, JobState,
    JobStatus, SceneInput, WorkerMode, directory_bytes,
};

static SCRATCH_ID: AtomicU64 = AtomicU64::new(1);

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Self {
        let id = SCRATCH_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "thrum-lightbake-test-{label}-{}-{id}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&path));
        fs::create_dir_all(&path).expect("create test scratch dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.path));
    }
}

fn test_service(root: &Path) -> BakeService {
    BakeService::new(BakeConfig {
        store_root: root.join("bake-store"),
        worker_binary: PathBuf::from(env!("CARGO_BIN_EXE_thrum-lightbake-worker")),
        default_scratch_allowance_bytes: 64 * 1024,
        default_chunk_bytes: 4096,
    })
    .expect("construct bake service")
}

fn wait_for_status(
    service: &BakeService,
    job: &JobRef,
    timeout: Duration,
    predicate: impl Fn(&JobStatus) -> bool,
) -> JobStatus {
    thrum_test_support::wait::until(
        &format!("timed out waiting for job {} state", job.job_id),
        timeout,
        || {
            let status = service.status(job).expect("read job status");
            predicate(&status).then_some(status)
        },
    )
}

#[cfg(unix)]
fn is_pid_alive(pid: u32) -> bool {
    let Ok(raw_pid) = i32::try_from(pid) else {
        return false;
    };
    let mut status: libc::c_int = 0;
    #[expect(
        unsafe_code,
        reason = "test verifies worker process termination via non-blocking waitpid and kill(pid, 0)"
    )]
    // SAFETY: `status` is a valid writable c_int and signal 0 only probes process existence.
    let waited = unsafe { libc::waitpid(raw_pid, &raw mut status, libc::WNOHANG) };
    if waited == raw_pid {
        return false;
    }
    if waited == 0 {
        return true;
    }
    #[expect(
        unsafe_code,
        reason = "test probes whether a non-child worker process is still present"
    )]
    // SAFETY: signal 0 delivers no signal.
    let res = unsafe { libc::kill(raw_pid, 0) };
    if res == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(not(unix))]
fn is_pid_alive(_pid: u32) -> bool {
    false
}

#[test]
fn request_returns_reference_immediately_without_waiting_for_worker() {
    let dir = TestDir::new("request-immediate");
    let service = test_service(dir.path());
    let gate = dir.path().join("release.gate");

    let start = Instant::now();
    let job = service
        .request(BakeRequest {
            input: SceneInput::new("gallery", "wp1-v1").with_metadata(b"rev-1"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::WaitForGate {
                gate_file: gate.clone(),
                chunk_bytes: 256,
            },
        })
        .expect("request bake job");
    let elapsed = start.elapsed();

    assert!(
        elapsed < Duration::from_secs(2),
        "request took too long: {elapsed:?}"
    );
    assert!(job.worker_pid.is_some(), "first job must start a worker");

    let status = service.status(&job).expect("read initial status");
    assert_eq!(status.state, JobState::Running);
    assert_eq!(
        status.chunks_completed, 0,
        "worker has done no work while gated"
    );
    assert!(
        service
            .current_product("gallery")
            .expect("read product")
            .is_none(),
        "no product may exist before worker completes"
    );

    service.cancel(&job).expect("cancel gated worker");
    drop(wait_for_status(
        &service,
        &job,
        Duration::from_secs(5),
        |s| s.state != JobState::Running,
    ));
}

#[test]
fn stalled_worker_reports_heartbeat_age_and_cancel_removes_worker_within_five_seconds() {
    let dir = TestDir::new("stall-cancel");
    let service = test_service(dir.path());

    let job = service
        .request(BakeRequest {
            input: SceneInput::new("gallery", "wp1-v1").with_metadata(b"stall-rev"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::Stall,
        })
        .expect("request stalled job");
    let pid = job.worker_pid.expect("stalled worker pid");

    let running = wait_for_status(&service, &job, Duration::from_secs(2), |s| {
        s.state == JobState::Running && s.last_heartbeat_age_ms >= 80
    });
    assert_eq!(running.state, JobState::Running);
    assert!(
        running.last_heartbeat_age_ms >= 80,
        "expected growing heartbeat age, got {} ms",
        running.last_heartbeat_age_ms
    );

    let cancel_start = Instant::now();
    service.cancel(&job).expect("cancel stalled job");
    let cancel_elapsed = cancel_start.elapsed();
    assert!(
        cancel_elapsed < Duration::from_millis(500),
        "cancel must return at once, took {cancel_elapsed:?}"
    );

    thrum_test_support::wait::until(
        &format!("stalled worker pid {pid} was not gone within 5 seconds of cancel"),
        Duration::from_secs(5),
        || (!is_pid_alive(pid)).then_some(()),
    );
}

#[test]
fn crashed_worker_reports_failure_with_exit_and_exposes_no_product() {
    let dir = TestDir::new("crash");
    let service = test_service(dir.path());

    let job = service
        .request(BakeRequest {
            input: SceneInput::new("tavern", "wp1-v1").with_metadata(b"crash-rev"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::Crash {
                exit_code: 42,
                write_partial_scratch: true,
            },
        })
        .expect("request crashing job");

    let status = wait_for_status(&service, &job, Duration::from_secs(5), |s| {
        s.state != JobState::Running
    });
    assert_eq!(status.state, JobState::Failed);
    assert_eq!(
        status.failure_reason,
        Some(FailureReason::WorkerCrashed {
            exit: ExitOutcome::Code(42),
        })
    );
    assert!(status.published_product_hash.is_none());

    let rev = job.revision_hash().expect("revision hash");
    assert!(
        service
            .product_for_revision(rev)
            .expect("read by revision")
            .is_none(),
        "crashed worker must not expose any product by revision"
    );
    assert!(
        service
            .current_product("tavern")
            .expect("read current product")
            .is_none(),
        "crashed worker must not expose any current product"
    );
}

#[test]
fn scratch_allowance_exhaustion_fails_with_reason_and_bounds_scratch_size() {
    let dir = TestDir::new("scratch-limit");
    let service = test_service(dir.path());
    let allowance = 10_000_u64;
    let chunk_bytes = 4_096_usize;

    let job = service
        .request(BakeRequest {
            input: SceneInput::new("village", "wp1-v1").with_metadata(b"scratch-rev"),
            scratch_allowance_bytes: Some(allowance),
            worker_mode: WorkerMode::ExceedScratch {
                chunk_bytes,
                chunks: 6,
            },
        })
        .expect("request scratch-overflow job");

    let status = wait_for_status(&service, &job, Duration::from_secs(5), |s| {
        s.state != JobState::Running
    });
    assert_eq!(status.state, JobState::Failed);
    assert_eq!(
        status.failure_reason,
        Some(FailureReason::ScratchAllowanceExceeded {
            allowance_bytes: allowance,
            attempted_bytes: 3 * (chunk_bytes as u64),
        })
    );

    let scratch_dir = service.job_dir(&job.job_id).join("scratch");
    let used = directory_bytes(&scratch_dir).expect("measure scratch bytes");
    assert!(
        used <= allowance + (chunk_bytes as u64),
        "scratch folder held {used} bytes, exceeding allowance ({allowance}) + one chunk ({chunk_bytes})"
    );
    assert!(
        service
            .current_product("village")
            .expect("read current product")
            .is_none(),
        "failed scratch job must not publish a product"
    );
}

#[test]
fn superseded_revision_is_not_published_as_current_and_refused_at_activation() {
    let dir = TestDir::new("superseded");
    let service = test_service(dir.path());
    let gate = dir.path().join("job1.gate");

    // First, also verify a previously published product for rev0 is refused at activation once rev1 replaces it.
    let job0 = service
        .request(BakeRequest {
            input: SceneInput::new("gallery", "wp1-v1").with_metadata(b"rev-0"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::Complete {
                delay_ms: 0,
                chunks: 1,
                chunk_bytes: 128,
            },
        })
        .expect("request rev0");
    let status0 = wait_for_status(&service, &job0, Duration::from_secs(5), |s| {
        s.state != JobState::Running
    });
    assert_eq!(status0.state, JobState::Completed);
    let rev0 = job0.revision_hash().expect("rev0 hash");
    assert!(
        service.activate("gallery", rev0, rev0).is_ok(),
        "matching current product activates cleanly"
    );

    // Now start gated job1 for rev1, then supersede it with job2 for rev2 before job1 finishes.
    let job1 = service
        .request(BakeRequest {
            input: SceneInput::new("gallery", "wp1-v1").with_metadata(b"rev-1"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::WaitForGate {
                gate_file: gate.clone(),
                chunk_bytes: 128,
            },
        })
        .expect("request rev1");
    let rev1 = job1.revision_hash().expect("rev1 hash");

    let job2 = service
        .request(BakeRequest {
            input: SceneInput::new("gallery", "wp1-v1").with_metadata(b"rev-2"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::Complete {
                delay_ms: 0,
                chunks: 1,
                chunk_bytes: 128,
            },
        })
        .expect("request rev2");
    let rev2 = job2.revision_hash().expect("rev2 hash");
    assert_ne!(rev1, rev2);

    // Release job1 now that rev2 is the latest request.
    fs::write(&gate, b"go").expect("release job1 gate");
    let status1 = wait_for_status(&service, &job1, Duration::from_secs(5), |s| {
        s.state != JobState::Running
    });
    assert_eq!(
        status1.state,
        JobState::Superseded,
        "superseded job must not publish as current"
    );
    assert!(
        service
            .current_product("gallery")
            .expect("read current product")
            .is_none(),
        "rev1 must not be published as current when rev2 replaced it"
    );

    // Refused again at activation: both stale rev0 (even though on disk) and superseded rev1.
    let err_rev1 = service
        .activate("gallery", rev2, rev1)
        .expect_err("stale rev1 must be refused at activation");
    assert!(
        matches!(err_rev1, BakeError::RevisionMismatch { .. }),
        "expected RevisionMismatch, got {err_rev1:?}"
    );
    let err_rev0_latest = service
        .activate("gallery", rev0, rev0)
        .expect_err("previously published rev0 must be refused once rev2 is latest");
    assert!(
        matches!(err_rev0_latest, BakeError::RevisionMismatch { .. }),
        "expected RevisionMismatch, got {err_rev0_latest:?}"
    );
}

#[test]
fn five_requests_while_running_leave_one_running_and_one_pending_newest() {
    let dir = TestDir::new("queue-five");
    let service = test_service(dir.path());
    let gate = dir.path().join("running.gate");

    let running = service
        .request(BakeRequest {
            input: SceneInput::new("gallery", "wp1-v1").with_metadata(b"rev-0"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::WaitForGate {
                gate_file: gate.clone(),
                chunk_bytes: 64,
            },
        })
        .expect("start running job");
    assert!(running.worker_pid.is_some());

    let mut queued = Vec::new();
    for rev in 1..=5 {
        let job = service
            .request(BakeRequest {
                input: SceneInput::new("gallery", "wp1-v1")
                    .with_metadata(format!("rev-{rev}").into_bytes()),
                scratch_allowance_bytes: None,
                worker_mode: WorkerMode::Complete {
                    delay_ms: 0,
                    chunks: 1,
                    chunk_bytes: 64,
                },
            })
            .expect("enqueue revision");
        assert!(
            job.worker_pid.is_none(),
            "queued request must not spawn a second worker while one runs"
        );
        queued.push(job);
    }

    let queue = service
        .scene_queue("gallery")
        .expect("read queue")
        .expect("queue exists");
    let active = queue.running.expect("one running job");
    let pending = queue.pending.expect("one pending job");
    assert_eq!(active.job_id, running.job_id);
    assert_eq!(pending.job_id, queued[4].job_id);
    assert_eq!(pending.lighting_revision, queued[4].lighting_revision);
    assert_eq!(queue.latest_revision, queued[4].lighting_revision);

    for older in &queued[..4] {
        assert_eq!(
            service.status(older).expect("older status").state,
            JobState::Superseded,
            "replaced pending request {} must be marked superseded",
            older.job_id
        );
    }
    assert_eq!(
        service.status(&queued[4]).expect("newest status").state,
        JobState::Pending
    );

    service.cancel(&running).expect("cancel running job");
    drop(wait_for_status(
        &service,
        &running,
        Duration::from_secs(5),
        |s| s.state != JobState::Running,
    ));
}

#[test]
fn worker_reads_snapshot_bytes_after_source_files_are_edited() {
    let dir = TestDir::new("snapshot-isolation");
    let service = test_service(dir.path());
    let src = dir.path().join("scene-src");
    fs::create_dir_all(&src).expect("create scene source dir");

    let mesh_path = src.join("room.gltf");
    let mat_path = src.join("wall.ron");
    let original_mesh = b"mesh-bytes-original-v1";
    let original_mat = b"material-bytes-original-v1";
    fs::write(&mesh_path, original_mesh).expect("write mesh v1");
    fs::write(&mat_path, original_mat).expect("write mat v1");

    let gate = dir.path().join("snapshot.gate");
    let job = service
        .request(BakeRequest {
            input: SceneInput::new("gallery", "wp1-v1")
                .with_source_file("meshes/room.gltf", &mesh_path)
                .with_source_file("materials/wall.ron", &mat_path)
                .with_metadata(b"snapshot-meta-v1"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::WaitForGate {
                gate_file: gate.clone(),
                chunk_bytes: 128,
            },
        })
        .expect("request snapshot job");

    // Edit the original source files BEFORE releasing the worker to read the snapshot.
    fs::write(&mesh_path, b"mesh-bytes-EDITED-v2").expect("edit mesh v2");
    fs::write(&mat_path, b"material-bytes-EDITED-v2").expect("edit mat v2");

    fs::write(&gate, b"go").expect("release snapshot gate");
    let status = wait_for_status(&service, &job, Duration::from_secs(5), |s| {
        s.state != JobState::Running
    });
    assert_eq!(status.state, JobState::Completed);

    let rev = job.revision_hash().expect("revision hash");
    let product = service
        .activate("gallery", rev, rev)
        .expect("activate completed snapshot product");
    assert_eq!(
        product
            .snapshot_file_hashes
            .get("meshes/room.gltf")
            .map(String::as_str),
        Some(ContentHash::of(original_mesh).to_hex().as_str()),
        "worker must read original snapshotted mesh bytes, not edited source"
    );
    assert_eq!(
        product
            .snapshot_file_hashes
            .get("materials/wall.ron")
            .map(String::as_str),
        Some(ContentHash::of(original_mat).to_hex().as_str()),
        "worker must read original snapshotted material bytes, not edited source"
    );
}
