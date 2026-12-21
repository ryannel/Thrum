use std::{
    fmt,
    io::{BufRead as _, BufReader, Write as _},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use serde::{Serialize, de::DeserializeOwned};

use crate::{
    BatchResults, FailureKind, InfrastructureFailure, PlaytestError, Scenario, TrialResult,
    TrialStatus,
    worker::{WorkerRequest, WorkerResponse},
};

/// Handle to a live worker process, allowing a caller to inspect its PID or terminate it.
#[derive(Clone)]
pub struct WorkerHandle {
    pid: u32,
    child: Arc<Mutex<Child>>,
}

impl WorkerHandle {
    /// Operating-system process identifier of the worker.
    pub const fn pid(&self) -> u32 {
        self.pid
    }

    /// Terminate the worker process immediately.
    ///
    /// # Errors
    /// Returns an I/O error if the operating system refused to terminate the process.
    pub fn kill(&self) -> std::io::Result<()> {
        let mut child = self
            .child
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        child.kill()
    }
}

/// Callback invoked right after a scenario is dispatched to a worker process.
pub type DispatchObserver = Arc<dyn Fn(usize, &WorkerHandle) + Send + Sync>;

type ResultSlots<S, P, M> = Mutex<Vec<Option<TrialResult<S, P, M>>>>;

/// Settings for [`Runner`], which runs scenarios across worker processes of a headless game build.
#[derive(Clone)]
pub struct RunnerConfig {
    /// Path to the headless worker executable.
    pub worker_program: PathBuf,
    /// Arguments passed to each worker process before it reads scenarios from stdin.
    pub worker_args: Vec<String>,
    /// Number of concurrent worker processes to run.
    pub worker_count: usize,
    /// Optional per-trial timeout. A worker that exceeds this is killed and reported as timed out.
    pub trial_timeout: Option<Duration>,
    /// Optional hook invoked right after each scenario index is sent to its worker.
    pub on_dispatch: Option<DispatchObserver>,
}

impl fmt::Debug for RunnerConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunnerConfig")
            .field("worker_program", &self.worker_program)
            .field("worker_args", &self.worker_args)
            .field("worker_count", &self.worker_count)
            .field("trial_timeout", &self.trial_timeout)
            .field("on_dispatch", &self.on_dispatch.is_some())
            .finish()
    }
}

impl RunnerConfig {
    /// Build a runner configuration for `worker_program` with `worker_count` workers.
    pub fn new(worker_program: impl Into<PathBuf>, worker_count: usize) -> Self {
        Self {
            worker_program: worker_program.into(),
            worker_args: Vec::new(),
            worker_count,
            trial_timeout: None,
            on_dispatch: None,
        }
    }

    /// Set arguments passed to each worker process.
    #[must_use]
    pub fn with_args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.worker_args = args.into_iter().map(Into::into).collect();
        self
    }

    /// Set a per-trial timeout.
    #[must_use]
    pub const fn with_timeout(mut self, timeout: Duration) -> Self {
        self.trial_timeout = Some(timeout);
        self
    }

    /// Register a hook called immediately after a scenario is dispatched to a worker.
    #[must_use]
    pub fn with_dispatch_observer(mut self, observer: DispatchObserver) -> Self {
        self.on_dispatch = Some(observer);
        self
    }
}

/// Multi-worker coordinator that executes scenarios in isolated headless worker processes.
#[derive(Clone, Debug)]
pub struct Runner {
    config: RunnerConfig,
}

impl Runner {
    /// Validate configuration and construct a [`Runner`].
    ///
    /// # Errors
    /// Returns [`PlaytestError::InvalidConfig`] if `worker_count` is zero or the program path is empty.
    pub fn new(config: RunnerConfig) -> Result<Self, PlaytestError> {
        if config.worker_count == 0 {
            return Err(PlaytestError::InvalidConfig(
                "worker_count must be at least 1",
            ));
        }
        if config.worker_program.as_os_str().is_empty() {
            return Err(PlaytestError::InvalidConfig(
                "worker_program must not be empty",
            ));
        }
        Ok(Self { config })
    }

    /// Run a batch of scenarios across the configured worker processes.
    ///
    /// Results are keyed by scenario and returned in the caller's request order.
    /// If a worker is killed or times out on a scenario, that scenario is recorded as an
    /// infrastructure failure and the remaining scenarios continue on surviving or fresh workers.
    ///
    /// # Errors
    /// Returns [`PlaytestError`] if a scenario cannot be serialized or a worker process cannot be spawned.
    pub fn run_batch<S, P, M>(
        &self,
        scenarios: &[Scenario<S, P>],
    ) -> Result<BatchResults<S, P, M>, PlaytestError>
    where
        S: Clone + Serialize + Send + Sync,
        P: Clone + Serialize + Send + Sync,
        M: DeserializeOwned + Send,
    {
        if scenarios.is_empty() {
            return BatchResults::from_results(Vec::new());
        }

        let worker_slots = self.config.worker_count.min(scenarios.len());
        let next_index = AtomicUsize::new(0);
        let slots: ResultSlots<S, P, M> = Mutex::new((0..scenarios.len()).map(|_| None).collect());
        let fatal_error: Mutex<Option<PlaytestError>> = Mutex::new(None);

        thread::scope(|scope| {
            for _ in 0..worker_slots {
                let config = &self.config;
                let next_index = &next_index;
                let slots = &slots;
                let fatal_error = &fatal_error;
                scope.spawn(move || {
                    worker_loop(config, scenarios, next_index, slots, fatal_error);
                });
            }
        });

        if let Some(error) = fatal_error
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            return Err(error);
        }

        let collected = slots
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .into_iter()
            .enumerate()
            .map(|(index, entry)| {
                entry.unwrap_or_else(|| TrialResult {
                    scenario: scenarios[index].clone(),
                    status: TrialStatus::InfrastructureFailure(InfrastructureFailure {
                        kind: FailureKind::WorkerExited,
                        detail: "worker stopped before producing a result".to_owned(),
                    }),
                })
            })
            .collect();

        BatchResults::from_results(collected)
    }
}

struct LiveWorker {
    handle: WorkerHandle,
    stdin: ChildStdin,
    lines: mpsc::Receiver<std::io::Result<Option<String>>>,
    reader_thread: Option<thread::JoinHandle<()>>,
}

impl LiveWorker {
    fn spawn(config: &RunnerConfig) -> Result<Self, PlaytestError> {
        let mut child = Command::new(&config.worker_program)
            .args(&config.worker_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;

        let pid = child.id();
        let stdin = child
            .stdin
            .take()
            .ok_or(PlaytestError::InvalidConfig("worker stdin pipe missing"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or(PlaytestError::InvalidConfig("worker stdout pipe missing"))?;

        let (tx, rx) = mpsc::channel();
        let reader_thread = thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) => {
                        drop(tx.send(Ok(None)));
                        break;
                    }
                    Ok(_) => {
                        if tx.send(Ok(Some(line))).is_err() {
                            break;
                        }
                    }
                    Err(error) => {
                        drop(tx.send(Err(error)));
                        break;
                    }
                }
            }
        });

        Ok(Self {
            handle: WorkerHandle {
                pid,
                child: Arc::new(Mutex::new(child)),
            },
            stdin,
            lines: rx,
            reader_thread: Some(reader_thread),
        })
    }

    fn shutdown(mut self, force_kill: bool) -> String {
        drop(self.stdin);
        if force_kill {
            drop(self.handle.kill());
        }
        let status_text = {
            let mut child = self
                .handle
                .child
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match child.wait() {
                Ok(status) => status.to_string(),
                Err(error) => format!("wait error: {error}"),
            }
        };
        if let Some(handle) = self.reader_thread.take() {
            drop(handle.join());
        }
        status_text
    }
}

fn worker_loop<S, P, M>(
    config: &RunnerConfig,
    scenarios: &[Scenario<S, P>],
    next_index: &AtomicUsize,
    slots: &ResultSlots<S, P, M>,
    fatal_error: &Mutex<Option<PlaytestError>>,
) where
    S: Clone + Serialize,
    P: Clone + Serialize,
    M: DeserializeOwned,
{
    let mut live: Option<LiveWorker> = None;

    loop {
        if fatal_error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some()
        {
            break;
        }

        let index = next_index.fetch_add(1, Ordering::Relaxed);
        if index >= scenarios.len() {
            break;
        }
        let scenario = &scenarios[index];

        let mut worker = match live.take() {
            Some(worker) => worker,
            None => match LiveWorker::spawn(config) {
                Ok(worker) => worker,
                Err(error) => {
                    let mut guard = fatal_error
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if guard.is_none() {
                        *guard = Some(error);
                    }
                    break;
                }
            },
        };

        let request = WorkerRequest {
            id: index,
            scenario: scenario.clone(),
        };
        let encoded = match serde_json::to_string(&request) {
            Ok(encoded) => encoded,
            Err(error) => {
                let mut guard = fatal_error
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if guard.is_none() {
                    *guard = Some(PlaytestError::Codec(error));
                }
                drop(worker.shutdown(true));
                break;
            }
        };

        let write_result = worker
            .stdin
            .write_all(encoded.as_bytes())
            .and_then(|()| worker.stdin.write_all(b"\n"))
            .and_then(|()| worker.stdin.flush());

        if let Err(error) = write_result {
            let exit_detail = worker.shutdown(true);
            record_result(
                slots,
                index,
                scenario.clone(),
                TrialStatus::InfrastructureFailure(InfrastructureFailure {
                    kind: FailureKind::WorkerExited,
                    detail: format!("failed to send scenario to worker ({error}; {exit_detail})"),
                }),
            );
            continue;
        }

        if let Some(observer) = &config.on_dispatch {
            observer(index, &worker.handle);
        }

        let received = match config.trial_timeout {
            Some(timeout) => worker.lines.recv_timeout(timeout),
            None => worker
                .lines
                .recv()
                .map_err(|_| mpsc::RecvTimeoutError::Disconnected),
        };

        match received {
            Ok(Ok(Some(line))) => match serde_json::from_str::<WorkerResponse<M>>(line.trim()) {
                Ok(response) if response.id == index => {
                    record_result(slots, index, scenario.clone(), response.status);
                    live = Some(worker);
                }
                Ok(response) => {
                    drop(worker.shutdown(true));
                    record_result(
                        slots,
                        index,
                        scenario.clone(),
                        TrialStatus::InfrastructureFailure(InfrastructureFailure {
                            kind: FailureKind::ProtocolError,
                            detail: format!(
                                "worker replied for scenario {}, expected {index}",
                                response.id
                            ),
                        }),
                    );
                }
                Err(error) => {
                    drop(worker.shutdown(true));
                    record_result(
                        slots,
                        index,
                        scenario.clone(),
                        TrialStatus::InfrastructureFailure(InfrastructureFailure {
                            kind: FailureKind::ProtocolError,
                            detail: format!("malformed worker response: {error}"),
                        }),
                    );
                }
            },
            Ok(Ok(None)) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                let exit_detail = worker.shutdown(false);
                record_result(
                    slots,
                    index,
                    scenario.clone(),
                    TrialStatus::InfrastructureFailure(InfrastructureFailure {
                        kind: FailureKind::WorkerExited,
                        detail: format!("worker exited before completing scenario ({exit_detail})"),
                    }),
                );
            }
            Ok(Err(error)) => {
                let exit_detail = worker.shutdown(true);
                record_result(
                    slots,
                    index,
                    scenario.clone(),
                    TrialStatus::InfrastructureFailure(InfrastructureFailure {
                        kind: FailureKind::WorkerExited,
                        detail: format!("worker stdout error ({error}; {exit_detail})"),
                    }),
                );
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let exit_detail = worker.shutdown(true);
                record_result(
                    slots,
                    index,
                    scenario.clone(),
                    TrialStatus::InfrastructureFailure(InfrastructureFailure {
                        kind: FailureKind::TimedOut,
                        detail: format!("worker timed out and was terminated ({exit_detail})"),
                    }),
                );
            }
        }
    }

    if let Some(worker) = live {
        drop(worker.shutdown(false));
    }
}

fn record_result<S, P, M>(
    slots: &ResultSlots<S, P, M>,
    index: usize,
    scenario: Scenario<S, P>,
    status: TrialStatus<M>,
) {
    let mut guard = slots
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard[index] = Some(TrialResult { scenario, status });
}
