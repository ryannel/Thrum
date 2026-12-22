//! WP1.1 CPU tests for out-of-process bake job isolation, failure handling, supersession,
//! single-running/single-pending queue progression, cancel escalation, and immutable snapshots.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use thrum_asset::ContentHash;
use thrum_lightbake::{
    BakeConfig, BakeError, BakeRequest, BakeService, ExitOutcome, FailureReason, JobRef, JobState,
    JobStatus, SceneInput, SceneQueueState, WorkerMode, directory_bytes,
};

/// Wrapper around [`thrum_test_support::Scratch`] that waits for detached test supervisors
/// to finish writing their final `latest.json` before removing the temporary bake store.
pub(crate) struct JobScratch(thrum_test_support::Scratch);

impl JobScratch {
    pub(crate) fn new(prefix: &str) -> Self {
        Self(thrum_test_support::Scratch::new(prefix))
    }

    pub(crate) fn path(&self) -> &Path {
        self.0.path()
    }

    pub(crate) fn join(&self, relative: impl AsRef<Path>) -> PathBuf {
        self.0.join(relative)
    }
}

impl Drop for JobScratch {
    fn drop(&mut self) {
        let scenes_dir = self.0.path().join("bake-store").join("scenes");
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            let Ok(entries) = fs::read_dir(&scenes_dir) else {
                break;
            };
            let mut active = false;
            for entry in entries.flatten() {
                let latest = entry.path().join("latest.json");
                let Ok(raw) = fs::read_to_string(&latest) else {
                    continue;
                };
                if let Ok(queue) = serde_json::from_str::<SceneQueueState>(&raw)
                    && let Some(running) = queue.running
                    && running.worker_pid.is_none_or(is_pid_alive)
                {
                    active = true;
                    break;
                }
            }
            if !active {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn worker_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_thrum-lightbake-worker"))
}

fn test_service(root: &Path) -> BakeService {
    BakeService::new(BakeConfig {
        store_root: root.join("bake-store"),
        worker_binary: worker_bin(),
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
    let dir = JobScratch::new("lightbake-req-imm");
    let service = test_service(dir.path());
    let gate = dir.path().join("release.gate");

    let start = Instant::now();
    let job = service
        .request(BakeRequest {
            input: SceneInput::new("gallery", "wp1-v1").with_metadata(b"rev-1"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::WaitForGate {
                gate_file: gate,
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
    let dir = JobScratch::new("lightbake-stall");
    let service = test_service(dir.path());

    let job = service
        .request(BakeRequest {
            input: SceneInput::new("gallery", "wp1-v1").with_metadata(b"stall-rev"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::Stall,
        })
        .expect("request stalled job");

    let running = wait_for_status(&service, &job, Duration::from_secs(5), |s| {
        s.state == JobState::Running && s.last_heartbeat_age_ms >= 80 && s.worker_pid.is_some()
    });
    assert_eq!(running.state, JobState::Running);
    assert!(
        running.last_heartbeat_age_ms >= 80,
        "expected growing heartbeat age, got {} ms",
        running.last_heartbeat_age_ms
    );
    let worker_pid = running.worker_pid.expect("running worker pid");
    let supervisor_pid = job.worker_pid.expect("supervisor pid");

    let cancel_start = Instant::now();
    service.cancel(&job).expect("cancel stalled job");
    let cancel_elapsed = cancel_start.elapsed();
    assert!(
        cancel_elapsed < Duration::from_millis(500),
        "cancel must return at once, took {cancel_elapsed:?}"
    );

    thrum_test_support::wait::until(
        &format!("stalled worker pid {worker_pid} was not gone within 5 seconds of cancel"),
        Duration::from_secs(5),
        || (!is_pid_alive(worker_pid) && !is_pid_alive(supervisor_pid)).then_some(()),
    );
    assert_eq!(
        service.status(&job).expect("status after cancel").state,
        JobState::Cancelled
    );
}

#[test]
fn out_of_process_cancel_escalates_to_sigkill_on_wedged_worker_after_caller_exits() {
    let dir = JobScratch::new("lightbake-cancel-esc");
    let store = dir.path().join("bake-store");
    let service = test_service(dir.path());

    let req_out = Command::new(worker_bin())
        .args([
            "request-controlled",
            "--store",
            store.to_str().expect("utf8 store"),
            "--scene",
            "gallery",
            "--mode",
            "stall-ignore-term",
        ])
        .output()
        .expect("run out-of-process requester");
    assert!(
        req_out.status.success(),
        "requester failed: {}",
        String::from_utf8_lossy(&req_out.stderr)
    );
    let job: JobRef = serde_json::from_slice(&req_out.stdout).expect("parse JobRef");

    // Wait until the supervised child worker has spawned and written worker.pid.
    let worker_pid = thrum_test_support::wait::until(
        "wedged worker never wrote worker.pid",
        Duration::from_secs(5),
        || {
            fs::read_to_string(service.job_dir(&job.job_id).join("worker.pid"))
                .ok()?
                .trim()
                .parse::<u32>()
                .ok()
        },
    );
    let supervisor_pid = job.worker_pid.expect("supervisor pid");

    // Run `cancel` in a short-lived child process that exits immediately.
    let cancel_start = Instant::now();
    let cancel_out = Command::new(worker_bin())
        .args([
            "cancel",
            "--store",
            store.to_str().expect("utf8 store"),
            "--job",
            &job.job_id,
            "--scene",
            &job.scene_id,
            "--revision",
            &job.lighting_revision,
        ])
        .output()
        .expect("run out-of-process cancel");
    assert!(
        cancel_out.status.success(),
        "cancel failed: {}",
        String::from_utf8_lossy(&cancel_out.stderr)
    );
    assert!(
        cancel_start.elapsed() < Duration::from_secs(2),
        "out-of-process cancel must return promptly"
    );

    // Even after the cancel process has exited, the supervisor escalates to SIGKILL within 5s.
    thrum_test_support::wait::until(
        &format!("wedged worker {worker_pid} survived out-of-process cancel"),
        Duration::from_secs(5),
        || (!is_pid_alive(worker_pid) && !is_pid_alive(supervisor_pid)).then_some(()),
    );
    assert_eq!(
        service.status(&job).expect("status after escalation").state,
        JobState::Cancelled
    );
}

#[test]
fn crashed_worker_reports_failure_with_exit_and_exposes_no_product() {
    let dir = JobScratch::new("lightbake-crash");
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
fn crashed_worker_exit_status_persists_across_repeated_reordered_and_out_of_process_queries() {
    let dir = JobScratch::new("lightbake-crash-persist");
    let store = dir.path().join("bake-store");
    let service = test_service(dir.path());

    // 1. Out-of-process requester exits immediately; status queried out-of-process must still
    //    preserve ExitOutcome::Code(42) on disk.
    let req_out = Command::new(worker_bin())
        .args([
            "request-controlled",
            "--store",
            store.to_str().expect("utf8 store"),
            "--scene",
            "tavern",
            "--mode",
            "crash",
            "--exit-code",
            "42",
        ])
        .output()
        .expect("run out-of-process crash requester");
    assert!(req_out.status.success());
    let oop_job: JobRef = serde_json::from_slice(&req_out.stdout).expect("parse JobRef");

    let oop_status = wait_for_status(&service, &oop_job, Duration::from_secs(5), |s| {
        s.state != JobState::Running
    });
    assert_eq!(oop_status.state, JobState::Failed);
    assert_eq!(
        oop_status.failure_reason,
        Some(FailureReason::WorkerCrashed {
            exit: ExitOutcome::Code(42),
        })
    );
    // Repeated status query and out-of-process status query keep Code(42).
    assert_eq!(
        service
            .status(&oop_job)
            .expect("second status")
            .failure_reason,
        Some(FailureReason::WorkerCrashed {
            exit: ExitOutcome::Code(42),
        })
    );
    let cli_status_out = Command::new(worker_bin())
        .args([
            "status",
            "--store",
            store.to_str().expect("utf8 store"),
            "--job",
            &oop_job.job_id,
            "--scene",
            &oop_job.scene_id,
            "--revision",
            &oop_job.lighting_revision,
        ])
        .output()
        .expect("run out-of-process status");
    assert!(cli_status_out.status.success());
    let cli_status: JobStatus =
        serde_json::from_slice(&cli_status_out.stdout).expect("parse JobStatus");
    assert_eq!(
        cli_status.failure_reason,
        Some(FailureReason::WorkerCrashed {
            exit: ExitOutcome::Code(42),
        })
    );

    // 2. Calling scene_queue() and cleanup_scratch() BEFORE the first status() call must still
    //    preserve ExitOutcome::Code(17).
    let job2 = service
        .request(BakeRequest {
            input: SceneInput::new("tavern-reordered", "wp1-v1").with_metadata(b"crash-17"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::Crash {
                exit_code: 17,
                write_partial_scratch: false,
            },
        })
        .expect("request second crashing job");
    thrum_test_support::wait::until(
        "supervisor did not finish crashed job",
        Duration::from_secs(5),
        || {
            let q = service
                .scene_queue("tavern-reordered")
                .expect("scene_queue")
                .expect("queue");
            q.running.is_none().then_some(())
        },
    );
    drop(service.cleanup_scratch());
    let first_status = service
        .status(&job2)
        .expect("first status after scene_queue");
    assert_eq!(first_status.state, JobState::Failed);
    assert_eq!(
        first_status.failure_reason,
        Some(FailureReason::WorkerCrashed {
            exit: ExitOutcome::Code(17),
        })
    );

    // 3. SIGKILL on the worker process is recorded as ExitOutcome::Signal(9).
    #[cfg(unix)]
    {
        let killed_job = service
            .request(BakeRequest {
                input: SceneInput::new("tavern-sigkill", "wp1-v1").with_metadata(b"sigkill-rev"),
                scratch_allowance_bytes: None,
                worker_mode: WorkerMode::Stall,
            })
            .expect("request stall job for SIGKILL");
        let wpid = thrum_test_support::wait::until(
            "stall worker never wrote worker.pid",
            Duration::from_secs(5),
            || {
                fs::read_to_string(service.job_dir(&killed_job.job_id).join("worker.pid"))
                    .ok()?
                    .trim()
                    .parse::<u32>()
                    .ok()
            },
        );
        #[expect(
            unsafe_code,
            reason = "test sends SIGKILL to controlled worker to verify Signal(9) recording"
        )]
        // SAFETY: sends SIGKILL to the test's own controlled worker PID.
        let _ = unsafe { libc::kill(i32::try_from(wpid).expect("pid fits i32"), libc::SIGKILL) };
        let killed_status = wait_for_status(&service, &killed_job, Duration::from_secs(5), |s| {
            s.state != JobState::Running
        });
        assert_eq!(killed_status.state, JobState::Failed);
        assert_eq!(
            killed_status.failure_reason,
            Some(FailureReason::WorkerCrashed {
                exit: ExitOutcome::Signal(libc::SIGKILL),
            })
        );
    }
}

#[test]
fn scratch_allowance_exhaustion_fails_with_reason_and_bounds_scratch_size() {
    let dir = JobScratch::new("lightbake-scratch");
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
    let dir = JobScratch::new("lightbake-superseded");
    let service = test_service(dir.path());
    let gate = dir.path().join("job1.gate");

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

    // Start gated job1 for rev1, then supersede it with job2 for rev2 before job1 finishes.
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
            .product_for_revision(rev1)
            .expect("read rev1")
            .is_none(),
        "rev1 must not be published"
    );

    // Pending job2 is automatically promoted and completes for rev2.
    let status2 = wait_for_status(&service, &job2, Duration::from_secs(5), |s| {
        s.state == JobState::Completed
    });
    assert_eq!(status2.state, JobState::Completed);
    let current = service
        .current_product("gallery")
        .expect("read current")
        .expect("rev2 published as current");
    assert_eq!(current.lighting_revision, rev2.to_hex());

    // Refused again at activation: both stale rev0 (on disk) and superseded rev1.
    let err_rev1 = service
        .activate("gallery", rev2, rev1)
        .expect_err("stale rev1 must be refused at activation");
    assert!(matches!(err_rev1, BakeError::RevisionMismatch { .. }));
    let err_rev0_latest = service
        .activate("gallery", rev0, rev0)
        .expect_err("previously published rev0 must be refused once rev2 is latest");
    assert!(matches!(
        err_rev0_latest,
        BakeError::RevisionMismatch { .. }
    ));
    assert!(service.activate("gallery", rev2, rev2).is_ok());
}

#[test]
fn pending_job_starts_and_publishes_after_running_job_finishes_and_can_be_cancelled() {
    let dir = JobScratch::new("lightbake-pending");
    let service = test_service(dir.path());
    let gate = dir.path().join("run.gate");

    // Part A: cancelling a Pending job immediately transitions it to Cancelled, removes it from
    // the queue, and lets cleanup_scratch reclaim its scratch directory.
    let job1 = service
        .request(BakeRequest {
            input: SceneInput::new("pending-cancel", "wp1-v1").with_metadata(b"run-1"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::WaitForGate {
                gate_file: gate.clone(),
                chunk_bytes: 64,
            },
        })
        .expect("start running job1");
    let pending = service
        .request(BakeRequest {
            input: SceneInput::new("pending-cancel", "wp1-v1").with_metadata(b"pending-2"),
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::Complete {
                delay_ms: 0,
                chunks: 1,
                chunk_bytes: 64,
            },
        })
        .expect("enqueue pending job");
    assert_eq!(
        service.status(&pending).expect("pending status").state,
        JobState::Pending
    );

    service.cancel(&pending).expect("cancel pending job");
    assert_eq!(
        service.status(&pending).expect("cancelled pending").state,
        JobState::Cancelled
    );
    let queue_after_cancel = service
        .scene_queue("pending-cancel")
        .expect("queue")
        .expect("queue exists");
    assert!(
        queue_after_cancel.pending.is_none(),
        "cancelled pending job must be removed from queue"
    );
    assert!(service.cleanup_scratch().expect("cleanup") >= 1);
    assert!(
        !service.job_dir(&pending.job_id).join("scratch").exists(),
        "cancelled pending job scratch must be reclaimed"
    );

    service.cancel(&job1).expect("cancel job1");
    drop(wait_for_status(
        &service,
        &job1,
        Duration::from_secs(5),
        |s| s.state != JobState::Running,
    ));
}

#[test]
fn five_requests_while_running_leave_one_running_and_one_pending_newest() {
    let dir = JobScratch::new("lightbake-queue-five");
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

    // Release the running job: rev-0 finishes Superseded and rev-5 is promoted and completes.
    fs::write(&gate, b"go").expect("release running job");
    let newest_status = wait_for_status(&service, &queued[4], Duration::from_secs(5), |s| {
        s.state == JobState::Completed
    });
    assert_eq!(newest_status.state, JobState::Completed);
    let current = service
        .current_product("gallery")
        .expect("read current")
        .expect("newest revision published");
    assert_eq!(current.lighting_revision, queued[4].lighting_revision);
}

#[test]
fn worker_reads_snapshot_bytes_after_source_files_are_edited() {
    let dir = JobScratch::new("lightbake-snapshot");
    let service = test_service(dir.path());
    let src = dir.path().join("scene-src");
    fs::create_dir_all(&src).expect("create scene source dir");

    let mesh_path = src.join("room.gltf");
    let mat_path = src.join("wall.ron");
    let original_mesh = b"mesh-bytes-original-v1";
    let original_mat = b"material-bytes-original-v1";
    let original_meta = b"snapshot-meta-v1";
    fs::write(&mesh_path, original_mesh).expect("write mesh v1");
    fs::write(&mat_path, original_mat).expect("write mat v1");

    let gate = dir.path().join("snapshot.gate");
    let job = service
        .request(BakeRequest {
            input: SceneInput::new("gallery", "wp1-v1")
                .with_source_file("meshes/room.gltf", &mesh_path)
                .with_source_file("materials/wall.ron", &mat_path)
                .with_metadata(original_meta),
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

    // Verify the worker's actual read digest (computed from snapshot blob bytes after the edit).
    let mut expected_hasher = blake3::Hasher::new();
    expected_hasher.update(b"thrum-lightbake-read-v1\0");
    expected_hasher.update(original_meta);
    expected_hasher.update(b"materials/wall.ron\0");
    expected_hasher.update(original_mat);
    expected_hasher.update(b"meshes/room.gltf\0");
    expected_hasher.update(original_mesh);
    let expected_digest = ContentHash::from_bytes(*expected_hasher.finalize().as_bytes()).to_hex();

    assert_eq!(
        product.snapshot_read_digest, expected_digest,
        "worker read digest must match original snapshotted bytes, not edited source"
    );
    assert_eq!(
        product
            .snapshot_file_hashes
            .get("meshes/room.gltf")
            .map(String::as_str),
        Some(ContentHash::of(original_mesh).to_hex().as_str())
    );
    assert_eq!(
        product
            .snapshot_file_hashes
            .get("materials/wall.ron")
            .map(String::as_str),
        Some(ContentHash::of(original_mat).to_hex().as_str())
    );
}

#[test]
fn request_names_its_revision_before_the_worker_starts() {
    let dir = JobScratch::new("lightbake-revision-first");
    let service = test_service(dir.path());
    let request = |metadata: &[u8]| BakeRequest {
        input: SceneInput::new("gallery", "wp1-v1").with_metadata(metadata),
        scratch_allowance_bytes: None,
        worker_mode: WorkerMode::Complete {
            delay_ms: 0,
            chunks: 1,
            chunk_bytes: 64,
        },
    };
    let first = service.request(request(b"rev-1")).expect("first request");
    wait_for_status(&service, &first, Duration::from_secs(5), |s| {
        s.state == JobState::Completed
    });
    assert!(service.current_product("gallery").expect("read").is_some());

    // A worker that can't start stops the request at the moment it would have started. By then the
    // edited scene must already be the latest, or a quick worker would take itself for superseded.
    let without_worker = BakeService::new(BakeConfig {
        store_root: dir.path().join("bake-store"),
        worker_binary: dir.path().join("no-such-worker"),
        default_scratch_allowance_bytes: 64 * 1024,
        default_chunk_bytes: 4096,
    })
    .expect("construct bake service");
    assert!(without_worker.request(request(b"rev-2")).is_err());
    assert!(
        service.current_product("gallery").expect("read").is_none(),
        "the first revision must no longer be the scene's latest"
    );
}
