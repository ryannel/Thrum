//! Live per-case deadline for the Mac merge's serial Nextest profile.
//!
//! A retry still running at ten seconds continues to thirty when, in its first ten seconds, another
//! run was seen executing a test (WP17) or the Mac was measured busy: the mean count of runnable
//! threads outside this case above the processor count, whatever runs them (WP35).

use std::{
    collections::HashMap,
    io::{self, Write},
    process::{Child, Command},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use crate::nextest::{EXTENDED_RETRY_LIMIT, FAST_TEST_LIMIT};

#[cfg(target_os = "macos")]
use crate::merge_capacity::{
    INTERRUPTED,
    process::{ChildGroup, case_error},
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
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RetryReport {
    pub(crate) elapsed: Duration,
    pub(crate) overlap: Option<Overlap>,
    /// The busy measurement that allowed the longer limit, if one did.
    pub(crate) busy: Option<Load>,
    pub(crate) queued: Option<Duration>,
    outcome: Outcome,
}

impl RetryReport {
    pub(crate) fn limit(self) -> f64 {
        extended_limit(self.overlap, self.busy).as_secs_f64()
    }

    pub(crate) fn passed(self) -> bool {
        self.outcome == Outcome::Pass
    }

    fn line(self) -> String {
        let outcome = match self.outcome {
            Outcome::Pass => "pass",
            Outcome::Failure => "failure",
            Outcome::Timeout => "timeout",
        };
        let elapsed = self.elapsed.as_nanos();
        let mut line = format!("{REPORT}{outcome} {elapsed}");
        if let Some(queued) = self.queued {
            use std::fmt::Write as _;
            let _ = write!(line, " queue={}", queued.as_nanos());
        }
        if let Some(load) = self.busy {
            use std::fmt::Write as _;
            let _ = write!(
                line,
                " busy={:.3}/{}/{}@{}",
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
            _ => return None,
        };
        let elapsed = Duration::from_nanos(fields.next()?.parse().ok()?);
        let queued = match fields.peek().and_then(|value| value.strip_prefix("queue=")) {
            Some(nanos) => {
                let wait = Duration::from_nanos(nanos.parse().ok()?);
                fields.next();
                Some(wait)
            }
            None => None,
        };
        let busy = match fields.peek().and_then(|value| value.strip_prefix("busy=")) {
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
                    || !load.busy()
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
            busy,
            queued,
            outcome,
        })
    }
}

trait Execution {
    fn elapsed(&self) -> Duration;
    fn completed(&mut self) -> io::Result<Option<(bool, Duration)>>;
    fn overlap(&mut self) -> Option<Overlap>;
    /// The latest running measurement of the Mac's load, if a new one has arrived.
    fn load(&mut self) -> Option<Load>;
    fn wait(&mut self, duration: Duration);
    /// True if the case exited with a failure independently of the deadline signal.
    fn stop(&mut self) -> io::Result<bool>;
}

fn extended_limit(overlap: Option<Overlap>, busy: Option<Load>) -> Duration {
    if overlap.is_some() || busy.is_some() {
        EXTENDED_RETRY_LIMIT
    } else {
        FAST_TEST_LIMIT
    }
}

fn supervise(run: &mut impl Execution) -> io::Result<RetryReport> {
    let mut overlap = None;
    let mut load: Option<Load> = None;
    loop {
        if overlap.is_none() {
            overlap = run.overlap().filter(|seen| seen.elapsed <= FAST_TEST_LIMIT);
        }
        // Only the first ten seconds count; the latest mean within them decides.
        while let Some(latest) = run.load() {
            if latest.elapsed <= FAST_TEST_LIMIT {
                load = Some(latest);
            }
        }
        let busy = load.filter(|load| load.busy());
        let limit = extended_limit(overlap, busy);
        let completed = run.completed()?;
        let elapsed = completed.map_or_else(|| run.elapsed(), |(_, elapsed)| elapsed);
        let outcome = match completed {
            Some((true, _)) if elapsed <= limit => Outcome::Pass,
            Some((false, _)) => Outcome::Failure,
            Some((true, _)) => Outcome::Timeout,
            None if elapsed >= limit => {
                if run.stop()? {
                    Outcome::Failure
                } else {
                    Outcome::Timeout
                }
            }
            None => {
                run.wait(limit.saturating_sub(elapsed).min(Duration::from_millis(10)));
                continue;
            }
        };
        return Ok(RetryReport {
            elapsed,
            overlap,
            busy: busy.filter(|_| elapsed > FAST_TEST_LIMIT),
            queued: None,
            outcome,
        });
    }
}

enum TestChild {
    Plain(Child),
    #[cfg(target_os = "macos")]
    Admitted(ChildGroup, String),
}

struct TestProcess {
    child: TestChild,
    started: Instant,
    observed: mpsc::Receiver<Overlap>,
    measured: mpsc::Receiver<Load>,
}

impl Execution for TestProcess {
    fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    fn completed(&mut self) -> io::Result<Option<(bool, Duration)>> {
        match &mut self.child {
            TestChild::Plain(child) => child
                .try_wait()
                .map(|status| status.map(|status| (status.success(), self.started.elapsed()))),
            #[cfg(target_os = "macos")]
            TestChild::Admitted(child, case) => {
                if INTERRUPTED.load(std::sync::atomic::Ordering::Relaxed) {
                    child.stop(case)?;
                    return Err(io::Error::other(format!("{case}: retry interrupted")));
                }
                if child
                    .exited()
                    .map_err(|error| case_error(case, "waitid", &error))?
                {
                    let elapsed = self.started.elapsed();
                    return child
                        .stop(case)
                        .map(|status| Some((status.success(), elapsed)));
                }
                Ok(None)
            }
        }
    }

    fn overlap(&mut self) -> Option<Overlap> {
        self.observed.try_recv().ok()
    }

    fn load(&mut self) -> Option<Load> {
        self.measured.try_recv().ok()
    }

    fn wait(&mut self, duration: Duration) {
        thread::sleep(duration);
    }

    fn stop(&mut self) -> io::Result<bool> {
        match &mut self.child {
            TestChild::Plain(child) => {
                child.kill()?;
                child.wait()?;
                Ok(false)
            }
            #[cfg(target_os = "macos")]
            TestChild::Admitted(child, case) => {
                use std::os::unix::process::ExitStatusExt as _;
                let status = child.stop(case)?;
                Ok(!status.success() && status.signal() != Some(libc::SIGKILL))
            }
        }
    }
}

/// The unadmitted Mac retry profile still uses the original direct wrapper.
pub(crate) fn run_test(gate: u32, command: &[String]) -> crate::TaskResult {
    let (program, args) = command.split_first().ok_or("missing retry test command")?;
    let started = Instant::now();
    let child = Command::new(program).args(args).spawn()?;
    report_retry(gate, TestChild::Plain(child), started, None, None)
}

#[cfg(target_os = "macos")]
pub(crate) fn run_admitted(
    gate: u32,
    child: ChildGroup,
    started: Instant,
    case: &str,
    queued: Duration,
    lease: std::fs::File,
) -> crate::TaskResult {
    report_retry(
        gate,
        TestChild::Admitted(child, case.to_owned()),
        started,
        Some(queued),
        Some(lease),
    )
    .map_err(|error| format!("{case}: {error}").into())
}

fn report_retry(
    gate: u32,
    child: TestChild,
    started: Instant,
    queued: Option<Duration>,
    lease: Option<std::fs::File>,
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
        started,
        observed,
        measured,
    };
    let mut report = supervise(&mut run)?;
    drop(lease);
    report.queued = queued;
    writeln!(io::stdout().lock(), "\n{}", report.line())?;
    if !report.passed() {
        return Err("serial test failed".into());
    }
    Ok(())
}

/// Samples the Mac's runnable threads outside this case until ten seconds into the retry, sending
/// the running mean after each sample. A failed sample is skipped; none at all leaves WP17's rule.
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
