//! The two serial lanes of the contributor check.

use std::{io::Write, thread};

use crate::{CheckRecord, TaskResult};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    Profile2d,
    SdkSurface,
    ExactBaseline,
    RepoGuards,
    ScriptSuites,
    Format,
    ClippyWorkspace,
    ClippyWasm,
    ClippyFeatureTests,
    WorkspaceTests,
    DocTests,
    DrawProbe,
}

impl Step {
    fn name(self) -> &'static str {
        match self {
            Self::Profile2d => "2D profile guard",
            Self::SdkSurface => "game SDK surface guard",
            Self::ExactBaseline => "exact-baseline reference guard",
            Self::RepoGuards => "repository guards",
            Self::ScriptSuites => "script suites",
            Self::Format => "rustfmt",
            Self::ClippyWorkspace => "Clippy, workspace",
            Self::ClippyWasm => "Clippy, wasm",
            Self::ClippyFeatureTests => "Clippy, tests behind a feature",
            Self::WorkspaceTests => "tests, side by side",
            Self::DocTests => "doc tests",
            Self::DrawProbe => "draw-probe tests",
        }
    }
}

// The guards only read the candidate (including Cargo metadata and dependency trees).
// Suites run serially with each other, using fixture roots and temporary outputs. The
// external rules suite reuses intermediates in target/game-rules-tests, its own Cargo
// build directory, and links into a temporary target directory.
const INDEPENDENT: &[Step] = &[Step::ExactBaseline, Step::RepoGuards, Step::ScriptSuites];

// Keep workspace Cargo writers ordered, including the profile and SDK guards. The profile
// controls reuse their private workspaces. SDK rustdoc JSON and the Nextest JUnit store
// both live under the workspace target, and each Nextest pass reads its report before reuse.
const RUST: &[Step] = &[
    Step::Profile2d,
    Step::SdkSurface,
    Step::Format,
    Step::ClippyWorkspace,
    Step::ClippyWasm,
    Step::ClippyFeatureTests,
    Step::WorkspaceTests,
    Step::DocTests,
];

pub(crate) fn run(
    record: &mut CheckRecord,
    draw_probe: bool,
    dispatch: impl Fn(Step, &mut CheckRecord) -> TaskResult + Sync,
) -> TaskResult {
    let lane = |record: &mut CheckRecord, steps: &[Step]| -> Result<(), String> {
        for &step in steps {
            record
                .step(step.name(), |record| dispatch(step, record))
                .map_err(|error| format!("{}: {error}", step.name()))?;
        }
        Ok(())
    };
    thread::scope(|scope| {
        let worker = thread::Builder::new()
            .name("check-guards-and-suites".into())
            .spawn_scoped(scope, || {
                let mut record = CheckRecord::default();
                let result = lane(&mut record, INDEPENDENT);
                (record.steps, result)
            })?;
        let rust = lane(record, RUST).and_then(|()| {
            if draw_probe {
                lane(record, &[Step::DrawProbe])
            } else {
                writeln!(
                    std::io::stdout().lock(),
                    "==> draw-probe tests: not run, because the selection leaves out v1-game"
                )
                .map_err(|error| error.to_string())
            }
        });
        let (steps, independent) = worker
            .join()
            .map_err(|_| "check guard and suite worker panicked")?;
        record.steps.extend(steps);
        match (rust, independent) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error.into()),
            (Err(rust), Err(independent)) => Err(format!("{rust}\n{independent}").into()),
        }
    })
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        sync::{Mutex, mpsc},
        time::Duration,
    };

    use super::*;

    const INDEPENDENT_NAMES: &[&str] = &[
        "exact-baseline reference guard",
        "repository guards",
        "script suites",
    ];
    const RUST_NAMES: &[&str] = &[
        "2D profile guard",
        "game SDK surface guard",
        "rustfmt",
        "Clippy, workspace",
        "Clippy, wasm",
        "Clippy, tests behind a feature",
        "tests, side by side",
        "doc tests",
    ];

    #[test]
    fn merge_check_step_schedule_dispatches_each_selection() {
        for draw_probe in [false, true] {
            let mut rust = RUST_NAMES.to_vec();
            if draw_probe {
                rust.push("draw-probe tests");
            }
            exercise(draw_probe, None, &rust, INDEPENDENT_NAMES);
        }
    }

    #[test]
    fn merge_check_step_schedule_propagates_either_lanes_failure() {
        exercise(
            true,
            Some(Step::ScriptSuites),
            &[RUST_NAMES, &["draw-probe tests"]].concat(),
            INDEPENDENT_NAMES,
        );
        exercise(
            true,
            Some(Step::ClippyWasm),
            &RUST_NAMES[..5],
            INDEPENDENT_NAMES,
        );
    }

    fn exercise(draw_probe: bool, failure: Option<Step>, rust: &[&str], independent: &[&str]) {
        let dispatched = Mutex::new(HashMap::<_, Vec<_>>::new());
        let (rust_started, on_rust_start) = mpsc::channel();
        let (independent_started, on_independent_start) = mpsc::channel();
        let on_rust_start = Mutex::new(on_rust_start);
        let on_independent_start = Mutex::new(on_independent_start);
        let mut record = CheckRecord::default();
        let result = run(&mut record, draw_probe, |step, _| {
            // Each lane's first command needs the other to have started. A serial
            // scheduler fails the bounded wait, even if it later runs both lanes.
            match step {
                Step::Profile2d => {
                    rust_started.send(())?;
                    on_independent_start
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(1))?;
                }
                Step::ExactBaseline => {
                    independent_started.send(())?;
                    on_rust_start
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(1))?;
                }
                _ => {}
            }
            dispatched
                .lock()
                .unwrap()
                .entry(thread::current().id())
                .or_default()
                .push(step.name());
            if failure == Some(step) {
                return Err("stand-in command failed".into());
            }
            Ok(())
        });

        let rust_thread = thread::current().id();
        let mut dispatched = dispatched.into_inner().unwrap();
        assert_eq!(dispatched.remove(&rust_thread).unwrap(), rust);
        assert_eq!(dispatched.into_values().collect::<Vec<_>>(), [independent]);
        assert_eq!(
            record
                .steps
                .iter()
                .map(|(name, _, _)| name.as_str())
                .collect::<Vec<_>>(),
            [rust, independent].concat()
        );
        if let Some(step) = failure {
            assert_eq!(
                result.unwrap_err().to_string(),
                format!("{}: stand-in command failed", step.name())
            );
            assert_eq!(
                record
                    .steps
                    .iter()
                    .filter(|(_, _, passed)| !passed)
                    .map(|(name, _, _)| name.as_str())
                    .collect::<Vec<_>>(),
                [step.name()]
            );
        } else {
            result.unwrap();
        }
    }
}
