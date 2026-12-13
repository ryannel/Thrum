//! The three verdicts of a main-branch check (GATE-TIME WP37): `./dev gpu-tests`, the feature
//! lines of `./dev long-tests` and `./dev check-all` run a case their time limit stopped once
//! more, alone, after the others, under the same limit, measuring the Mac's load throughout that
//! retry with WP35's measure. A retry that passes passes the run. A retry stopped again while the
//! Mac was busy leaves the run unjudged (exit 75), and one stopped again on a quiet Mac fails it.
//! An assertion or runner error fails the run whatever else was unjudged.

use std::{
    error::Error,
    io,
    path::PathBuf,
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

use crate::{device_tests::EXIT_UNJUDGED, merge_retry::Load, nextest};

/// How often the retry samples the Mac's runnable threads.
const SAMPLE_PERIOD: Duration = Duration::from_millis(250);

/// A case the time limit stopped on the first pass, waiting for its retry alone.
#[derive(Clone, Debug)]
pub(crate) struct Stopped {
    /// `<package>::<binary> <test>`, as cargo-nextest names it.
    pub(crate) name: String,
    /// Its time on the first pass.
    pub(crate) first: f64,
    /// Which run of the command stopped it, such as a feature line or an execution variant.
    pub(crate) run: usize,
}

/// One case's result in the retry's report.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Attempt {
    pub(crate) seconds: f64,
    pub(crate) timed_out: bool,
    pub(crate) failed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Pass,
    Fail,
    Unjudged,
}

impl Verdict {
    pub(crate) fn exit_code(self) -> u8 {
        match self {
            Self::Pass => 0,
            Self::Fail => 1,
            Self::Unjudged => EXIT_UNJUDGED,
        }
    }
}

/// A stopped case after its retry alone.
#[derive(Clone, Debug)]
pub(crate) struct Retried {
    pub(crate) stopped: Stopped,
    /// The retry's report of the case, or None when it reported nothing for it.
    pub(crate) alone: Option<Attempt>,
    /// The limit both attempts ran under.
    pub(crate) limit: f64,
    /// WP35's measure over the retry, or None when no sample could be taken.
    pub(crate) load: Option<Load>,
}

impl Retried {
    pub(crate) fn verdict(&self) -> Verdict {
        match self.alone {
            Some(alone) if alone.timed_out => {
                if self.load.is_some_and(Load::busy) {
                    Verdict::Unjudged
                } else {
                    Verdict::Fail
                }
            }
            Some(alone) if !alone.failed && alone.seconds.is_finite() => Verdict::Pass,
            _ => Verdict::Fail,
        }
    }

    fn line(&self) -> String {
        let alone = self.alone.map_or_else(
            || "no result alone".to_owned(),
            |alone| format!("{:.3} s alone", alone.seconds),
        );
        let verdict = match self.verdict() {
            Verdict::Pass => "passed",
            Verdict::Fail => "FAILED",
            Verdict::Unjudged => "UNJUDGED",
        };
        let load = self.load.map_or_else(
            || "load not measured".to_owned(),
            |load| {
                format!(
                    "{} Mac: {:.1} runnable threads outside the retry on {} processors, mean of {} samples \
                     over {:.3} s",
                    if load.busy() { "busy" } else { "quiet" },
                    load.runnable,
                    load.processors,
                    load.samples,
                    load.elapsed.as_secs_f64()
                )
            },
        );
        format!(
            "  {verdict}  {}: {:.3} s on the first pass, {alone} (limit {} s); {load}",
            self.stopped.name, self.stopped.first, self.limit
        )
    }
}

/// The run's verdict: a failure anywhere fails it, then any case stopped twice on a busy Mac leaves
/// it unjudged, else it passes. `other_failure` is every failure other than the stopped cases.
pub(crate) fn judge(other_failure: bool, retried: &[Retried]) -> Verdict {
    let verdicts = retried.iter().map(Retried::verdict);
    if other_failure || verdicts.clone().any(|verdict| verdict == Verdict::Fail) {
        Verdict::Fail
    } else if verdicts.clone().any(|verdict| verdict == Verdict::Unjudged) {
        Verdict::Unjudged
    } else {
        Verdict::Pass
    }
}

/// The closing lines: each stopped case with both times, its measured load and its verdict.
pub(crate) fn lines(command: &str, retried: &[Retried]) -> Vec<String> {
    if retried.is_empty() {
        return vec![format!(
            "{command}: no case was stopped by its time limit, so none was run again"
        )];
    }
    let mut lines = vec![format!(
        "{command}: {} case(s) stopped by the time limit and run once more, alone, after the others; \
         a case stopped again on a busy Mac is unjudged (exit 75), on a quiet Mac it fails:",
        retried.len()
    )];
    lines.extend(retried.iter().map(Retried::line));
    lines
}

/// A retry alone that is still running.
pub(crate) trait Alone {
    /// The retry's root process, whose tree the measure leaves out.
    fn pid(&self) -> u32;
    fn exited(&mut self) -> io::Result<bool>;
}

/// The clock and WP35's measure of the Mac's load.
pub(crate) trait Probe {
    fn now(&self) -> Duration;
    fn wait(&mut self, duration: Duration);
    fn processors(&self) -> u32;
    /// The runnable threads outside the retry's process tree and this one, or None if unreadable.
    fn runnable_outside(&mut self, retry: u32) -> Option<u64>;
}

/// Starts a stopped case's retry alone and reads its result.
pub(crate) trait Rerun {
    type Alone: Alone;
    fn start(&mut self, case: &Stopped) -> Result<Self::Alone, Box<dyn Error>>;
    fn finish(
        &mut self,
        case: &Stopped,
        alone: Self::Alone,
    ) -> Result<Option<Attempt>, Box<dyn Error>>;
}

/// Waits for `alone` to end, sampling the Mac's runnable work outside it throughout.
pub(crate) fn measure_while(
    alone: &mut impl Alone,
    probe: &mut impl Probe,
) -> io::Result<Option<Load>> {
    let started = probe.now();
    let (mut sum, mut samples) = (0_u64, 0_u32);
    while !alone.exited()? {
        if let Some(runnable) = probe.runnable_outside(alone.pid()) {
            sum += runnable;
            samples += 1;
        }
        probe.wait(SAMPLE_PERIOD);
    }
    Ok((samples > 0).then(|| Load {
        runnable: sum as f64 / f64::from(samples),
        processors: probe.processors(),
        samples,
        elapsed: probe.now().saturating_sub(started),
    }))
}

/// Runs each stopped case once more, alone and in turn, measuring the load during each retry.
/// With nothing stopped it starts nothing and measures nothing.
pub(crate) fn retry_stopped(
    stopped: Vec<Stopped>,
    limit: f64,
    rerun: &mut impl Rerun,
    probe: &mut impl Probe,
) -> Result<Vec<Retried>, Box<dyn Error>> {
    let mut retried = Vec::with_capacity(stopped.len());
    for case in stopped {
        let mut alone = rerun.start(&case)?;
        let load = measure_while(&mut alone, probe)?;
        let attempt = rerun.finish(&case, alone)?;
        retried.push(Retried {
            stopped: case,
            alone: attempt,
            limit,
            load,
        });
    }
    Ok(retried)
}

impl Alone for Child {
    fn pid(&self) -> u32 {
        self.id()
    }

    fn exited(&mut self) -> io::Result<bool> {
        self.try_wait().map(|status| status.is_some())
    }
}

/// The Mac's clock and its process table.
pub(crate) struct MacProbe {
    started: Instant,
}

impl MacProbe {
    pub(crate) fn new() -> Self {
        Self {
            started: Instant::now(),
        }
    }
}

impl Probe for MacProbe {
    fn now(&self) -> Duration {
        self.started.elapsed()
    }

    fn wait(&mut self, duration: Duration) {
        thread::sleep(duration);
    }

    fn processors(&self) -> u32 {
        thread::available_parallelism()
            .map_or(1, |count| u32::try_from(count.get()).unwrap_or(u32::MAX))
    }

    fn runnable_outside(&mut self, retry: u32) -> Option<u64> {
        crate::merge_retry::runnable_outside_retry(retry)
    }
}

/// A retry through cargo-nextest: `command` builds the run of one exact case, and its profile's
/// JUnit report at `junit` gives the case's result.
pub(crate) struct NextestRerun<F> {
    pub(crate) junit: PathBuf,
    pub(crate) command: F,
}

impl<F> Rerun for NextestRerun<F>
where
    F: FnMut(&Stopped) -> Result<Command, Box<dyn Error>>,
{
    type Alone = Child;

    fn start(&mut self, case: &Stopped) -> Result<Child, Box<dyn Error>> {
        match std::fs::remove_file(&self.junit) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
        Ok((self.command)(case)?.spawn()?)
    }

    fn finish(
        &mut self,
        case: &Stopped,
        mut alone: Child,
    ) -> Result<Option<Attempt>, Box<dyn Error>> {
        let status = alone.wait()?;
        let Ok(xml) = std::fs::read_to_string(&self.junit) else {
            // A retry that wrote no report has no result for the case: it fails.
            return Ok(None);
        };
        if !status.success() && status.code() != Some(100) {
            return Ok(None);
        }
        Ok(attempt_in(&xml, &case.name))
    }
}

/// The one result named `name` in a cargo-nextest JUnit report. A skip marker fails the case.
pub(crate) fn attempt_in(xml: &str, name: &str) -> Option<Attempt> {
    let mut matching = nextest::junit_cases_with_skip(xml)
        .into_iter()
        .filter(|(time, _)| time.name == name);
    let (time, skipped) = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    Some(Attempt {
        seconds: time.seconds,
        timed_out: time.timed_out,
        failed: time.failed || skipped,
    })
}

/// The cargo-nextest filter of one exact case, from its JUnit name.
pub(crate) fn exact_filter(name: &str) -> String {
    let (binary, test) = name.split_once(' ').unwrap_or((name, ""));
    format!("binary_id(={binary}) & test(={test})")
}

#[cfg(test)]
pub(crate) mod fixture {
    //! A clock, a measure and retries that the test supplies, with no process and no delay.

    use std::{collections::BTreeMap, error::Error, io, time::Duration};

    use super::{Alone, Attempt, Probe, Rerun, Stopped};

    /// How a case ended in a fixture's JUnit report.
    #[derive(Clone, Copy)]
    pub(crate) enum Ended {
        Pass,
        Stopped,
        Assertion,
    }

    /// A cargo-nextest JUnit report of `cases`: binary ID, test name, seconds and how each ended.
    pub(crate) fn junit(cases: &[(&str, &str, f64, Ended)]) -> String {
        use std::fmt::Write as _;
        let mut xml = String::from("<testsuites><testsuite name=\"fixture\">\n");
        for &(binary, name, seconds, ended) in cases {
            let body = match ended {
                Ended::Pass => "",
                Ended::Stopped => "<failure type=\"test timeout\"/>",
                Ended::Assertion => "<failure type=\"test failure\"/>",
            };
            let _ = writeln!(
                xml,
                "<testcase name=\"{name}\" classname=\"{binary}\" time=\"{seconds}\">{body}</testcase>"
            );
        }
        xml.push_str("</testsuite></testsuites>");
        xml
    }

    /// Every sample reads `runnable`; `samples` counts the samples taken.
    pub(crate) struct FixedLoad {
        pub(crate) clock: Duration,
        pub(crate) runnable: u64,
        pub(crate) processors: u32,
        pub(crate) samples: u32,
    }

    impl FixedLoad {
        pub(crate) fn busy() -> Self {
            Self {
                clock: Duration::ZERO,
                runnable: 42,
                processors: 14,
                samples: 0,
            }
        }

        pub(crate) fn quiet() -> Self {
            Self {
                runnable: 3,
                ..Self::busy()
            }
        }
    }

    impl Probe for FixedLoad {
        fn now(&self) -> Duration {
            self.clock
        }

        fn wait(&mut self, duration: Duration) {
            self.clock += duration;
        }

        fn processors(&self) -> u32 {
            self.processors
        }

        fn runnable_outside(&mut self, _retry: u32) -> Option<u64> {
            self.samples += 1;
            Some(self.runnable)
        }
    }

    /// A retry that ends once `ends` of the fixture's clock have passed since it started. The
    /// fixture's clock is shared through the polls: each poll is one sample period.
    pub(crate) struct Scripted {
        polls_left: u32,
    }

    impl Scripted {
        pub(crate) fn ending_after(polls: u32) -> Self {
            Self { polls_left: polls }
        }
    }

    impl Alone for Scripted {
        fn pid(&self) -> u32 {
            4242
        }

        fn exited(&mut self) -> io::Result<bool> {
            if self.polls_left == 0 {
                return Ok(true);
            }
            self.polls_left -= 1;
            Ok(false)
        }
    }

    /// Each case's retry result by name, and the cases started, in order.
    #[derive(Default)]
    pub(crate) struct ScriptedRerun {
        pub(crate) results: BTreeMap<String, Attempt>,
        pub(crate) started: Vec<(String, usize)>,
    }

    impl ScriptedRerun {
        pub(crate) fn with(
            mut self,
            name: &str,
            seconds: f64,
            timed_out: bool,
            failed: bool,
        ) -> Self {
            self.results.insert(
                name.to_owned(),
                Attempt {
                    seconds,
                    timed_out,
                    failed: failed || timed_out,
                },
            );
            self
        }
    }

    impl Rerun for ScriptedRerun {
        type Alone = Scripted;

        fn start(&mut self, case: &Stopped) -> Result<Scripted, Box<dyn Error>> {
            self.started.push((case.name.clone(), case.run));
            let seconds = self
                .results
                .get(&case.name)
                .map_or(0.0, |result| result.seconds);
            // One poll per sample period of the scripted run.
            let polls =
                Duration::from_secs_f64(seconds).as_millis() / super::SAMPLE_PERIOD.as_millis();
            Ok(Scripted {
                polls_left: u32::try_from(polls)?,
            })
        }

        fn finish(
            &mut self,
            case: &Stopped,
            _alone: Scripted,
        ) -> Result<Option<Attempt>, Box<dyn Error>> {
            Ok(self.results.get(&case.name).copied())
        }
    }
}

#[cfg(test)]
mod tests;
