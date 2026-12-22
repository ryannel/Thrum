use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};

#[cfg(unix)]
use std::os::unix::process::CommandExt;

use super::*;

/// The schedule with every step selected, as before GATE-TIME WP38.
fn run(
    record: &mut CheckRecord,
    draw_probe: bool,
    overlap: bool,
    on_failure: OnFailure,
    dispatch: impl Fn(Step, &mut CheckRecord) -> TaskResult + Sync,
) -> TaskResult {
    run_selected(record, draw_probe, overlap, on_failure, &|_| true, dispatch)
}

const PREFLIGHT_NAMES: &[&str] = &[
    "exact-baseline reference guard",
    "repository guards",
    "undeclared-read guard",
];
const INDEPENDENT_NAMES: &[&str] = &["script suites"];
const GAME_RULES_NAMES: &[&str] = &["external game rules suite"];
const FORMAT_NAMES: &[&str] = &["rustfmt"];
const RUST_NAMES: &[&str] = &[
    "Clippy, wasm",
    "type-check, windows",
    "Clippy, workspace",
    "Clippy, tests behind a feature",
    "2D profile guard",
    "game SDK surface guard",
    "SDK guide examples",
    "tests, side by side",
    "doc tests",
];
const MODES: [OnFailure; 2] = [OnFailure::ReportAll, OnFailure::StopAtFirst];

/// Every step that runs Cargo or Python that may compile. Only the guards and rustfmt do not.
fn compiles(step: Step) -> bool {
    !PREFLIGHT.contains(&step) && step != Step::Format
}

#[test]
fn merge_check_step_schedule_dispatches_each_selection() {
    assert_eq!(AFTER_TEST_BUILD, &RUST[..AFTER_TEST_BUILD.len()]);
    for on_failure in MODES {
        for draw_probe in [false, true] {
            let mut rust = RUST_NAMES.to_vec();
            if draw_probe {
                rust.push("draw-probe tests");
            }
            exercise(on_failure, draw_probe, None, &rust, INDEPENDENT_NAMES);
        }
    }
}

#[test]
fn merge_check_step_schedule_propagates_either_lanes_failure() {
    let all = [RUST_NAMES, &["draw-probe tests"]].concat();
    let mode = OnFailure::ReportAll;
    exercise(
        mode,
        true,
        Some(Step::ScriptSuites),
        &all,
        INDEPENDENT_NAMES,
    );
    exercise(
        mode,
        true,
        Some(Step::ClippyWasm),
        &RUST_NAMES[..1],
        INDEPENDENT_NAMES,
    );
    exercise(
        mode,
        true,
        Some(Step::GameRulesSuite),
        &all,
        INDEPENDENT_NAMES,
    );
    exercise(mode, true, Some(Step::Format), &all, INDEPENDENT_NAMES);
}

#[test]
fn overlapped_success_runs_every_selected_check_once() {
    for on_failure in MODES {
        for draw_probe in [false, true] {
            let seen = Mutex::new(Vec::new());
            let mut record = CheckRecord::default();
            run(&mut record, draw_probe, true, on_failure, |step, record| {
                seen.lock().unwrap().push(step.name());
                if step == Step::WorkspaceTests {
                    record.test_build_release.take().unwrap().send(()).unwrap();
                }
                Ok(())
            })
            .unwrap();
            let seen = seen.into_inner().unwrap();
            let expected = selected(draw_probe);
            assert_eq!(seen.len(), expected.len());
            assert_eq!(&seen[..PREFLIGHT_NAMES.len()], PREFLIGHT_NAMES);
            for name in expected {
                assert_eq!(seen.iter().filter(|found| **found == name).count(), 1);
            }
        }
    }
}

#[test]
fn rejecting_guards_never_start_expensive_lanes() {
    for on_failure in MODES {
        for overlap in [false, true] {
            for failure in PREFLIGHT {
                let mut record = CheckRecord::default();
                let seen = Mutex::new(Vec::new());
                assert!(
                    run(&mut record, true, overlap, on_failure, |step, _| {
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
}

/// (1) rustfmt is dispatched no later than any step that compiles, in both modes and both
/// schedules, by the schedule's own record of dispatch.
#[test]
fn first_failure_schedule_dispatches_rustfmt_before_any_compiling_step() {
    for on_failure in MODES {
        for overlap in [false, true] {
            let mut record = CheckRecord::default();
            run(&mut record, true, overlap, on_failure, |step, record| {
                release_after_build(step, record);
                Ok(())
            })
            .unwrap();
            let format = record
                .dispatched
                .iter()
                .position(|step| *step == Step::Format)
                .unwrap();
            let first_compile = record
                .dispatched
                .iter()
                .position(|step| compiles(*step))
                .unwrap();
            assert!(
                format < first_compile,
                "{on_failure:?}, overlap {overlap}: {:?}",
                record.dispatched
            );
        }
    }
}

/// These fixtures intentionally stop every descendant. In libtest, give each
/// its own process so it cannot kill a sibling test's Cargo or Git subprocess.
fn isolated() -> bool {
    if std::env::var_os("NEXTEST").is_some() || std::env::var_os("THRUM_STOP_FIXTURE").is_some() {
        return true;
    }
    let thread = thread::current();
    let name = thread.name().expect("named libtest thread");
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name])
        .env("THRUM_STOP_FIXTURE", "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

/// (2) When rustfmt fails, no step that had not started is dispatched: neither when it fails
/// before the other lanes begin, nor when it fails while their first steps run, which are then
/// stopped. (4) The error names rustfmt alone.
#[test]
fn first_failure_of_rustfmt_dispatches_no_step_that_had_not_started() {
    if !isolated() {
        return;
    }
    for overlap in [false, true] {
        let first_rust = if overlap {
            Step::WorkspaceTests
        } else {
            Step::ClippyWasm
        };
        // rustfmt fails at once: at most the first step of each other lane may have begun.
        let fixture = Fixture::default();
        let error = fixture.run(overlap, |step, fixture| match step {
            Step::Format => Err("stand-in rustfmt failed".into()),
            _ => fixture.minute_long(step, None),
        });
        assert_eq!(error.unwrap_err(), "rustfmt: stand-in rustfmt failed");
        let started = fixture.dispatched();
        let may_start = [Step::ScriptSuites, Step::GameRulesSuite, first_rust];
        assert!(
            started[..4]
                == [
                    Step::ExactBaseline,
                    Step::RepoGuards,
                    Step::UndeclaredReads,
                    Step::Format
                ]
                && started[4..].iter().all(|step| may_start.contains(step)),
            "overlap {overlap}: {started:?}"
        );
        fixture.assert_all_stopped();

        // rustfmt fails while the three other lanes run: those steps are stopped, nothing else starts.
        let fixture = Fixture::default();
        let (running, on_running) = mpsc::channel();
        let on_running = Mutex::new(on_running);
        let error = fixture.run(overlap, |step, fixture| match step {
            Step::Format => {
                let on_running = on_running.lock().unwrap();
                for _ in 0..3 {
                    on_running.recv_timeout(Duration::from_secs(20))?;
                }
                Err("stand-in rustfmt failed".into())
            }
            _ => fixture.minute_long(step, Some(&running)),
        });
        assert_eq!(error.unwrap_err(), "rustfmt: stand-in rustfmt failed");
        let mut started = fixture.dispatched();
        started[4..].sort_by_key(|step| step.name());
        let mut expected = vec![
            Step::ExactBaseline,
            Step::RepoGuards,
            Step::UndeclaredReads,
            Step::Format,
        ];
        let mut others = may_start.to_vec();
        others.sort_by_key(|step| step.name());
        expected.extend(others);
        assert_eq!(started, expected, "overlap {overlap}");
        fixture.assert_all_stopped();
    }
}

/// (3) A step that fails in one lane while steps run in two others stops those steps, and no
/// later step of any lane is dispatched. (4) The error names the failed step and no other.
#[test]
fn first_failure_in_one_lane_stops_the_steps_running_in_two_others() {
    if !isolated() {
        return;
    }
    for overlap in [false, true] {
        let first_rust = if overlap {
            Step::WorkspaceTests
        } else {
            Step::ClippyWasm
        };
        let fixture = Fixture::default();
        let (running, on_running) = mpsc::channel();
        let on_running = Mutex::new(on_running);
        let started = Instant::now();
        let error = fixture.run(overlap, |step, fixture| match step {
            Step::Format => Ok(()),
            Step::ScriptSuites => {
                let on_running = on_running.lock().unwrap();
                for _ in 0..2 {
                    on_running.recv_timeout(Duration::from_secs(20))?;
                }
                Err("stand-in suite failed".into())
            }
            _ => fixture.minute_long(step, Some(&running)),
        });
        assert_eq!(error.unwrap_err(), "script suites: stand-in suite failed");
        // The running steps were stopped, not waited for.
        assert!(started.elapsed() < Duration::from_secs(40));
        let mut dispatched = fixture.dispatched();
        dispatched.sort_by_key(|step| step.name());
        let mut expected = [
            Step::ExactBaseline,
            Step::RepoGuards,
            Step::UndeclaredReads,
            Step::Format,
            Step::ScriptSuites,
            Step::GameRulesSuite,
            first_rust,
        ];
        expected.sort_by_key(|step| step.name());
        assert_eq!(dispatched, expected, "overlap {overlap}");
        let record = fixture.record.into_inner().unwrap();
        let failed: Vec<_> = record
            .iter()
            .filter(|(_, _, passed)| !passed)
            .map(|(name, _, _)| name.as_str())
            .collect();
        let mut stopped = [
            format!("{}{STOPPED}", Step::GameRulesSuite.name()),
            format!("{}{STOPPED}", first_rust.name()),
        ];
        stopped.sort();
        let mut failed_sorted = failed.clone();
        failed_sorted.sort_unstable();
        let mut expected_failed = vec!["script suites", &stopped[0], &stopped[1]];
        expected_failed.sort_unstable();
        assert_eq!(failed_sorted, expected_failed, "overlap {overlap}");
        assert_minute_long_children_dead(&fixture.children.into_inner().unwrap());
    }
}

/// (5) A step whose child would run for a minute, in a process group of its own as Nextest
/// gives each test, is stopped together with that child when another step fails, and neither
/// is alive when the check returns.
#[test]
fn first_failure_stops_a_running_step_together_with_its_minute_long_child() {
    if !isolated() {
        return;
    }
    let fixture = Fixture::default();
    let (running, on_running) = mpsc::channel();
    let on_running = Mutex::new(on_running);
    let started = Instant::now();
    let error = fixture.run(false, |step, fixture| match step {
        Step::GameRulesSuite => fixture.minute_long(step, Some(&running)),
        Step::ScriptSuites => {
            on_running
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(20))?;
            Err("stand-in suite failed".into())
        }
        _ => Ok(()),
    });
    assert_eq!(error.unwrap_err(), "script suites: stand-in suite failed");
    assert!(started.elapsed() < Duration::from_secs(40));
    let children = fixture.children.into_inner().unwrap();
    assert_eq!(children.len(), 1);
    assert_minute_long_children_dead(&children);
}

/// (6) When every step passes, each selected step is dispatched exactly once.
#[test]
fn first_failure_mode_dispatches_each_selected_step_once_when_every_step_passes() {
    for overlap in [false, true] {
        for draw_probe in [false, true] {
            let seen = Mutex::new(Vec::new());
            let mut record = CheckRecord::default();
            run(
                &mut record,
                draw_probe,
                overlap,
                OnFailure::StopAtFirst,
                |step, record| {
                    seen.lock().unwrap().push(step.name());
                    release_after_build(step, record);
                    Ok(())
                },
            )
            .unwrap();
            let mut seen = seen.into_inner().unwrap();
            seen.sort_unstable();
            let mut expected = selected(draw_probe);
            expected.sort_unstable();
            assert_eq!(seen, expected, "overlap {overlap}, draw probe {draw_probe}");
            let mut dispatched: Vec<_> = record.dispatched.iter().map(|step| step.name()).collect();
            dispatched.sort_unstable();
            assert_eq!(dispatched, expected);
            assert!(record.steps.iter().all(|(_, _, passed)| *passed));
        }
    }
}

/// (7) Without the merge's variable, a failed step in one lane leaves the other lanes to finish,
/// and the error names every failed step.
#[test]
fn without_first_failure_every_lane_finishes_and_every_failure_is_named() {
    for overlap in [false, true] {
        let seen = Mutex::new(Vec::new());
        let mut record = CheckRecord::default();
        let failing = [Step::Format, Step::ScriptSuites, Step::DocTests];
        let error = run(
            &mut record,
            true,
            overlap,
            OnFailure::ReportAll,
            |step, record| {
                seen.lock().unwrap().push(step);
                release_after_build(step, record);
                if failing.contains(&step) {
                    Err("stand-in failed".into())
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err()
        .to_string();
        for step in failing {
            assert!(
                error.contains(&format!("{}: stand-in failed", step.name())),
                "{error}"
            );
        }
        assert_eq!(error.lines().count(), failing.len(), "{error}");
        let seen = seen.into_inner().unwrap();
        // The external rules lane finished, and the workspace lane ran on to its last step.
        assert!(seen.contains(&Step::GameRulesSuite));
        assert!(seen.contains(&Step::WorkspaceTests));
        assert!(
            record
                .steps
                .iter()
                .all(|(name, _, _)| !name.ends_with(STOPPED))
        );
    }
}

/// The names of every step a check with nothing failing dispatches.
fn selected(draw_probe: bool) -> Vec<&'static str> {
    [
        PREFLIGHT_NAMES,
        FORMAT_NAMES,
        INDEPENDENT_NAMES,
        GAME_RULES_NAMES,
        RUST_NAMES,
        if draw_probe {
            &["draw-probe tests"]
        } else {
            &[]
        },
    ]
    .concat()
}

/// The overlapped schedule's test step releases the post-build lane, as the real one does.
fn release_after_build(step: Step, record: &mut CheckRecord) {
    if step == Step::WorkspaceTests
        && let Some(release) = record.test_build_release.take()
    {
        let _ = release.send(());
    }
}

/// Stand-in steps under [`OnFailure::StopAtFirst`], with the processes they started.
#[derive(Default)]
struct Fixture {
    record: Mutex<Vec<(String, Duration, bool)>>,
    dispatched: Mutex<Vec<Step>>,
    /// Each minute-long stand-in's shell and the `sleep` it started.
    children: Mutex<Vec<(u32, u32)>>,
}

impl Fixture {
    fn run(
        &self,
        overlap: bool,
        step: impl Fn(Step, &Self) -> TaskResult + Sync,
    ) -> Result<(), String> {
        let mut record = CheckRecord::default();
        let result = run(
            &mut record,
            true,
            overlap,
            OnFailure::StopAtFirst,
            |stand_in, _| {
                // The guards pass at once, so each case starts with every lane able to run.
                if PREFLIGHT.contains(&stand_in) {
                    Ok(())
                } else {
                    step(stand_in, self)
                }
            },
        );
        *self.record.lock().unwrap() = record.steps;
        *self.dispatched.lock().unwrap() = record.dispatched;
        result.map_err(|error| error.to_string())
    }

    fn dispatched(&self) -> Vec<Step> {
        self.dispatched.lock().unwrap().clone()
    }

    /// Starts a shell, in a process group of its own, that starts `sleep 60` and waits for it,
    /// tells `running` once both exist, and fails unless the shell exits successfully.
    fn minute_long(&self, step: Step, running: Option<&mpsc::Sender<()>>) -> TaskResult {
        let mut command = Command::new("sh");
        command.args(["-c", "sleep 60 & echo $!; wait"]);
        // Its own process group, as the check's commands have; these tests run on the Mac, and
        // the cross-target check only type-checks them for Windows.
        #[cfg(unix)]
        command.process_group(0);
        let mut shell = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut line = String::new();
        BufReader::new(shell.stdout.take().ok_or("no stdout")?).read_line(&mut line)?;
        let sleep = line.trim().parse()?;
        self.children.lock().unwrap().push((shell.id(), sleep));
        if let Some(running) = running {
            running.send(())?;
        }
        let status = shell.wait()?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("{} stand-in ended ({status})", step.name()).into())
        }
    }

    fn assert_all_stopped(&self) {
        assert_minute_long_children_dead(&self.children.lock().unwrap());
    }
}

fn assert_minute_long_children_dead(children: &[(u32, u32)]) {
    if children.is_empty() {
        return;
    }
    let list = children
        .iter()
        .flat_map(|&(shell, sleep)| [shell, sleep])
        .map(|pid| pid.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let output = Command::new("ps")
        .args(["-o", "pid=,stat=", "-p", &list])
        .output()
        .unwrap();
    let mut alive = HashMap::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let mut fields = line.split_whitespace();
        if let (Some(pid), Some(stat)) = (fields.next(), fields.next())
            && let Ok(pid) = pid.parse::<u32>()
            && !stat.starts_with('Z')
        {
            alive.insert(pid, stat.to_owned());
        }
    }
    for &(shell, sleep) in children {
        assert!(!alive.contains_key(&shell), "shell {shell} is alive");
        assert!(!alive.contains_key(&sleep), "sleep {sleep} is alive");
    }
}

fn exercise(
    on_failure: OnFailure,
    draw_probe: bool,
    failure: Option<Step>,
    rust: &[&str],
    independent: &[&str],
) {
    let dispatched = Mutex::new(HashMap::<_, Vec<_>>::new());
    let (rust_started, on_rust_start) = mpsc::channel();
    let (independent_started, on_independent_start) = mpsc::channel();
    let (rules_started, on_rules_start) = mpsc::channel();
    let on_rust_start = Mutex::new(on_rust_start);
    let on_independent_start = Mutex::new(on_independent_start);
    let on_rules_start = Mutex::new(on_rules_start);
    let mut record = CheckRecord::default();
    let result = run(&mut record, draw_probe, false, on_failure, |step, _| {
        // The workspace lane waits for both workers to start. A serial
        // scheduler fails a bounded wait even if it later runs every lane.
        match step {
            Step::ClippyWasm => {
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
    let mut expected = [independent, GAME_RULES_NAMES, FORMAT_NAMES];
    expected.sort_unstable();
    assert_eq!(workers, expected);
    assert_eq!(
        record
            .steps
            .iter()
            .map(|(name, _, _)| name.as_str())
            .collect::<Vec<_>>(),
        [
            PREFLIGHT_NAMES,
            rust,
            FORMAT_NAMES,
            independent,
            GAME_RULES_NAMES
        ]
        .concat()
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

#[test]
fn step_selection_dispatches_no_step_it_leaves_out_and_runs_a_guard_without_the_test_build() {
    // A change to the 2D profile guard's script: no step that compiles the workspace runs, and
    // the guard still runs although the overlapped schedule would wait for the test build.
    let chosen = [
        Step::ExactBaseline,
        Step::RepoGuards,
        Step::ScriptSuites,
        Step::GameRulesSuite,
        Step::Profile2d,
    ];
    for (overlap, on_failure) in [false, true]
        .into_iter()
        .flat_map(|o| MODES.map(|m| (o, m)))
    {
        let mut record = CheckRecord::default();
        let result = run_selected(
            &mut record,
            false,
            overlap,
            on_failure,
            &|step| chosen.contains(&step),
            |step, record| {
                release_after_build(step, record);
                Ok(())
            },
        );
        assert!(result.is_ok(), "{result:?}");
        let mut dispatched = record.dispatched.clone();
        dispatched.sort_by_key(|step| step.name());
        let mut expected = chosen.to_vec();
        expected.sort_by_key(|step| step.name());
        assert_eq!(dispatched, expected, "overlap {overlap}, {on_failure:?}");
        assert!(
            record
                .steps
                .iter()
                .all(|(name, _, _)| chosen.iter().any(|step| step.name() == name)),
            "{:?}",
            record.steps
        );
    }
}

#[test]
fn windows_type_check_is_scheduled_with_the_cargo_metadata_writers() {
    for lane in [RUST, AFTER_TEST_BUILD] {
        assert_eq!(&lane[..2], [Step::ClippyWasm, Step::CheckWindows]);
    }
    assert_eq!(Step::CheckWindows.name(), "type-check, windows");
    assert!(compiles(Step::CheckWindows));
}
