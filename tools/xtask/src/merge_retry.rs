//! The Mac merge's exact serial retry: a wall deadline and a per-case processor-time bound.

use std::{collections::HashMap, time::Duration};

#[cfg(any(target_os = "macos", test))]
use std::io;

#[cfg(target_os = "macos")]
use std::{
    io::Write,
    os::unix::process::{CommandExt as _, ExitStatusExt as _},
    process::Command,
    sync::{atomic::Ordering, mpsc},
    thread,
    time::Instant,
};

use crate::nextest::{EXTENDED_RETRY_LIMIT, FAST_TEST_LIMIT};

#[cfg(target_os = "macos")]
use crate::merge_capacity::{
    INTERRUPTED, case_name,
    process::{ChildGroup, case_error},
    trap_cancellation, weight,
};
const REPORT: &str = "thrum merge retry: ";

#[derive(Clone, Copy, Debug)]
pub(crate) struct Overlap {
    pub(crate) run: u32,
    pub(crate) worker: u32,
    pub(crate) elapsed: Duration,
}

/// The Mac's runnable work during a retry's first ten seconds: the mean, over `samples` samples to
/// `elapsed`, of the runnable threads of every process outside this case, against `processors`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Load {
    pub(crate) runnable: f64,
    pub(crate) processors: u32,
    pub(crate) samples: u32,
    pub(crate) elapsed: Duration,
}

impl Load {
    /// More runnable work than the Mac has processors.
    pub(crate) fn busy(self) -> bool {
        self.runnable > f64::from(self.processors)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Pass,
    Failure,
    Timeout,
    Slow,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RetryReport {
    pub(crate) elapsed: Duration,
    pub(crate) overlap: Option<Overlap>,
    pub(crate) load: Option<Load>,
    pub(crate) processor_time: Duration,
    pub(crate) processor_bound: Duration,
    pub(crate) queued: Option<Duration>,
    outcome: Outcome,
}

impl RetryReport {
    pub(crate) fn passed(self) -> bool {
        self.outcome == Outcome::Pass
            && self.elapsed <= EXTENDED_RETRY_LIMIT
            && self.processor_time <= self.processor_bound
    }

    #[cfg(any(target_os = "macos", test))]
    fn line(self) -> String {
        let outcome = match self.outcome {
            Outcome::Pass => "pass",
            Outcome::Failure => "failure",
            Outcome::Timeout => "timeout",
            Outcome::Slow => "slow",
        };
        let elapsed = self.elapsed.as_nanos();
        let mut line = format!(
            "{REPORT}{outcome} {elapsed} processor={} bound={}",
            self.processor_time.as_nanos(),
            self.processor_bound.as_nanos()
        );
        if let Some(queued) = self.queued {
            use std::fmt::Write as _;
            let _ = write!(line, " queue={}", queued.as_nanos());
        }
        if let Some(load) = self.load {
            use std::fmt::Write as _;
            let _ = write!(
                line,
                " load={:.3}/{}/{}@{}",
                load.runnable,
                load.processors,
                load.samples,
                load.elapsed.as_nanos()
            );
        }
        if let Some(overlap) = self.overlap {
            use std::fmt::Write as _;
            let _ = write!(
                line,
                " {} {} {}",
                overlap.run,
                overlap.worker,
                overlap.elapsed.as_nanos()
            );
        }
        line
    }

    pub(crate) fn parse(case: &str) -> Option<Self> {
        let (_, report) = case.rsplit_once(REPORT)?;
        // Nextest stores the wrapper's final line in the case's captured output.
        let mut fields = report.lines().next()?.split_whitespace().peekable();
        let outcome = match fields.next()? {
            "pass" => Outcome::Pass,
            "failure" => Outcome::Failure,
            "timeout" => Outcome::Timeout,
            "slow" => Outcome::Slow,
            _ => return None,
        };
        let elapsed = Duration::from_nanos(fields.next()?.parse().ok()?);
        let processor_time =
            Duration::from_nanos(fields.next()?.strip_prefix("processor=")?.parse().ok()?);
        let processor_bound =
            Duration::from_nanos(fields.next()?.strip_prefix("bound=")?.parse().ok()?);
        if processor_bound.is_zero()
            || !processor_bound
                .as_secs()
                .is_multiple_of(FAST_TEST_LIMIT.as_secs())
            || processor_bound.subsec_nanos() != 0
        {
            return None;
        }
        let queued = match fields.peek().and_then(|value| value.strip_prefix("queue=")) {
            Some(nanos) => {
                let wait = Duration::from_nanos(nanos.parse().ok()?);
                fields.next();
                Some(wait)
            }
            None => None,
        };
        let load = match fields.peek().and_then(|value| value.strip_prefix("load=")) {
            Some(value) => {
                let (value, nanos) = value.split_once('@')?;
                let mut parts = value.split('/');
                let load = Load {
                    runnable: parts.next()?.parse().ok()?,
                    processors: parts.next()?.parse().ok()?,
                    samples: parts.next()?.parse().ok()?,
                    elapsed: Duration::from_nanos(nanos.parse().ok()?),
                };
                if parts.next().is_some()
                    || !load.runnable.is_finite()
                    || load.runnable < 0.0
                    || load.processors == 0
                    || load.samples == 0
                    || load.elapsed > FAST_TEST_LIMIT
                    || load.elapsed > elapsed
                {
                    return None;
                }
                fields.next();
                Some(load)
            }
            None => None,
        };
        let overlap = if let Some(run) = fields.next() {
            let overlap = Overlap {
                run: run.parse().ok()?,
                worker: fields.next()?.parse().ok()?,
                elapsed: Duration::from_nanos(fields.next()?.parse().ok()?),
            };
            if overlap.elapsed > FAST_TEST_LIMIT
                || overlap.elapsed > elapsed
                || fields.next().is_some()
            {
                return None;
            }
            Some(overlap)
        } else {
            None
        };
        Some(Self {
            elapsed,
            overlap,
            load,
            processor_time,
            processor_bound,
            queued,
            outcome,
        })
    }
}

#[cfg(any(target_os = "macos", test))]
struct Completion {
    succeeded: bool,
    elapsed: Duration,
    processor_time: Duration,
}

#[cfg(any(target_os = "macos", test))]
trait Execution {
    fn elapsed(&self) -> Duration;
    fn completed(&mut self) -> io::Result<Option<Completion>>;
    fn overlap(&mut self) -> Option<Overlap>;
    fn load(&mut self) -> Option<Load>;
    fn wait(&mut self, duration: Duration);
    /// Return the processor time and whether the case failed independently of the deadline signal.
    fn stop(&mut self) -> io::Result<(Duration, bool)>;
}

#[cfg(any(target_os = "macos", test))]
fn supervise(run: &mut impl Execution, threads: u32) -> io::Result<RetryReport> {
    let processor_bound = FAST_TEST_LIMIT * threads;
    let (elapsed, processor_time, outcome) = loop {
        if let Some(result) = run.completed()? {
            let outcome = if !result.succeeded {
                Outcome::Failure
            } else if result.elapsed > EXTENDED_RETRY_LIMIT {
                Outcome::Timeout
            } else if result.processor_time > processor_bound {
                Outcome::Slow
            } else {
                Outcome::Pass
            };
            break (result.elapsed, result.processor_time, outcome);
        }
        let elapsed = run.elapsed();
        if elapsed >= EXTENDED_RETRY_LIMIT {
            let (processor_time, failed) = run.stop()?;
            let outcome = if failed {
                Outcome::Failure
            } else {
                Outcome::Timeout
            };
            break (elapsed, processor_time, outcome);
        }
        run.wait(
            EXTENDED_RETRY_LIMIT
                .saturating_sub(elapsed)
                .min(Duration::from_millis(10)),
        );
    };

    // Diagnostics are read only after the outcome is fixed. Each observer owns this retry's window.
    let within_window = |at| at <= FAST_TEST_LIMIT && at <= elapsed;
    let overlap = run.overlap().filter(|seen| within_window(seen.elapsed));
    let mut load = None;
    while let Some(latest) = run.load() {
        if within_window(latest.elapsed) {
            load = Some(latest);
        }
    }
    Ok(RetryReport {
        elapsed,
        processor_time,
        processor_bound,
        overlap,
        load,
        queued: None,
        outcome,
    })
}

#[cfg(target_os = "macos")]
struct TestProcess<'a> {
    child: ChildGroup,
    case: &'a str,
    started: Instant,
    observed: mpsc::Receiver<Overlap>,
    measured: mpsc::Receiver<Load>,
}

#[cfg(target_os = "macos")]
impl Execution for TestProcess<'_> {
    fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    fn completed(&mut self) -> io::Result<Option<Completion>> {
        if INTERRUPTED.load(Ordering::Relaxed) {
            self.child.stop_measured(self.case)?;
            return Err(io::Error::other(format!(
                "{}: retry interrupted",
                self.case
            )));
        }
        if !self
            .child
            .exited()
            .map_err(|error| case_error(self.case, "waitid", &error))?
        {
            return Ok(None);
        }
        let elapsed = self.started.elapsed();
        let (status, processor_time) = self.child.stop_measured(self.case)?;
        Ok(Some(Completion {
            succeeded: status.success(),
            elapsed,
            processor_time,
        }))
    }

    fn overlap(&mut self) -> Option<Overlap> {
        self.observed.try_recv().ok()
    }

    fn load(&mut self) -> Option<Load> {
        self.measured.try_iter().last()
    }

    fn wait(&mut self, duration: Duration) {
        thread::sleep(duration);
    }

    fn stop(&mut self) -> io::Result<(Duration, bool)> {
        let (status, processor_time) = self.child.stop_measured(self.case)?;
        Ok((
            processor_time,
            !status.success() && status.signal() != Some(libc::SIGKILL),
        ))
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn run_test(gate: u32, command: &[String]) -> crate::TaskResult {
    let case = case_name(command);
    let (program, args) = command.split_first().ok_or("missing retry test command")?;
    let mut args = args.to_vec();
    let threads = weight(&mut args)?;
    trap_cancellation()?;
    let started = Instant::now();
    let child = Command::new(program).args(args).process_group(0).spawn()?;
    report_retry(gate, ChildGroup::new(child)?, started, &case, threads, None)
}

#[cfg(target_os = "macos")]
pub(crate) fn run_admitted(
    gate: u32,
    child: ChildGroup,
    started: Instant,
    case: &str,
    threads: usize,
    queued: Duration,
    lease: std::fs::File,
) -> crate::TaskResult {
    let result = report_retry(gate, child, started, case, threads, Some(queued));
    drop(lease);
    result.map_err(|error| format!("{case}: {error}").into())
}

#[cfg(target_os = "macos")]
fn report_retry(
    gate: u32,
    child: ChildGroup,
    started: Instant,
    case: &str,
    threads: usize,
    queued: Option<Duration>,
) -> crate::TaskResult {
    let (send, observed) = mpsc::channel();
    // A slow or failed process query cannot delay the deadline. Each wrapper owns its own window.
    thread::spawn(move || {
        while started.elapsed() < FAST_TEST_LIMIT {
            if let Some((run, worker)) = observe(gate) {
                let elapsed = started.elapsed();
                if elapsed <= FAST_TEST_LIMIT {
                    let _ = send.send(Overlap {
                        run,
                        worker,
                        elapsed,
                    });
                }
                break;
            }
            thread::sleep(Duration::from_millis(200));
        }
    });
    let (send, measured) = mpsc::channel();
    thread::spawn(move || measure(started, &send));
    let mut run = TestProcess {
        child,
        case,
        started,
        observed,
        measured,
    };
    let mut report = supervise(&mut run, u32::try_from(threads)?)?;
    report.queued = queued;
    writeln!(io::stdout().lock(), "\n{}", report.line())?;
    if !report.passed() {
        return Err("serial test failed".into());
    }
    Ok(())
}

/// Samples the Mac's runnable threads outside this case until ten seconds into the retry, sending
/// the running mean after each sample. Failed samples are skipped.
#[cfg(target_os = "macos")]
fn measure(started: Instant, send: &mpsc::Sender<Load>) {
    let processors = thread::available_parallelism()
        .map_or(1, |count| u32::try_from(count.get()).unwrap_or(u32::MAX));
    let mut sum = 0_u64;
    let mut samples = 0_u32;
    while started.elapsed() < FAST_TEST_LIMIT {
        if let Some(runnable) = runnable_threads() {
            sum += runnable;
            samples += 1;
            let elapsed = started.elapsed();
            if elapsed > FAST_TEST_LIMIT
                || send
                    .send(Load {
                        runnable: sum as f64 / f64::from(samples),
                        processors,
                        samples,
                        elapsed,
                    })
                    .is_err()
            {
                break;
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// The runnable threads (running or waiting for a processor) of every process this user may read,
/// leaving out this process and its descendants, which are the case under test.
#[cfg(target_os = "macos")]
fn runnable_threads() -> Option<u64> {
    Some(outside_runnable(&process_table()?, std::process::id()))
}

/// The runnable threads outside a main-branch check's retry alone (GATE-TIME WP37): every process
/// but the retry's tree under `retry` and this process itself, which only waits and samples. The
/// check's other work, its own build included, counts as load, as WP35's measure counts it.
pub(crate) fn runnable_outside_retry(retry: u32) -> Option<u64> {
    let processes = process_table()?;
    let own = processes
        .get(&std::process::id())
        .map_or(0, |&(_, runnable)| runnable);
    Some(outside_runnable(&processes, retry).saturating_sub(own))
}

/// Each readable process's parent and runnable thread count, by pid.
#[cfg(target_os = "macos")]
#[expect(
    unsafe_code,
    reason = "libproc lists every process and reads its runnable thread count"
)]
fn process_table() -> Option<HashMap<u32, (u32, u64)>> {
    let size = libc::c_int::try_from(size_of::<libc::proc_taskallinfo>()).ok()?;
    // SAFETY: a null buffer asks libproc for the count only.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    let mut pids: Vec<libc::pid_t> = vec![0; usize::try_from(count).ok()? + 64];
    let bytes = libc::c_int::try_from(size_of_val(pids.as_slice())).ok()?;
    // SAFETY: the buffer holds `bytes` bytes of pids.
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
    pids.truncate(usize::try_from(count).ok()?);
    let mut processes = HashMap::with_capacity(pids.len());
    for pid in pids {
        // SAFETY: zeroed is a valid value of this plain C struct.
        let mut info: libc::proc_taskallinfo = unsafe { std::mem::zeroed() };
        // SAFETY: `info` is `size` bytes; libproc writes at most that.
        let read = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTASKALLINFO,
                0,
                (&raw mut info).cast(),
                size,
            )
        };
        if read == size {
            processes.insert(
                pid.cast_unsigned(),
                (
                    info.pbsd.pbi_ppid,
                    u64::try_from(info.ptinfo.pti_numrunning).unwrap_or(0),
                ),
            );
        }
    }
    Some(processes)
}

#[cfg(not(target_os = "macos"))]
fn process_table() -> Option<HashMap<u32, (u32, u64)>> {
    None
}

/// The runnable threads of `processes` (pid to parent and runnable threads), leaving out `own`
/// and every descendant of it.
fn outside_runnable(processes: &HashMap<u32, (u32, u64)>, own: u32) -> u64 {
    processes
        .iter()
        .filter(|&(&pid, _)| {
            let mut current = pid;
            for _ in 0..processes.len() {
                if current == own {
                    return false;
                }
                match processes.get(&current) {
                    Some(&(parent, _)) if parent != current => current = parent,
                    _ => break,
                }
            }
            true
        })
        .map(|(_, &(_, runnable))| runnable)
        .sum()
}

#[cfg(target_os = "macos")]
fn observe(gate: u32) -> Option<(u32, u32)> {
    let output = Command::new("/bin/ps")
        .args(["-axww", "-o", "pid=,ppid=,stat=,args="])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    other_worker(&String::from_utf8_lossy(&output.stdout), gate)
}

#[cfg(any(target_os = "macos", test))]
fn other_worker(snapshot: &str, gate: u32) -> Option<(u32, u32)> {
    let processes: HashMap<u32, (u32, &str, &str)> = snapshot
        .lines()
        .filter_map(|line| {
            let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
            let (parent, rest) = rest.trim_start().split_once(char::is_whitespace)?;
            let (state, args) = rest.trim_start().split_once(char::is_whitespace)?;
            let pid = pid.parse().ok()?;
            let parent = parent.parse().ok()?;
            let args = args.trim_start();
            Some((pid, (parent, state, args)))
        })
        .collect();

    // Nextest lists cases with --list, but executes one with --exact <name> --nocapture.
    // Find a real test binary under a Nextest run, allowing a target runner or retry wrapper
    // between them. Never accept any descendant of this check's own xtask process.
    processes
        .iter()
        .find_map(|(&worker, &(parent, state, args))| {
            let (program, case) = args.split_once(" --exact ")?;
            if state.starts_with(['T', 'Z'])
                || program.contains(" __merge-retry ")
                || program.contains(" __merge-first ")
                || !case.split_whitespace().any(|arg| arg == "--nocapture")
            {
                return None;
            }
            let mut run = None;
            let mut ancestor = parent;
            while let Some(&(parent, _, args)) = processes.get(&ancestor) {
                if ancestor == gate {
                    return None;
                }
                if args.contains("/cargo-nextest nextest run ")
                    || args.starts_with("cargo-nextest nextest run ")
                {
                    run.get_or_insert(ancestor);
                }
                if ancestor == parent {
                    return None;
                }
                ancestor = parent;
            }
            run.map(|run| (run, worker))
        })
}

#[cfg(test)]
mod tests;
