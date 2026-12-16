//! Reading cargo-nextest's JUnit report for `./dev check`, and running once more, alone, each test
//! the limit on one test stopped side by side (GATE-TIME mechanism 13).

use std::{
    error::Error,
    io::{self, BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

use crate::{
    NEXTEST_STORE, TaskResult,
    merge_retry::{Load, Overlap, RetryReport},
};

/// Rayon's default pool width for a test process. `./dev check` runs every test one thread wide on
/// both passes, so a loaded Mac does not stall a pool's joins on workers it has not scheduled; a
/// test that proves a many-thread route asks for its width itself (GATE-TIME WP35). The other test
/// commands keep the machine's width, so main still exercises the default pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PoolWidth {
    One,
    Machine,
}

pub(crate) const POOL_WIDTH_VARIABLE: &str = "RAYON_NUM_THREADS";

impl PoolWidth {
    pub(crate) fn apply(self, command: &mut Command) {
        match self {
            Self::One => command.env(POOL_WIDTH_VARIABLE, "1"),
            Self::Machine => command.env_remove(POOL_WIDTH_VARIABLE),
        };
    }
}

/// One test's result from cargo-nextest's JUnit report.
pub(crate) struct TestTime {
    /// `<package>::<binary> <test>`, as cargo-nextest names it.
    pub(crate) name: String,
    pub(crate) seconds: f64,
    pub(crate) timed_out: bool,
    /// Failed in any way, a stop by the limit included.
    pub(crate) failed: bool,
    /// Run in the draw-probe pass, a second build of one binary, rather than the workspace pass.
    pub(crate) probe: bool,
    pub(crate) retry: Option<RetryReport>,
}

/// The value of `attribute="..."` in one XML start tag, unescaped.
fn xml_attribute(tag: &str, attribute: &str) -> Option<String> {
    let start = tag.find(&format!(" {attribute}=\""))? + attribute.len() + 3;
    let value = &tag[start..start + tag[start..].find('"')?];
    let mut text = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        text.push_str(&rest[..at]);
        rest = &rest[at..];
        let entity = [
            ("&lt;", '<'),
            ("&gt;", '>'),
            ("&quot;", '"'),
            ("&apos;", '\''),
            ("&amp;", '&'),
        ]
        .into_iter()
        .find(|(entity, _)| rest.starts_with(entity));
        let (skip, character) = entity.map_or((1, '&'), |(entity, c)| (entity.len(), c));
        text.push(character);
        rest = &rest[skip..];
    }
    text.push_str(rest);
    Some(text)
}

/// Every test case of a cargo-nextest JUnit report. A case whose failure says it timed out was
/// stopped by the slow-test limit of `.config/nextest.toml`.
pub(crate) fn junit_times(xml: &str) -> Vec<TestTime> {
    cases(xml).map(|(time, _)| time).collect()
}

/// Every test case of a cargo-nextest JUnit report together with whether its body reported a
/// `thrum-gpu-skip:` marker (or a JUnit `<skipped` element).
pub(crate) fn junit_cases_with_skip(xml: &str) -> Vec<(TestTime, bool)> {
    cases(xml)
        .map(|(time, body)| {
            let gpu_skipped = body.contains("thrum-gpu-skip:") || body.contains("<skipped");
            (time, gpu_skipped)
        })
        .collect()
}

fn cases(xml: &str) -> impl Iterator<Item = (TestTime, &str)> {
    xml.split("<testcase ").skip(1).filter_map(|case| {
        // The leading space lets the first attribute match like the others.
        let tag = format!(" {}", &case[..case.find('>').unwrap_or(case.len())]);
        let body = &case[..case.find("</testcase>").unwrap_or(case.len())];
        let (Some(name), Some(class)) = (
            xml_attribute(&tag, "name"),
            xml_attribute(&tag, "classname"),
        ) else {
            return None;
        };
        // A setup script is reported as a JUnit case, but it does not run
        // inside our per-test wrapper. Nextest itself handles its exit status.
        if class.starts_with("@setup-script:") {
            return None;
        }
        Some((
            TestTime {
                name: format!("{class} {name}"),
                seconds: xml_attribute(&tag, "time")
                    .and_then(|time| time.parse().ok())
                    .unwrap_or(f64::NAN),
                // Nextest can put a panic message before the type when the
                // timeout kills a child while the test waits for its reply.
                timed_out: body
                    .split_once("<failure")
                    .and_then(|(_, attrs)| attrs.split_once('>'))
                    .and_then(|(tag, _)| xml_attribute(tag, "type"))
                    .as_deref()
                    == Some("test timeout"),
                failed: body.contains("<failure")
                    || body.contains("<error")
                    || body.contains("<skipped"),
                probe: false,
                retry: RetryReport::parse(body),
            },
            body,
        ))
    })
}

/// The admitted profile measures execution in its wrapper. A Nextest timeout of the wrapper
/// itself or a missing/inconsistent execution report makes the entire first pass fail closed.
pub(crate) fn first_pass_times(xml: &str, admitted: bool) -> Result<Vec<TestTime>, Box<dyn Error>> {
    if !admitted {
        return Ok(junit_times(xml));
    }
    cases(xml)
        .map(|(mut time, body)| {
            let (outcome, seconds) = first_execution(body)
                .ok_or_else(|| format!("missing first-pass execution report for {}", time.name))?;
            if time.timed_out || time.failed == (outcome == "pass") {
                return Err(format!("inconsistent first-pass verdict for {}", time.name).into());
            }
            time.seconds = seconds;
            time.timed_out = outcome == "timeout";
            Ok(time)
        })
        .collect()
}

/// Earliest actual execution (not Nextest dispatch or admission) in this batch.
pub(crate) fn first_execution_start(xml: &str) -> Option<f64> {
    cases(xml)
        .filter_map(|(_, body)| {
            let (_, report) = body.rsplit_once(FIRST_REPORT)?;
            report
                .lines()
                .next()?
                .split_whitespace()
                .nth(4)?
                .parse::<u64>()
                .ok()
        })
        .min()
        .map(|nanos| Duration::from_nanos(nanos).as_secs_f64())
}

fn first_execution(body: &str) -> Option<(&str, f64)> {
    let (_, report) = body.rsplit_once(FIRST_REPORT)?;
    let mut fields = report.lines().next()?.split_whitespace();
    let outcome = fields.next()?;
    let elapsed = Duration::from_nanos(fields.next()?.parse().ok()?);
    match outcome {
        "pass" if elapsed <= FAST_TEST_LIMIT => Some((outcome, elapsed.as_secs_f64())),
        "timeout" if elapsed >= FAST_TEST_LIMIT => Some((outcome, elapsed.as_secs_f64())),
        "failure" => Some((outcome, elapsed.as_secs_f64())),
        _ => None,
    }
}

pub(crate) const FIRST_REPORT: &str = "thrum merge first: ";

/// Above this a test is reported as slow; ten seconds is the merge tier's bound for one test, and
/// `.config/nextest.toml` stops a test that is not exempt at the same time.
pub(crate) const FAST_TEST_LIMIT: Duration = Duration::from_secs(10);
pub(crate) const EXTENDED_RETRY_LIMIT: Duration = Duration::from_secs(30);
pub(crate) const SLOW_TEST_SECONDS: f64 = FAST_TEST_LIMIT.as_secs_f64();

/// The serial pass's policy, chosen by the command independently of package selection.
#[derive(Clone, Copy, Default)]
pub(crate) enum RerunLimit {
    #[default]
    Merge,
    ProcessorTimeMerge,
    Workspace,
}

impl RerunLimit {
    pub(crate) fn merge(mac: bool) -> Self {
        if mac {
            Self::ProcessorTimeMerge
        } else {
            Self::Merge
        }
    }

    pub(crate) fn profile(self) -> &'static str {
        match self {
            Self::Merge => "default",
            Self::ProcessorTimeMerge => "merge-rerun",
            Self::Workspace => "workspace-rerun",
        }
    }

    pub(crate) fn seconds(self) -> f64 {
        match self {
            Self::Merge => SLOW_TEST_SECONDS,
            Self::ProcessorTimeMerge | Self::Workspace => EXTENDED_RETRY_LIMIT.as_secs_f64(),
        }
    }
}

/// A test the limit stopped side by side, and its second run alone (GATE-TIME mechanism 13).
pub(crate) struct Rerun {
    pub(crate) name: String,
    pub(crate) side_by_side: f64,
    /// Its time alone, or None when the second run reported nothing for it.
    pub(crate) alone: Option<f64>,
    pub(crate) limit: f64,
    pub(crate) overlap: Option<Overlap>,
    pub(crate) load: Option<Load>,
    pub(crate) processor: Option<(Duration, Duration)>,
    pub(crate) queued: Option<Duration>,
    pub(crate) passed: bool,
    pub(crate) probe: bool,
}

/// The filter that selects exactly the tests in `stopped`, each by its binary and its whole name.
pub(crate) fn rerun_filter(stopped: &[&TestTime]) -> String {
    stopped
        .iter()
        .map(|test| {
            let (binary, name) = test.name.split_once(' ').unwrap_or((&test.name, ""));
            format!("(binary_id(={binary}) & test(={name}))")
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Each stopped test's second run, from the second run's report: it passes only when the report
/// has it passed within the limit.
pub(crate) fn reruns(stopped: &[&TestTime], alone: &[TestTime], limit: RerunLimit) -> Vec<Rerun> {
    stopped
        .iter()
        .map(|test| {
            let mut matching = alone.iter().filter(|other| other.name == test.name);
            let again = matching.next().filter(|_| matching.next().is_none());
            let measured = matches!(limit, RerunLimit::ProcessorTimeMerge);
            let report = again.and_then(|again| again.retry).filter(|_| measured);
            let seconds = if measured {
                report.map(|report| report.elapsed.as_secs_f64())
            } else {
                again.map(|again| again.seconds)
            };
            let applicable = limit.seconds();
            Rerun {
                name: test.name.clone(),
                side_by_side: test.seconds,
                alone: seconds,
                limit: applicable,
                overlap: report.and_then(|report| report.overlap),
                load: report.and_then(|report| report.load),
                processor: report.map(|report| (report.processor_time, report.processor_bound)),
                queued: report.and_then(|report| report.queued),
                passed: again.is_some_and(|again| !again.failed && again.seconds.is_finite())
                    && (!measured || report.is_some_and(RetryReport::passed))
                    && seconds.is_some_and(|seconds| (0.0..=applicable).contains(&seconds)),
                probe: test.probe,
            }
        })
        .collect()
}

/// Whether a pass of cargo-nextest that exited with a failure passes after its second runs: only
/// when every test that failed was stopped by the limit and every one of them passed alone. A test
/// that fails any other way, or a failure with no failed test such as a build error, still fails.
pub(crate) fn passes_after_reruns(
    times: &[TestTime],
    reruns: &[Rerun],
    retry_succeeded: bool,
) -> bool {
    let stopped = times.iter().filter(|test| test.timed_out).count();
    retry_succeeded
        && stopped > 0
        && stopped == times.iter().filter(|test| test.failed).count()
        && reruns.len() == stopped
        && reruns.iter().all(|rerun| rerun.passed)
}

/// `args` without any `-E <filter>`, for a second run that selects its own tests.
pub(crate) fn strip_filters<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut kept = Vec::new();
    let mut rest = args.iter();
    while let Some(&arg) = rest.next() {
        if arg == "-E" {
            rest.next();
        } else if arg != "--no-tests=pass" {
            kept.push(arg);
        }
    }
    kept
}

pub(crate) fn serial_args<'a>(args: &[&'a str], filter: &'a str) -> Vec<&'a str> {
    let mut serial = strip_filters(args);
    serial.extend_from_slice(&["-E", filter, "--test-threads", "1"]);
    serial
}

pub(crate) type NextestResult = Result<(TaskResult, String), Box<dyn Error>>;

/// Runs nextest and reads its profile's JUnit report. Only exit 100 (failed tests) permits
/// recovery from the report. Build, configuration and runner errors propagate directly.
pub(crate) fn run_nextest(
    store: &Path,
    profile: &str,
    args: &[&str],
    admitted_retry: bool,
    width: PoolWidth,
) -> NextestResult {
    let (result, xml, _) = run_with_plan_count(store, profile, args, admitted_retry, false, width)?;
    Ok((result, xml))
}

/// Runs nextest for `./dev gpu-tests` with `THRUM_REQUIRE_GPU=1` and additional env vars.
pub(crate) fn run_gpu_nextest_env(
    store: &Path,
    profile: &str,
    args: &[&str],
    extra_env: &[(&str, &str)],
) -> NextestResult {
    let (result, xml, _) = run_with_plan_count_env(
        store,
        profile,
        args,
        false,
        false,
        PoolWidth::Machine,
        extra_env,
    )?;
    Ok((result, xml))
}

/// Pre-builds test binaries for `./dev gpu-tests` without running tests, so build time is
/// measured separately from setup and device-test execution.
pub(crate) fn build_gpu_nextest(args: &[&str]) -> TaskResult {
    let mut full = vec!["nextest", "run", "--locked", "--offline", "--no-run"];
    full.extend_from_slice(args);
    let status = crate::cargo_command()
        .args(&full)
        .env("CARGO_INCREMENTAL", "0")
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo nextest --no-run exited with {status}").into())
    }
}

/// Applies the same Nextest runner and checks its announced case count without
/// invoking a second discovery pass on newly linked Mac executables.
pub(crate) fn run_first_batch(
    store: &Path,
    profile: &str,
    args: &[&str],
    width: PoolWidth,
) -> Result<(TaskResult, String, usize), Box<dyn Error>> {
    let (result, xml, planned) = run_with_plan_count(store, profile, args, false, true, width)?;
    Ok((
        result,
        xml,
        planned.ok_or("Nextest did not announce its planned case count")?,
    ))
}

pub(crate) fn nextest_command(
    store: &Path,
    profile: &str,
    args: &[&str],
    admitted_retry: bool,
    width: PoolWidth,
) -> Result<Command, io::Error> {
    let reuse = args.contains(&"--binaries-metadata");
    let mut full = vec!["nextest", "run"];
    if !reuse {
        full.extend(["--locked", "--offline"]);
    }
    full.extend(["--profile", profile, "--retries", "0", "--no-fail-fast"]);
    full.extend_from_slice(args);
    let mut command = crate::cargo_command();
    command.args(&full);
    if reuse {
        // These runs execute Cargo's existing inventory but can still start
        // Cargo in a setup script or test. Give those children their own build
        // and default output directory, including on an exact-case retry.
        // Keep it beside the Nextest store so the merge cache accounts for it.
        let nested_cargo = store.with_file_name("nextest-cargo");
        command
            .env("CARGO_BUILD_BUILD_DIR", &nested_cargo)
            .env("CARGO_TARGET_DIR", &nested_cargo);
    }
    if profile == "merge-first" {
        command.env("THRUM_MERGE_FIRST_EXECUTABLE", std::env::current_exe()?);
    }
    command.env_remove("THRUM_MERGE_RETRY_GATE");
    if profile == "merge-rerun" {
        command.env("THRUM_MERGE_RETRY_EXECUTABLE", std::env::current_exe()?);
    }
    if profile == "merge-rerun" || admitted_retry {
        command.env("THRUM_MERGE_RETRY_GATE", std::process::id().to_string());
    }
    if profile == "gpu-tests" {
        command
            .env_remove("THRUM_FORBID_GPU")
            .env("THRUM_REQUIRE_GPU", "1")
            .env("CARGO_INCREMENTAL", "0");
    } else if profile != "main-tier" {
        command
            .env_remove("THRUM_REQUIRE_GPU")
            .env("THRUM_FORBID_GPU", "1");
    }
    // The device tier, the main tier and `./dev check-all`'s serial pass always keep the machine's width.
    let width = if matches!(profile, "gpu-tests" | "main-tier" | "workspace-rerun") {
        PoolWidth::Machine
    } else {
        width
    };
    width.apply(&mut command);
    Ok(command)
}

type CountedResult = Result<(TaskResult, String, Option<usize>), Box<dyn Error>>;

fn run_with_plan_count(
    store: &Path,
    profile: &str,
    args: &[&str],
    admitted_retry: bool,
    count: bool,
    width: PoolWidth,
) -> CountedResult {
    run_with_plan_count_env(store, profile, args, admitted_retry, count, width, &[])
}

fn run_with_plan_count_env(
    store: &Path,
    profile: &str,
    args: &[&str],
    admitted_retry: bool,
    count: bool,
    width: PoolWidth,
    extra_env: &[(&str, &str)],
) -> CountedResult {
    let junit = store.join(profile).join("junit.xml");
    // A report left by an earlier run must not be read as this one's.
    match std::fs::remove_file(&junit) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }

    let mut command = nextest_command(store, profile, args, admitted_retry, width)?;
    for (key, value) in extra_env {
        command.env(key, value);
    }
    let mut planned = None;
    let status = if count {
        let mut child = command
            .env("CARGO_TERM_COLOR", "never")
            .stderr(Stdio::piped())
            .spawn()?;
        let stderr = child
            .stderr
            .take()
            .ok_or("missing Nextest diagnostics pipe")?;
        let mut reader = BufReader::new(stderr);
        let mut line = Vec::new();
        let drained = (|| -> io::Result<()> {
            loop {
                let n = reader.read_until(b'\n', &mut line)?;
                if n == 0 {
                    break;
                }
                drop(io::stderr().lock().write_all(&line));
                if let Some(value) = announced_cases(&String::from_utf8_lossy(&line)) {
                    planned.get_or_insert(value);
                }
                line.clear();
            }
            Ok(())
        })();
        drop(reader);
        let status = child.wait()?;
        drained?;
        status
    } else {
        command.status()?
    };
    let ran = if status.success() {
        Ok(())
    } else {
        let args = command
            .get_args()
            .collect::<Vec<_>>()
            .join(std::ffi::OsStr::new(" "));
        let error = format!("cargo {} failed ({status})", args.to_string_lossy());
        if status.code() != Some(100) {
            return Err(error.into());
        }
        Err(error.into())
    };
    let xml = std::fs::read_to_string(&junit).map_err(|error| {
        format!(
            "cargo-nextest wrote no readable JUnit report at {} ({error}); \
             .config/nextest.toml's [store] dir must be {NEXTEST_STORE}",
            junit.display()
        )
    })?;
    Ok((ran, xml, planned))
}

pub(crate) fn announced_cases(line: &str) -> Option<usize> {
    let line = line.trim_start().strip_prefix("Starting ")?;
    let (count, rest) = line.split_once(' ')?;
    if rest.starts_with("test across ") || rest.starts_with("tests across ") {
        count.parse().ok()
    } else {
        None
    }
}

/// The closing lines on the tests the limit stopped side by side: each with its time there and its
/// time alone on its second run. A test that failed any other way was not run again.
pub(crate) fn rerun_lines(reruns: &[Rerun]) -> Vec<String> {
    if reruns.is_empty() {
        return vec![format!(
            "no test was stopped at {SLOW_TEST_SECONDS} s side by side, so none was run again alone"
        )];
    }
    let mut lines = vec![format!(
        "{} test(s) stopped at {SLOW_TEST_SECONDS} s side by side and run again alone, after the others; \
         each fails the check unless it passed within its applicable limit:",
        reruns.len()
    )];
    for rerun in reruns {
        let alone = rerun.alone.map_or_else(
            || "no result".to_owned(),
            |seconds| format!("{seconds:.3} s"),
        );
        let verdict = if rerun.passed { "passed" } else { "FAILED" };
        let pass = if rerun.probe {
            " (draw-probe pass)"
        } else {
            ""
        };
        lines.push(format!(
            "  {:>6.3} s side by side, {alone} alone, {verdict}  {}{pass} (wall limit {} s)",
            rerun.side_by_side, rerun.name, rerun.limit
        ));
        if let Some((used, bound)) = rerun.processor {
            lines.push(format!(
                "    processor time {:.3} s (bound {} s)",
                used.as_secs_f64(),
                bound.as_secs_f64()
            ));
        }
        if let Some(queued) = rerun.queued {
            let wait = queued.as_secs_f64();
            let elapsed = wait + rerun.alone.unwrap_or_default();
            lines.push(format!(
                "    queued {wait:.3} s for shared test capacity, {elapsed:.3} s from queue to execution outcome"
            ));
        }
        if let Some(overlap) = rerun.overlap {
            lines.push(format!(
                "    other Nextest run PID {}, test PID {}, observed {:.3} s into the retry",
                overlap.run,
                overlap.worker,
                overlap.elapsed.as_secs_f64()
            ));
        }
        if let Some(load) = rerun.load {
            lines.push(format!(
                "    {} Mac: {:.1} runnable threads outside the case on {} processors, \
                 mean of {} samples to {:.3} s into the retry",
                if load.busy() { "busy" } else { "quiet" },
                load.runnable,
                load.processors,
                load.samples,
                load.elapsed.as_secs_f64()
            ));
        }
        if rerun.passed
            && rerun
                .alone
                .is_some_and(|seconds| seconds > SLOW_TEST_SECONDS)
        {
            lines.push(format!(
                "    recovery above the {SLOW_TEST_SECONDS} s fast-test target: {}{pass}",
                rerun.name
            ));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{nextest_command, serial_args};

    #[test]
    fn merge_build_overlap_isolates_cargo_in_batches_and_exact_retries() {
        let store = Path::new("workspace/target/nextest");
        let inventory = [
            "--cargo-metadata",
            "cargo.json",
            "--binaries-metadata",
            "binaries.json",
        ];
        let exact = serial_args(&inventory, "test(=exact_case)");
        for (profile, args, retry, expected) in [
            ("merge-first", inventory.as_slice(), false, true),
            ("merge-rerun", exact.as_slice(), true, true),
            ("merge-first", &["--workspace"], false, false),
            ("merge-rerun", &["--workspace"], true, false),
        ] {
            let command =
                nextest_command(store, profile, args, retry, super::PoolWidth::One).unwrap();
            for name in ["CARGO_BUILD_BUILD_DIR", "CARGO_TARGET_DIR"] {
                let expected =
                    expected.then_some(Some(Path::new("workspace/target/nextest-cargo")));
                assert_eq!(
                    command
                        .get_envs()
                        .find_map(|(key, value)| (key == name).then_some(value.map(Path::new))),
                    expected,
                    "{profile} {name}"
                );
            }
        }
    }
}
