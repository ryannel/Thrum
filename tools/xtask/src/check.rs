//! `./dev check` and `./dev check-all`: every step a change needs, each timed, with one verdict.

use std::{
    collections::BTreeSet,
    error::Error,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

use crate::{
    NEXTEST_STORE, TaskResult, cargo, cargo_command,
    check_schedule::{self, NOT_RUN, Step},
    check_web, check_windows,
    cpu_tests::{self, Depth},
    device_tests,
    doc_tests::{self, Examples},
    lane,
    load_verdict::{self, Verdict},
    long_tests::{FeatureTests, MainTierList},
    nextest::{self, PoolWidth, SLOW_TEST_SECONDS, TestTime},
    python_cpu_only, script_suites,
    selection::{
        self, CheckSelection, Graph,
        steps::{self, Part},
    },
};

/// The oldest cargo-nextest the test commands accept; `.config/nextest.toml` names the same.
const NEXTEST_MIN: (u64, u64, u64) = (0, 9, 150);

/// Fails before any step when cargo-nextest is missing or older than [`NEXTEST_MIN`].
pub(crate) fn require_nextest() -> TaskResult {
    let (major, minor, patch) = NEXTEST_MIN;
    let install = format!(
        "the tests need cargo-nextest {major}.{minor}.{patch} or newer; \
         install it with `cargo install --locked cargo-nextest`"
    );
    let found = cargo_command()
        .args(["nextest", "--version"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| nextest_version(&String::from_utf8_lossy(&output.stdout)));
    match found {
        Some(version) if version >= NEXTEST_MIN => Ok(()),
        Some((a, b, c)) => Err(format!("{install} (found {a}.{b}.{c})").into()),
        None => Err(format!("{install} (it is not installed)").into()),
    }
}

/// The version in `cargo-nextest 0.9.150 (d225b1daf 2026-10-26)`.
fn nextest_version(text: &str) -> Option<(u64, u64, u64)> {
    let version = text
        .lines()
        .next()?
        .strip_prefix("cargo-nextest ")?
        .split_whitespace()
        .next()?;
    let mut parts = version.split('-').next()?.split('.').map(str::parse::<u64>);
    Some((
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    ))
}

/// What a check has done so far: each step's wall time, and each test's time.
#[derive(Default)]
pub(crate) struct CheckRecord {
    pub(crate) steps: Vec<(String, Duration, bool)>,
    pub(crate) tests: Vec<TestTime>,
    /// The cases the time limit stopped, after their second run alone.
    pub(crate) retried: Vec<load_verdict::Retried>,
    width: Option<PoolWidth>,
}

impl CheckRecord {
    pub(crate) fn new(width: PoolWidth) -> Self {
        Self {
            width: Some(width),
            ..Self::default()
        }
    }

    /// An empty record for steps that run at the same time as this one's.
    pub(crate) fn beside(&self) -> Self {
        Self {
            width: self.width,
            ..Self::default()
        }
    }

    /// Adds what [`beside`](Self::beside)'s record gathered.
    pub(crate) fn add(&mut self, other: Self) {
        self.steps.extend(other.steps);
        self.tests.extend(other.tests);
        self.retried.extend(other.retried);
    }

    pub(crate) fn step(
        &mut self,
        name: &str,
        work: impl FnOnce(&mut Self) -> TaskResult,
    ) -> TaskResult {
        writeln!(std::io::stdout().lock(), "==> {name}")?;
        let start = Instant::now();
        let result = work(self);
        self.steps
            .push((name.to_owned(), start.elapsed(), result.is_ok()));
        result
    }

    /// A step beside others: what its commands write is printed in one piece when it ends.
    pub(crate) fn captured_step(
        &mut self,
        name: &str,
        work: impl FnOnce(&mut Self) -> TaskResult,
    ) -> TaskResult {
        let start = Instant::now();
        let (result, output) = lane::captured(|| work(self))?;
        let time = start.elapsed();
        self.steps.push((name.to_owned(), time, result.is_ok()));
        let mut out = std::io::stdout().lock();
        writeln!(out, "==> {name}, {:.1} s", time.as_secs_f64())?;
        out.write_all(&output)?;
        result
    }

    /// Runs cargo-nextest with `args` after `cargo nextest run`, then judges its report. A case the
    /// limit stopped runs once more after the others, alone, with the same build and limit, while
    /// the Mac's load is measured.
    pub(crate) fn nextest(
        &mut self,
        root: &Path,
        args: &[&str],
        env: &[(&str, &str)],
    ) -> TaskResult {
        let store = root.join(NEXTEST_STORE);
        let width = self.width.unwrap_or(PoolWidth::One);
        let (ran, xml) = nextest::run(&store, "default", args, width, env)?;
        let mut rerun = load_verdict::NextestRerun {
            junit: store.join(nextest::RERUN_PROFILE).join("junit.xml"),
            command: |case: &load_verdict::Stopped| {
                let filter = load_verdict::exact_filter(&case.name);
                let alone = nextest::serial_args(args, &filter);
                let mut command = nextest::command(nextest::RERUN_PROFILE, &alone, width);
                command.envs(env.iter().copied());
                Ok(command)
            },
        };
        self.judge(
            ran,
            nextest::junit_times(&xml),
            &mut rerun,
            &mut load_verdict::MacProbe::new(),
        )
    }

    /// A pass alone passes a stopped case. One stopped again on a busy Mac is recorded as unjudged
    /// and leaves the step passing, so the command exits 75 only when nothing else failed. One
    /// stopped again on a quiet Mac, an assertion or a runner error fails the step.
    fn judge(
        &mut self,
        ran: TaskResult,
        times: Vec<TestTime>,
        rerun: &mut impl load_verdict::Rerun,
        probe: &mut impl load_verdict::Probe,
    ) -> TaskResult {
        let stopped: Vec<load_verdict::Stopped> = times
            .iter()
            .filter(|test| test.timed_out)
            .map(|test| load_verdict::Stopped {
                name: test.name.clone(),
                first: test.seconds,
                run: 0,
            })
            .collect();
        let other_failure = times.iter().any(|test| test.failed && !test.timed_out)
            || (ran.is_err() && stopped.is_empty());
        for test in &stopped {
            writeln!(
                std::io::stdout().lock(),
                "stopped at its time limit: {}; it runs once more, alone, after the others",
                test.name
            )?;
        }
        let retried = load_verdict::retry_stopped(stopped, nextest::RERUN_SECONDS, rerun, probe)?;
        let verdict = load_verdict::judge(other_failure, &retried);
        self.tests.extend(times);
        self.retried.extend(retried);
        match verdict {
            Verdict::Pass | Verdict::Unjudged => Ok(()),
            Verdict::Fail if other_failure => ran.and(Err("a test failed".into())),
            Verdict::Fail => Err(
                "a stopped test did not pass alone: make it fast, or mark it \
                                  #[ignore = \"long: <why>\"] and list its binary in \
                                  .config/long-tests.txt"
                    .into(),
            ),
        }
    }

    /// The command's exit: a failed step fails it; otherwise a case stopped twice on a busy Mac
    /// leaves it unjudged (75).
    pub(crate) fn exit(&self, result: TaskResult) -> Result<u8, Box<dyn Error>> {
        result?;
        let unjudged: Vec<&str> = self
            .retried
            .iter()
            .filter(|case| case.verdict() == Verdict::Unjudged)
            .map(|case| case.stopped.name.as_str())
            .collect();
        if unjudged.is_empty() {
            return Ok(0);
        }
        writeln!(
            std::io::stderr().lock(),
            "unjudged: the Mac was busy when these were stopped a second time: {}",
            unjudged.join(", ")
        )?;
        Ok(device_tests::EXIT_UNJUDGED)
    }

    /// The closing summary, printed whether the check passed or failed.
    pub(crate) fn summary(&mut self, command: &str, started: Instant) -> TaskResult {
        let mut out = std::io::stdout().lock();
        writeln!(out, "\n{command} step times (wall):")?;
        for (name, elapsed, passed) in &self.steps {
            let mark = if *passed { "" } else { "  FAILED" };
            writeln!(out, "  {:>8.1} s  {name}{mark}", elapsed.as_secs_f64())?;
        }
        writeln!(
            out,
            "  {:>8.1} s  total{}",
            started.elapsed().as_secs_f64(),
            crate::load::average()
                .map_or_else(String::new, |load| format!(", load average {load:.0}"))
        )?;
        if self.tests.is_empty() {
            return Ok(());
        }
        self.tests.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
        writeln!(out, "{} tests ran; the slowest:", self.tests.len())?;
        for (index, test) in self.tests.iter().enumerate() {
            let slow = test.seconds > SLOW_TEST_SECONDS;
            if index >= 5 && !slow {
                break;
            }
            let over = if slow {
                "  (over 10 s: make it fast)"
            } else {
                ""
            };
            writeln!(out, "  {:>8.1} s  {}{over}", test.seconds, test.name)?;
        }
        for line in load_verdict::lines(command, &self.retried) {
            writeln!(out, "{line}")?;
        }
        Ok(())
    }
}

/// `./dev check` for this checkout's change, or with `all`, as `./dev check-all`, every CPU test,
/// script suite and guard control. `replay` runs only the workspace tests its filter matches.
pub(crate) fn run(root: &Path, all: bool, replay: Option<&str>) -> Result<u8, Box<dyn Error>> {
    let started = Instant::now();
    let command = if all {
        "./dev check-all"
    } else {
        "./dev check"
    };
    require_nextest()?;
    let mut record = CheckRecord::new(if all {
        PoolWidth::Machine
    } else {
        PoolWidth::One
    });
    if let Some(filter) = replay {
        let result = record.step(Step::WorkspaceTests.name(), |record| {
            let args = ["--workspace", "-E", filter, "--no-tests=fail"];
            record.nextest(root, &args, &[])
        });
        record.summary(command, started)?;
        return record.exit(result);
    }
    let selection = if all {
        CheckSelection::whole("./dev check-all was asked for".to_owned())
    } else {
        CheckSelection::for_checkout(root)
    };
    for line in &selection.lines {
        writeln!(std::io::stdout().lock(), "{line}")?;
    }
    let graph = Graph::read()?;
    let result = check_schedule::run(
        &mut record,
        &|step| selection.steps.runs_step_for(step, all),
        |step, record| run_step(step, record, root, &graph, &selection, all),
    );
    record.summary(command, started)?;
    record.exit(result)
}

fn run_step(
    step: Step,
    record: &mut CheckRecord,
    root: &Path,
    graph: &Graph,
    chosen: &CheckSelection,
    all: bool,
) -> TaskResult {
    let depth = if all { Depth::All } else { Depth::Check };
    match step {
        Step::Profile2d => guard(
            &chosen.steps,
            "scripts/sim2d_profile.py",
            (Part::Profile2dCheck, Part::Profile2dControls),
            all,
        ),
        Step::SdkSurface => guard(
            &chosen.steps,
            "scripts/sdk_surface.py",
            (Part::SdkSurfaceCheck, Part::SdkSurfaceControls),
            all,
        ),
        Step::SdkGuides => python_cpu_only(&["scripts/test_sdk_guides.py", "--compile"]),
        Step::RepoGuards => python_cpu_only(&["scripts/repo_check.py"]),
        Step::UndeclaredReads => {
            selection::reads::check_workspace(root, graph).map_err(std::io::Error::other)?;
            Ok(())
        }
        Step::ScriptSuites => script_suites::run(&chosen.suites, all),
        Step::GameRulesSuite if chosen.suites.includes(script_suites::GAME_RULES) => {
            script_suites::python(script_suites::GAME_RULES)
        }
        Step::GameRulesSuite => Ok(()),
        Step::Format => cargo(&["fmt", "--all", "--", "--check"]),
        Step::ClippyWorkspace => clippy(&["--workspace", "--all-targets"]),
        Step::ClippyWasm => check_web(),
        Step::CheckWindows => check_windows(),
        Step::ClippyFeatureTests => feature_lint(root, None)?.map_or(Ok(()), |args| {
            clippy(&args.iter().map(String::as_str).collect::<Vec<_>>())
        }),
        Step::BuildFeatureTests => {
            cpu_tests::build_feature_lines(root, graph, chosen.packages.as_ref(), depth)
        }
        Step::WorkspaceTests => {
            let names = chosen.packages.as_ref();
            let ran = cpu_tests::run(record, root, graph, names, depth);
            if ran.is_err() && record.tests.is_empty() {
                // It did not build, and neither will these.
                return ran;
            }
            ran.and(cpu_tests::run_feature_lines(
                record, root, graph, names, depth,
            ))
        }
        Step::DocTests => doc_tests::run(root, graph, chosen.packages.as_ref(), Examples::All),
    }
}

pub(crate) fn clippy(args: &[&str]) -> TaskResult {
    let mut full = vec!["clippy", "--locked", "--offline"];
    full.extend(args);
    full.extend(["--", "-D", "warnings"]);
    cargo(&full)
}

/// The arguments that lint every target of each package a feature line names, with all their features on
/// at once, so the dependency graph is resolved once. With `names`, only those packages' lines count, and
/// there may be none.
pub(crate) fn feature_lint(
    root: &Path,
    names: Option<&BTreeSet<String>>,
) -> Result<Option<Vec<String>>, Box<dyn Error>> {
    let list = MainTierList::read(root)?;
    let mut args: Vec<String> = vec!["--all-targets".into()];
    let mut features = Vec::new();
    let chosen = |entry: &&FeatureTests| names.is_none_or(|names| names.contains(&entry.package));
    for entry in list.features.iter().filter(chosen) {
        if !args.contains(&entry.package) {
            args.extend(["--package".into(), entry.package.clone()]);
        }
        features.extend(entry.named_features());
    }
    args.extend(["--features".into(), features.join(",")]);
    Ok((!features.is_empty()).then_some(args))
}

/// What a guard step runs: its check, and in `./dev check-all` the controls that prove it still
/// refuses. The 2D profile guard's whole check runs there too.
fn guard_actions(
    steps: &steps::Selection,
    check: Part,
    controls: Part,
    all: bool,
) -> Vec<(Part, &'static str, bool)> {
    let action = if check == Part::Profile2dCheck && !all {
        "check-merge"
    } else {
        "check"
    };
    vec![
        (check, action, steps.runs(check)),
        (controls, "controls", all && steps.runs(controls)),
    ]
}

fn guard(
    steps: &steps::Selection,
    script: &str,
    (check, controls): (Part, Part),
    all: bool,
) -> TaskResult {
    for (part, action, active) in guard_actions(steps, check, controls, all) {
        if active {
            python_cpu_only(&[script, action])?;
        } else {
            let why = if action == "controls" && !all {
                "left for ./dev check-all"
            } else {
                NOT_RUN
            };
            writeln!(std::io::stdout().lock(), "{}: {why}", part.name())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load_verdict::fixture::{Ended, FixedLoad, ScriptedRerun, junit};

    #[test]
    fn the_runner_configuration_names_the_store_and_version_the_check_uses() {
        let config = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.config/nextest.toml"),
        )
        .unwrap();
        assert!(config.contains(&format!("dir = \"{NEXTEST_STORE}\"")));
        let (a, b, c) = NEXTEST_MIN;
        assert!(config.contains(&format!("required = \"{a}.{b}.{c}\"")));
        assert_eq!(
            nextest_version("cargo-nextest 0.9.150 (d225b1daf 2026-10-26)\n"),
            Some((0, 9, 150))
        );
        assert_eq!(nextest_version("cargo 1.99.1"), None);
    }

    #[test]
    fn guard_controls_wait_for_check_all() {
        let every = steps::Selection::All(String::new());
        for (all, action, controls) in [(false, "check-merge", false), (true, "check", true)] {
            let actions = guard_actions(&every, Part::Profile2dCheck, Part::Profile2dControls, all);
            assert_eq!(
                actions,
                [
                    (Part::Profile2dCheck, action, true),
                    (Part::Profile2dControls, "controls", controls)
                ]
            );
        }
    }

    /// The step's result and the command's exit code after `cases` and the scripted second runs.
    fn exit(
        cases: &[(&str, &str, f64, Ended)],
        mut rerun: ScriptedRerun,
        mut load: FixedLoad,
    ) -> (Option<u8>, Vec<(String, usize)>, u32) {
        let mut record = CheckRecord::default();
        let failed = cases.iter().any(|case| !matches!(case.3, Ended::Pass));
        let ran = if failed {
            Err("exit 100".into())
        } else {
            Ok(())
        };
        let times = nextest::junit_times(&junit(cases));
        let result = record.judge(ran, times, &mut rerun, &mut load);
        (record.exit(result).ok(), rerun.started, load.samples)
    }

    #[test]
    fn a_stopped_case_is_judged_by_its_run_alone_and_the_load() {
        let slow = ("p::it", "slow", 10.0, Ended::Stopped);
        let rerun = |seconds, timed_out| {
            ScriptedRerun::default().with("p::it slow", seconds, timed_out, false)
        };
        let (code, started, _) = exit(&[slow], rerun(2.0, false), FixedLoad::quiet());
        assert_eq!(code, Some(0));
        assert_eq!(started, [("p::it slow".to_owned(), 0)]);
        let (code, _, _) = exit(&[slow], rerun(30.0, true), FixedLoad::busy());
        assert_eq!(code, Some(75));
        let (code, _, _) = exit(&[slow], rerun(30.0, true), FixedLoad::quiet());
        assert_eq!(code, None);
        // An assertion fails whatever the load, and is not run again.
        let wrong = ("p::it", "wrong", 0.1, Ended::Assertion);
        let (code, started, _) = exit(&[slow, wrong], rerun(30.0, true), FixedLoad::busy());
        assert_eq!(code, None);
        assert_eq!(started.len(), 1);
        let (code, _, samples) = exit(
            &[("p::it", "fast", 0.1, Ended::Pass)],
            ScriptedRerun::default(),
            FixedLoad::busy(),
        );
        assert_eq!((code, samples), (Some(0), 0));
    }
}
