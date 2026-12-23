//! The order of the check's steps: the guards first, then lanes that run side by side.

use std::{io::Write, sync::mpsc, thread};

use crate::{TaskResult, check::CheckRecord};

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
        }
    }
}

// The guards only read the checkout. One that fails makes the expensive lanes unnecessary.
const PREFLIGHT: &[Step] = &[Step::ExactBaseline, Step::RepoGuards, Step::UndeclaredReads];

// rustfmt compiles nothing and fails often, so it is dispatched before any lane that compiles.
const FORMAT: &[Step] = &[Step::Format];

// The suites run in order and use isolated fixtures.
const SUITES: &[Step] = &[Step::ScriptSuites];

// The external rules suite builds under target/game-rules-tests, with a lock of its own.
const GAME_RULES: &[Step] = &[Step::GameRulesSuite];

// One lane for everything that writes the workspace's target folder. The guards share it with the
// SDK's rustdoc JSON and the test runner's reports. The two cross-target steps come first because
// they fail most often and link nothing.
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

/// The line of a step the change leaves out.
pub(crate) const NOT_RUN: &str = "not run, because the change reaches none of its inputs";

/// Runs the steps `selected` admits and names each one left out. A failed step ends its lane; the
/// other lanes finish, and the error names every failed step.
pub(crate) fn run(
    record: &mut CheckRecord,
    selected: &(dyn Fn(Step) -> bool + Sync),
    dispatch: impl Fn(Step, &mut CheckRecord) -> TaskResult + Sync,
) -> TaskResult {
    let lane = |record: &mut CheckRecord,
                steps: &[Step],
                mut dispatched: Option<mpsc::Sender<()>>|
     -> Result<(), String> {
        for &step in steps {
            if !selected(step) {
                writeln!(std::io::stdout().lock(), "==> {}: {NOT_RUN}", step.name())
                    .map_err(|error| error.to_string())?;
                continue;
            }
            record
                .step(step.name(), |record| {
                    if let Some(dispatched) = dispatched.take() {
                        let _ = dispatched.send(());
                    }
                    dispatch(step, record)
                })
                .map_err(|error| format!("{}: {error}", step.name()))?;
        }
        Ok(())
    };
    let lane = &lane;
    lane(record, PREFLIGHT, None)?;
    let errors = thread::scope(|scope| {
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
        let (format_dispatched, on_format_dispatch) = mpsc::channel();
        let format = background("check-format", FORMAT, Some(format_dispatched))?;
        // The lane drops its sender when it ends, so this also returns if it never dispatches.
        let _ = on_format_dispatch.recv();
        let suites = background("check-script-suites", SUITES, None)?;
        let rules = background("check-external-game-rules", GAME_RULES, None)?;
        let mut errors: Vec<String> = lane(record, RUST, None).err().into_iter().collect();
        for (worker, name) in [
            (format, "rustfmt"),
            (suites, "script suite"),
            (rules, "external game rules"),
        ] {
            match worker.join() {
                Ok((steps, result)) => {
                    record.steps.extend(steps);
                    errors.extend(result.err());
                }
                Err(_) => errors.push(format!("the {name} worker panicked")),
            }
        }
        Ok::<_, std::io::Error>(errors)
    })?;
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
        let all = [PREFLIGHT, FORMAT, SUITES, GAME_RULES, RUST].concat();
        assert_eq!(order.len(), all.len() - 1);
        for step in all {
            assert_eq!(
                order.iter().filter(|ran| **ran == step).count(),
                usize::from(step != Step::SdkGuides),
                "{step:?}"
            );
        }
        assert_eq!(record.steps.len(), order.len());
        let at = |step| order.iter().position(|ran| *ran == step).unwrap();
        assert!(at(Step::Format) < at(Step::ClippyWasm), "{order:?}");
    }

    #[test]
    fn a_failed_guard_starts_nothing_expensive() {
        let (order, result, _) = dispatched(&[], &[Step::RepoGuards]);
        assert_eq!(order, [Step::ExactBaseline, Step::RepoGuards]);
        assert_eq!(result.unwrap_err(), "repository guards: planted");
    }

    #[test]
    fn a_failed_step_ends_its_lane_and_every_failure_is_named() {
        let (order, result, _) = dispatched(&[], &[Step::Format, Step::ClippyWorkspace]);
        assert!(order.contains(&Step::ScriptSuites));
        assert!(!order.contains(&Step::WorkspaceTests));
        assert_eq!(
            result.unwrap_err(),
            "Clippy, workspace: planted\nrustfmt: planted"
        );
    }
}
