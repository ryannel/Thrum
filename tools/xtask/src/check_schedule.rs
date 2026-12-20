//! The contributor check's workspace, guard and external game-rules lanes.

mod stop;

use std::{
    io::Write,
    sync::{Mutex, PoisonError, mpsc},
    thread,
};

use crate::{CheckRecord, TaskResult};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    Profile2d,
    SdkSurface,
    SdkGuides,
    ExactBaseline,
    RepoGuards,
    UndeclaredReads,
    ScriptSuites,
    GameRulesSuite,
    Format,
    ClippyWorkspace,
    ClippyWasm,
    CheckWindows,
    ClippyFeatureTests,
    WorkspaceTests,
    DocTests,
    DrawProbe,
}

impl Step {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Profile2d => "2D profile guard",
            Self::SdkSurface => "game SDK surface guard",
            Self::SdkGuides => "SDK guide examples",
            Self::ExactBaseline => "exact-baseline reference guard",
            Self::RepoGuards => "repository guards",
            Self::UndeclaredReads => "undeclared-read guard",
            Self::ScriptSuites => "script suites",
            Self::GameRulesSuite => "external game rules suite",
            Self::Format => "rustfmt",
            Self::ClippyWorkspace => "Clippy, workspace",
            Self::ClippyWasm => "Clippy, wasm",
            Self::CheckWindows => "type-check, windows",
            Self::ClippyFeatureTests => "Clippy, tests behind a feature",
            Self::WorkspaceTests => "tests, side by side",
            Self::DocTests => "doc tests",
            Self::DrawProbe => "draw-probe tests",
        }
    }
}

// The guards only read the candidate (including Cargo metadata and dependency trees).
// The remaining suites run serially with each other and use isolated fixtures.
const PREFLIGHT: &[Step] = &[Step::ExactBaseline, Step::RepoGuards, Step::UndeclaredReads];
const INDEPENDENT: &[Step] = &[Step::ScriptSuites];

// rustfmt compiles nothing and fails a third of failed merges, so it has a lane of its own and is
// dispatched before any lane that compiles starts (GATE-TIME WP36).
const FORMAT: &[Step] = &[Step::Format];

// The external rules suite reuses intermediates in its own Cargo build directory
// (target/game-rules-tests) under its own lease and links into a private temporary target.
const GAME_RULES: &[Step] = &[Step::GameRulesSuite];

// Keep workspace Cargo writers ordered, including the profile and SDK guards. The profile
// controls reuse their private workspaces. SDK rustdoc JSON and the Nextest JUnit store
// both live under the workspace target, and each Nextest pass reads its report before reuse.
// The Windows type-check (GATE-TIME WP49) follows: it refuses an Apple-only or Unix-only item
// in un-gated code, which no host-only step compiles.
// Wasm accounted for 17 of 20 recorded lint failures in the 16 December
// sample. Refuse those before linking a game to check its rules declaration.
const RUST: &[Step] = &[
    Step::ClippyWasm,
    Step::CheckWindows,
    Step::ClippyWorkspace,
    Step::ClippyFeatureTests,
    Step::Profile2d,
    Step::SdkSurface,
    Step::SdkGuides,
    Step::WorkspaceTests,
    Step::DocTests,
];

// These commands write Clippy metadata, explicit cross-target check products
// or SDK guard documents, not the native test executables. They retain their
// existing cache paths and wait for the native test build to release the target.
// Cargo subprocesses of the overlapping Nextest passes use separate output paths.
const AFTER_TEST_BUILD: &[Step] = &[
    Step::ClippyWasm,
    Step::CheckWindows,
    Step::ClippyWorkspace,
    Step::ClippyFeatureTests,
    Step::Profile2d,
    Step::SdkSurface,
    Step::SdkGuides,
];

/// What a failed step does to the rest of the check.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OnFailure {
    /// A builder's own check: every lane finishes and the error names every failed step.
    ReportAll,
    /// A merge's check: the first failed step ends the check. The steps still running are
    /// stopped with every process they started, no later step is dispatched, and the error
    /// names that step alone.
    StopAtFirst,
}

/// The name a step stopped because another failed first carries in the step times.
pub(crate) const STOPPED: &str = " (stopped: another step failed first)";

const STOP_FAILED: &str = "stopping the check's processes";

/// The first failure, and the signal that stops the rest of the check.
struct Stop {
    on_failure: OnFailure,
    /// The first failure. Under [`OnFailure::StopAtFirst`] a step is dispatched only while this
    /// lock shows none, and while it is held, so no step starts after the failure is recorded.
    first: Mutex<Option<String>>,
    order: Mutex<Vec<Step>>,
    reaper: Mutex<Option<mpsc::Sender<()>>>,
}

impl Stop {
    fn stopped(&self) -> bool {
        self.first
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Admits `step` unless the check has stopped, recording the order of dispatch.
    fn admit(&self, step: Step) -> bool {
        let first = self.first.lock().unwrap_or_else(PoisonError::into_inner);
        if first.is_some() {
            return false;
        }
        self.order
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(step);
        true
    }

    /// Records `error`, and under [`OnFailure::StopAtFirst`] stops the check if it is the
    /// first failure. Returns whether this failure came after the check was stopped.
    fn fail(&self, error: &str) -> bool {
        if self.on_failure == OnFailure::ReportAll {
            return false;
        }
        let mut first = self.first.lock().unwrap_or_else(PoisonError::into_inner);
        if first.is_some() {
            return true;
        }
        *first = Some(error.to_owned());
        if let Some(reaper) = &*self.reaper.lock().unwrap_or_else(PoisonError::into_inner) {
            // A reaper that has gone has already made its final sweep.
            let _ = reaper.send(());
        }
        false
    }
}

/// The NOT_RUN line of a step the change's step selection leaves out (GATE-TIME WP38).
pub(crate) const NOT_RUN: &str = "not run, because the change reaches none of its inputs";

/// The doc tests step's line where it does not run: no package is tested, so the feature lines
/// do not run either (GATE-TIME WP51).
pub(crate) const DOC_TESTS_NOT_RUN: &str = "not run, because the change reaches no package; \
     neither the doc tests nor the feature lines ran (workspace-tests on main runs them)";

/// Runs the steps `selected` admits and leaves the others out, each named on one line. A step
/// left out is neither dispatched nor timed. The overlapped schedule needs the test build, so
/// a selection without it runs the workspace lane in order.
pub(crate) fn run_selected(
    record: &mut CheckRecord,
    draw_probe: bool,
    overlap: bool,
    on_failure: OnFailure,
    selected: &(dyn Fn(Step) -> bool + Sync),
    dispatch: impl Fn(Step, &mut CheckRecord) -> TaskResult + Sync,
) -> TaskResult {
    let overlap = overlap && selected(Step::WorkspaceTests);
    let stop = Stop {
        on_failure,
        first: Mutex::new(None),
        order: Mutex::new(Vec::new()),
        reaper: Mutex::new(None),
    };
    // Runs `steps` in order. `dispatched` hears when the first step is dispatched.
    let lane = |record: &mut CheckRecord,
                steps: &[Step],
                mut dispatched: Option<mpsc::Sender<()>>|
     -> Result<(), String> {
        for &step in steps {
            if !selected(step) {
                let reason = match step {
                    Step::GameRulesSuite => "main only (workspace-tests)",
                    // GATE-TIME WP51: the doc tests run for every package a check tests.
                    Step::DocTests => DOC_TESTS_NOT_RUN,
                    _ => NOT_RUN,
                };
                writeln!(std::io::stdout().lock(), "==> {}: {reason}", step.name())
                    .map_err(|error| error.to_string())?;
                continue;
            }
            if !stop.admit(step) {
                return Err(format!("{}: not started{STOPPED}", step.name()));
            }
            let result = record.step(step.name(), |record| {
                if let Some(dispatched) = dispatched.take() {
                    let _ = dispatched.send(());
                }
                dispatch(step, record)
            });
            if let Err(error) = result {
                let error = format!("{}: {error}", step.name());
                if stop.fail(&error)
                    && let Some(entry) = record.steps.last_mut()
                {
                    entry.0.push_str(STOPPED);
                }
                return Err(error);
            }
        }
        Ok(())
    };
    let lane = &lane;
    // A failed acceptance guard makes the expensive lanes unnecessary.
    if let Err(error) = lane(record, PREFLIGHT, None) {
        record.dispatched = stop
            .order
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        return Err(error.into());
    }
    let result = thread::scope(|scope| {
        let reaper = (on_failure == OnFailure::StopAtFirst)
            .then(|| {
                let (failed, on_failure) = mpsc::channel();
                *stop.reaper.lock().unwrap_or_else(PoisonError::into_inner) = Some(failed);
                thread::Builder::new()
                    .name("check-stop".into())
                    .spawn_scoped(scope, move || reap(&on_failure))
            })
            .transpose()?;
        // Dropped on every return from this scope, so the reaper ends before the scope joins it.
        let close_reaper = CloseReaper(&stop);
        let background =
            |name: &str, steps: &'static [Step], dispatched: Option<mpsc::Sender<()>>| {
                thread::Builder::new()
                    .name(name.into())
                    .spawn_scoped(scope, move || {
                        let mut record = CheckRecord::default();
                        let result = lane(&mut record, steps, dispatched);
                        (record.steps, result)
                    })
            };
        // rustfmt is dispatched before any step that compiles, or alone if it fails at once.
        let (format_dispatched, on_format_dispatch) = mpsc::channel();
        let format = background("check-format", FORMAT, Some(format_dispatched))?;
        // The lane drops its sender when it ends, so this also returns if it never dispatches.
        let _ = on_format_dispatch.recv();
        let guards = background("check-guards-and-suites", INDEPENDENT, None)?;
        let rules = background("check-external-game-rules", GAME_RULES, None)?;
        let after_build = if overlap {
            let (release, ready) = mpsc::channel();
            record.test_build_release = Some(release);
            Some(
                thread::Builder::new()
                    .name("check-after-test-build".into())
                    .spawn_scoped(scope, move || {
                        let mut record = CheckRecord::default();
                        let result = if ready.recv().is_ok() {
                            lane(&mut record, AFTER_TEST_BUILD, None)
                        } else {
                            Ok(())
                        };
                        (record.steps, result)
                    })?,
            )
        } else {
            None
        };
        let rust = if let Some(worker) = after_build {
            let tests = lane(record, &[Step::WorkspaceTests], None);
            // A failed build never signals readiness. Unblock the waiting lane even then.
            drop(record.test_build_release.take());
            let (steps, controls) = worker.join().map_err(|_| "post-build checks panicked")?;
            record.steps.extend(steps);
            tests
                .and(controls)
                .and_then(|()| lane(record, &[Step::DocTests], None))
        } else {
            lane(record, RUST, None)
        };
        let rust = rust.and_then(|()| {
            if draw_probe {
                lane(record, &[Step::DrawProbe], None)
            } else if stop.stopped() {
                Ok(())
            } else {
                writeln!(
                    std::io::stdout().lock(),
                    "==> draw-probe tests: not run, because merge and workspace checks are CPU-only (./dev gpu-tests covers device cases)"
                )
                .map_err(|error| error.to_string())
            }
        });
        let mut errors: Vec<_> = rust.err().into_iter().collect();
        for (worker, name) in [
            (format, "rustfmt"),
            (guards, "guard and suite"),
            (rules, "external game rules"),
        ] {
            match worker.join() {
                Ok((steps, result)) => {
                    record.steps.extend(steps);
                    errors.extend(result.err());
                }
                Err(_) => errors.push(format!("check {name} worker panicked")),
            }
        }
        // Every lane has returned: the reaper makes its final sweep and ends.
        drop(close_reaper);
        if let Some(reaper) = reaper {
            match reaper.join() {
                Ok(Ok(())) => {}
                Ok(Err(error)) => errors.push(format!("{STOP_FAILED}: {error}")),
                Err(_) => errors.push(format!("{STOP_FAILED}: the stop worker panicked")),
            }
        }
        Ok::<_, Box<dyn std::error::Error>>(errors)
    })?;
    record.dispatched = stop
        .order
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    let first = stop
        .first
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    let errors: Vec<String> = match first {
        // The other lanes' errors are the stop itself. A failure to stop, or a panic, is not.
        Some(first) => std::iter::once(first)
            .chain(
                result
                    .into_iter()
                    .filter(|error| error.starts_with(STOP_FAILED) || error.ends_with("panicked")),
            )
            .collect(),
        None => result,
    };
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n").into())
    }
}

struct CloseReaper<'a>(&'a Stop);

impl Drop for CloseReaper<'_> {
    fn drop(&mut self) {
        drop(
            self.0
                .reaper
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
    }
}

/// Waits for the first failure, then stops every process the check started, again and again
/// until every lane has returned, so that no step can start a command meanwhile.
fn reap(on_failure: &mpsc::Receiver<()>) -> std::io::Result<()> {
    if on_failure.recv().is_err() {
        // Every lane returned with no failure.
        return Ok(());
    }
    loop {
        stop::descendants()?;
        match on_failure.recv_timeout(std::time::Duration::from_millis(50)) {
            Err(mpsc::RecvTimeoutError::Disconnected) => return stop::descendants(),
            Ok(()) | Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

#[cfg(test)]
mod tests;
