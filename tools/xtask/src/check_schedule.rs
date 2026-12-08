//! The contributor check's workspace, guard and external game-rules lanes.

use std::{io::Write, thread};

use crate::{CheckRecord, TaskResult};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    Profile2d,
    SdkSurface,
    SdkGuides,
    ExactBaseline,
    RepoGuards,
    ScriptSuites,
    GameRulesSuite,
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
            Self::SdkGuides => "SDK guide examples",
            Self::ExactBaseline => "exact-baseline reference guard",
            Self::RepoGuards => "repository guards",
            Self::ScriptSuites => "script suites",
            Self::GameRulesSuite => "external game rules suite",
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
// The remaining suites run serially with each other and use isolated fixtures.
const PREFLIGHT: &[Step] = &[Step::ExactBaseline, Step::RepoGuards];
const INDEPENDENT: &[Step] = &[Step::ScriptSuites];

// The external rules suite reuses intermediates in its own Cargo build directory
// (target/game-rules-tests) under its own lease and links into a private temporary target.
const GAME_RULES: &[Step] = &[Step::GameRulesSuite];

// Keep workspace Cargo writers ordered, including the profile and SDK guards. The profile
// controls reuse their private workspaces. SDK rustdoc JSON and the Nextest JUnit store
// both live under the workspace target, and each Nextest pass reads its report before reuse.
const RUST: &[Step] = &[
    Step::Profile2d,
    Step::SdkSurface,
    Step::SdkGuides,
    Step::Format,
    Step::ClippyWorkspace,
    Step::ClippyWasm,
    Step::ClippyFeatureTests,
    Step::WorkspaceTests,
    Step::DocTests,
];

// These commands write Clippy metadata, explicit cross-target check products
// or SDK guard documents, not the native test executables. They retain their
// existing cache paths and wait for the native test build to release the target.
// Cargo subprocesses of the overlapping Nextest passes use separate output paths.
const AFTER_TEST_BUILD: &[Step] = &[
    Step::Profile2d,
    Step::SdkSurface,
    Step::SdkGuides,
    Step::ClippyWasm,
    Step::ClippyWorkspace,
    Step::ClippyFeatureTests,
];

pub(crate) fn run(
    record: &mut CheckRecord,
    draw_probe: bool,
    overlap: bool,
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
    // A failed acceptance guard makes the expensive lanes unnecessary.
    lane(record, PREFLIGHT)?;
    thread::scope(|scope| {
        let background = |name: &str, steps: &'static [Step]| {
            thread::Builder::new()
                .name(name.into())
                .spawn_scoped(scope, move || {
                    let mut record = CheckRecord::default();
                    let result = lane(&mut record, steps);
                    (record.steps, result)
                })
        };
        let guards = background("check-guards-and-suites", INDEPENDENT)?;
        let rules = background("check-external-game-rules", GAME_RULES)?;
        let after_build = if overlap {
            let (release, ready) = std::sync::mpsc::channel();
            record.test_build_release = Some(release);
            Some(
                thread::Builder::new()
                    .name("check-after-test-build".into())
                    .spawn_scoped(scope, move || {
                        let mut record = CheckRecord::default();
                        let result = lane(&mut record, &[Step::Format]).and_then(|()| {
                            if ready.recv().is_ok() {
                                lane(&mut record, AFTER_TEST_BUILD)
                            } else {
                                Ok(())
                            }
                        });
                        (record.steps, result)
                    })?,
            )
        } else {
            None
        };
        let rust = if let Some(worker) = after_build {
            let tests = lane(record, &[Step::WorkspaceTests]);
            // A failed build never signals readiness. Unblock the waiting lane even then.
            drop(record.test_build_release.take());
            let (steps, controls) = worker.join().map_err(|_| "post-build checks panicked")?;
            record.steps.extend(steps);
            tests
                .and(controls)
                .and_then(|()| lane(record, &[Step::DocTests]))
        } else {
            lane(record, RUST)
        };
        let rust = rust.and_then(|()| {
            if draw_probe {
                lane(record, &[Step::DrawProbe])
            } else {
                writeln!(
                    std::io::stdout().lock(),
                    "==> draw-probe tests: not run, because merge and workspace checks are CPU-only (./dev gpu-tests covers device cases)"
                )
                .map_err(|error| error.to_string())
            }
        });
        let mut errors: Vec<_> = rust.err().into_iter().collect();
        for (worker, name) in [(guards, "guard and suite"), (rules, "external game rules")] {
            match worker.join() {
                Ok((steps, result)) => {
                    record.steps.extend(steps);
                    errors.extend(result.err());
                }
                Err(_) => errors.push(format!("check {name} worker panicked")),
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("\n").into())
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

    const PREFLIGHT_NAMES: &[&str] = &["exact-baseline reference guard", "repository guards"];
    const INDEPENDENT_NAMES: &[&str] = &["script suites"];
    const GAME_RULES_NAMES: &[&str] = &["external game rules suite"];
    const RUST_NAMES: &[&str] = &[
        "2D profile guard",
        "game SDK surface guard",
        "SDK guide examples",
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
            &RUST_NAMES[..6],
            INDEPENDENT_NAMES,
        );
        exercise(
            true,
            Some(Step::GameRulesSuite),
            &[RUST_NAMES, &["draw-probe tests"]].concat(),
            INDEPENDENT_NAMES,
        );
    }

    #[test]
    fn overlapped_success_runs_every_selected_check_once() {
        for draw_probe in [false, true] {
            let seen = Mutex::new(Vec::new());
            let mut record = CheckRecord::default();
            run(&mut record, draw_probe, true, |step, record| {
                seen.lock().unwrap().push(step.name());
                if step == Step::WorkspaceTests {
                    record.test_build_release.take().unwrap().send(()).unwrap();
                }
                Ok(())
            })
            .unwrap();
            let seen = seen.into_inner().unwrap();
            let expected = [
                PREFLIGHT_NAMES,
                INDEPENDENT_NAMES,
                GAME_RULES_NAMES,
                RUST_NAMES,
                if draw_probe {
                    &["draw-probe tests"]
                } else {
                    &[]
                },
            ]
            .concat();
            assert_eq!(seen.len(), expected.len());
            assert_eq!(&seen[..PREFLIGHT_NAMES.len()], PREFLIGHT_NAMES);
            for name in expected {
                assert_eq!(seen.iter().filter(|found| **found == name).count(), 1);
            }
        }
    }

    #[test]
    fn rejecting_guards_never_start_expensive_lanes() {
        for overlap in [false, true] {
            for failure in PREFLIGHT {
                let mut record = CheckRecord::default();
                let seen = Mutex::new(Vec::new());
                assert!(
                    run(&mut record, true, overlap, |step, _| {
                        seen.lock().unwrap().push(step);
                        if step == *failure {
                            Err("rejected".into())
                        } else {
                            Ok(())
                        }
                    })
                    .is_err()
                );
                let seen = seen.into_inner().unwrap();
                assert_eq!(seen.last(), Some(failure));
                assert!(seen.iter().all(|step| PREFLIGHT.contains(step)));
            }
        }
    }

    fn exercise(draw_probe: bool, failure: Option<Step>, rust: &[&str], independent: &[&str]) {
        let dispatched = Mutex::new(HashMap::<_, Vec<_>>::new());
        let (rust_started, on_rust_start) = mpsc::channel();
        let (independent_started, on_independent_start) = mpsc::channel();
        let (rules_started, on_rules_start) = mpsc::channel();
        let on_rust_start = Mutex::new(on_rust_start);
        let on_independent_start = Mutex::new(on_independent_start);
        let on_rules_start = Mutex::new(on_rules_start);
        let mut record = CheckRecord::default();
        let result = run(&mut record, draw_probe, false, |step, _| {
            // The workspace lane waits for both workers to start. A serial
            // scheduler fails a bounded wait even if it later runs every lane.
            match step {
                Step::Profile2d => {
                    rust_started.send(())?;
                    on_independent_start
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(1))?;
                    on_rules_start
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(1))?;
                }
                Step::ScriptSuites => {
                    independent_started.send(())?;
                    on_rust_start
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(1))?;
                }
                Step::GameRulesSuite => rules_started.send(())?,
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
        assert_eq!(
            dispatched.remove(&rust_thread).unwrap(),
            [PREFLIGHT_NAMES, rust].concat()
        );
        let mut workers: Vec<_> = dispatched.into_values().collect();
        workers.sort_unstable();
        let mut expected = [independent, GAME_RULES_NAMES];
        expected.sort_unstable();
        assert_eq!(workers, expected);
        assert_eq!(
            record
                .steps
                .iter()
                .map(|(name, _, _)| name.as_str())
                .collect::<Vec<_>>(),
            [PREFLIGHT_NAMES, rust, independent, GAME_RULES_NAMES].concat()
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
