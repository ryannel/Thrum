//! The check's steps, in lanes that run side by side.

use std::{
    io::Write,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use crate::{
    TaskResult,
    check::CheckRecord,
    cpu_tests,
    lane::{self, JobSlots},
};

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
    BuildFeatureTests,
    WorkspaceTests,
    DocTests,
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
            Self::BuildFeatureTests => "building the tests behind a feature",
            Self::WorkspaceTests => "tests, side by side",
            Self::DocTests => "doc tests",
        }
    }
}

/// Steps that run one after another. The lanes run side by side.
struct Lane {
    steps: &'static [Step],
    /// Its build folder under `target/lanes`; without one it builds in `target` itself.
    folder: Option<&'static str>,
}

const fn lane(steps: &'static [Step]) -> Lane {
    Lane {
        steps,
        folder: None,
    }
}

const fn building_in(folder: &'static str, steps: &'static [Step]) -> Lane {
    Lane {
        steps,
        folder: Some(folder),
    }
}

const LANES: &[Lane] = &[
    lane(GUARDS),
    lane(&[Step::Format]),
    building_in("browser", &[Step::ClippyWasm]),
    building_in("windows", &[Step::CheckWindows]),
    building_in("lint", &[Step::ClippyWorkspace, Step::ClippyFeatureTests]),
    building_in("sdk", &[Step::Profile2d, Step::SdkSurface, Step::SdkGuides]),
    // The tests lane runs these after the workspace's own.
    building_in(cpu_tests::FEATURES_FOLDER, &[Step::BuildFeatureTests]),
    // The two share one build. The one that finds the folder locked waits, then runs beside the other.
    lane(&[Step::WorkspaceTests]),
    lane(&[Step::DocTests]),
    // The suites use isolated fixtures, and the rules suite builds under target/game-rules-tests.
    lane(&[Step::ScriptSuites]),
    lane(&[Step::GameRulesSuite]),
];

/// These build nothing. When one fails, no lane starts another step.
const GUARDS: &[Step] = &[Step::ExactBaseline, Step::RepoGuards, Step::UndeclaredReads];

/// The lanes that compile at the same time: those with a folder, and the two that share `target`.
const COMPILING: usize = 7;

/// The line of a step the change leaves out.
pub(crate) const NOT_RUN: &str = "not run, because the change reaches none of its inputs";

/// Runs the steps `selected` admits and names each one left out. A failed step ends its lane; the
/// other lanes finish, and the error names every failed step.
pub(crate) fn run(
    record: &mut CheckRecord,
    selected: &(dyn Fn(Step) -> bool + Sync),
    dispatch: impl Fn(Step, &mut CheckRecord) -> TaskResult + Sync,
) -> TaskResult {
    let guard_failed = AtomicBool::new(false);
    let slots = JobSlots::share(COMPILING);
    let run_lane = |lane: &Lane, mut record: CheckRecord| {
        let _builds = match lane::Builds::here(lane.folder, slots.as_ref()) {
            Ok(builds) => builds,
            Err(error) => return (record, Some(error.to_string())),
        };
        for &step in lane.steps {
            if !selected(step) {
                let mut out = std::io::stdout().lock();
                drop(writeln!(out, "==> {}: {NOT_RUN}", step.name()));
                continue;
            }
            if guard_failed.load(Ordering::Relaxed) {
                break;
            }
            // The tests' output comes as it is written, and every other step's when it ends.
            let result = if step == Step::WorkspaceTests {
                record.step(step.name(), |record| dispatch(step, record))
            } else {
                record.captured_step(step.name(), |record| dispatch(step, record))
            };
            if let Err(error) = result {
                if GUARDS.contains(&step) {
                    guard_failed.store(true, Ordering::Relaxed);
                }
                return (record, Some(format!("{}: {error}", step.name())));
            }
        }
        (record, None)
    };
    let mut errors = Vec::new();
    thread::scope(|scope| {
        let workers: Vec<_> = LANES
            .iter()
            .map(|lane| {
                let record = record.beside();
                let run_lane = &run_lane;
                scope.spawn(move || run_lane(lane, record))
            })
            .collect();
        for worker in workers {
            match worker.join() {
                Ok((lane, error)) => {
                    record.add(lane);
                    errors.extend(error);
                }
                Err(_) => errors.push("a lane of the check panicked".to_owned()),
            }
        }
    });
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n").into())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    fn dispatched(
        leave_out: &[Step],
        fail: &[Step],
    ) -> (Vec<Step>, Result<(), String>, CheckRecord) {
        let order = Mutex::new(Vec::new());
        let mut record = CheckRecord::default();
        let result = run(
            &mut record,
            &|step| !leave_out.contains(&step),
            |step, _| {
                order.lock().unwrap().push(step);
                if fail.contains(&step) {
                    return Err("planted".into());
                }
                Ok(())
            },
        )
        .map_err(|error| error.to_string());
        (order.into_inner().unwrap(), result, record)
    }

    #[test]
    fn every_selected_step_runs_once_and_is_timed() {
        let (order, result, record) = dispatched(&[Step::SdkGuides], &[]);
        result.unwrap();
        let all: Vec<Step> = LANES.iter().flat_map(|lane| lane.steps).copied().collect();
        assert_eq!(order.len(), all.len() - 1);
        for step in all {
            assert_eq!(
                order.iter().filter(|ran| **ran == step).count(),
                usize::from(step != Step::SdkGuides),
                "{step:?}"
            );
        }
        assert_eq!(record.steps.len(), order.len());
    }

    #[test]
    fn a_failed_step_ends_its_lane_and_every_failure_is_named() {
        let (order, result, _) = dispatched(&[], &[Step::Format, Step::ClippyWorkspace]);
        assert!(order.contains(&Step::WorkspaceTests));
        assert!(!order.contains(&Step::ClippyFeatureTests));
        assert_eq!(
            result.unwrap_err(),
            "rustfmt: planted\nClippy, workspace: planted"
        );
        let (order, result, _) = dispatched(&[], &[Step::RepoGuards]);
        assert!(!order.contains(&Step::UndeclaredReads));
        assert_eq!(result.unwrap_err(), "repository guards: planted");
    }
}
