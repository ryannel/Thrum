//! Live per-case deadline for the Mac merge's serial Nextest profile.

use std::{
    collections::HashMap,
    io::{self, Write},
    process::{Child, Command},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use crate::nextest::{EXTENDED_RETRY_LIMIT, FAST_TEST_LIMIT};
const REPORT: &str = "thrum merge retry: ";

#[derive(Clone, Copy, Debug)]
pub(crate) struct Overlap {
    pub(crate) run: u32,
    pub(crate) worker: u32,
    pub(crate) elapsed: Duration,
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
    outcome: Outcome,
}

impl RetryReport {
    pub(crate) fn limit(self) -> f64 {
        self.overlap
            .map_or(FAST_TEST_LIMIT, |_| EXTENDED_RETRY_LIMIT)
            .as_secs_f64()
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
        match self.overlap {
            Some(overlap) => format!(
                "{REPORT}{outcome} {elapsed} {} {} {}",
                overlap.run,
                overlap.worker,
                overlap.elapsed.as_nanos()
            ),
            None => format!("{REPORT}{outcome} {elapsed}"),
        }
    }

    pub(crate) fn parse(case: &str) -> Option<Self> {
        let (_, report) = case.rsplit_once(REPORT)?;
        // Nextest stores the wrapper's final line in the case's captured output.
        let mut fields = report.lines().next()?.split_whitespace();
        let outcome = match fields.next()? {
            "pass" => Outcome::Pass,
            "failure" => Outcome::Failure,
            "timeout" => Outcome::Timeout,
            _ => return None,
        };
        let elapsed = Duration::from_nanos(fields.next()?.parse().ok()?);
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
            outcome,
        })
    }
}

trait Execution {
    fn elapsed(&self) -> Duration;
    fn completed(&mut self) -> io::Result<Option<bool>>;
    fn overlap(&mut self) -> Option<Overlap>;
    fn wait(&mut self, duration: Duration);
    fn stop(&mut self) -> io::Result<()>;
}

fn supervise(run: &mut impl Execution) -> io::Result<RetryReport> {
    let mut overlap = None;
    loop {
        if overlap.is_none() {
            overlap = run.overlap().filter(|seen| seen.elapsed <= FAST_TEST_LIMIT);
        }
        let limit = overlap.map_or(FAST_TEST_LIMIT, |_| EXTENDED_RETRY_LIMIT);
        let completed = run.completed()?;
        let elapsed = run.elapsed();
        let outcome = match completed {
            Some(true) if elapsed <= limit => Outcome::Pass,
            Some(false) => Outcome::Failure,
            Some(true) => Outcome::Timeout,
            None if elapsed >= limit => {
                run.stop()?;
                Outcome::Timeout
            }
            None => {
                run.wait(limit.saturating_sub(elapsed).min(Duration::from_millis(10)));
                continue;
            }
        };
        return Ok(RetryReport {
            elapsed,
            overlap,
            outcome,
        });
    }
}

struct TestProcess {
    child: Child,
    started: Instant,
    observed: mpsc::Receiver<Overlap>,
}

impl Execution for TestProcess {
    fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    fn completed(&mut self) -> io::Result<Option<bool>> {
        self.child
            .try_wait()
            .map(|status| status.map(|status| status.success()))
    }

    fn overlap(&mut self) -> Option<Overlap> {
        self.observed.try_recv().ok()
    }

    fn wait(&mut self, duration: Duration) {
        thread::sleep(duration);
    }

    fn stop(&mut self) -> io::Result<()> {
        self.child.kill()?;
        self.child.wait()?;
        Ok(())
    }
}

/// This wrapper is spawned only by the serial Mac profile. The test inherits the build,
/// target runner, arguments and environment that Nextest supplies, including the GPU requirement.
pub(crate) fn run_test(gate: u32, command: &[String]) -> crate::TaskResult {
    let (program, args) = command.split_first().ok_or("missing retry test command")?;
    let started = Instant::now();
    let child = Command::new(program).args(args).spawn()?;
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
    let mut run = TestProcess {
        child,
        started,
        observed,
    };
    let report = supervise(&mut run)?;
    writeln!(io::stdout().lock(), "\n{}", report.line())?;
    if !report.passed() {
        return Err("serial test failed".into());
    }
    Ok(())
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
