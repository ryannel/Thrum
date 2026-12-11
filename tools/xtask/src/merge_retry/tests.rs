use super::{
    Execution, Load, Outcome, Overlap, RetryReport, other_worker, outside_runnable, supervise,
};
use crate::nextest::{
    RerunLimit, junit_times, passes_after_reruns, rerun_lines, reruns, serial_args,
};
use std::{
    cell::Cell,
    collections::HashMap,
    io::{self, Write},
    path::Path,
    time::Duration,
};

fn seconds(value: u64) -> Duration {
    Duration::from_secs(value)
}

struct ScriptedTest {
    now: Duration,
    finishes: Duration,
    profile_stop: Duration,
    succeeds: bool,
    activity: Option<Duration>,
    stopped: bool,
    /// When the case started on the check's clock, and the Mac's runnable threads outside the
    /// case at each moment of that clock. The fixture samples it as the runner does: every
    /// 100 ms of the case's first ten seconds, reporting the running mean.
    start: Duration,
    machine: fn(Duration) -> f64,
    next_sample: Duration,
    sum: f64,
    samples: u32,
    measurements: Option<&'static std::thread::LocalKey<Cell<u32>>>,
}

const PROCESSORS: u32 = 14;

fn quiet(_: Duration) -> f64 {
    3.0
}

fn busy(_: Duration) -> f64 {
    42.0
}

fn scripted(finishes: u64, succeeds: bool, activity: Option<u64>) -> ScriptedTest {
    ScriptedTest {
        now: Duration::ZERO,
        finishes: seconds(finishes),
        profile_stop: seconds(35),
        succeeds,
        activity: activity.map(seconds),
        stopped: false,
        start: Duration::ZERO,
        machine: quiet,
        next_sample: Duration::ZERO,
        sum: 0.0,
        samples: 0,
        measurements: None,
    }
}

impl Execution for ScriptedTest {
    fn elapsed(&self) -> Duration {
        self.now
    }

    fn completed(&mut self) -> io::Result<Option<(bool, Duration)>> {
        Ok((self.now >= self.finishes).then_some((self.succeeds, self.now)))
    }

    fn overlap(&mut self) -> Option<Overlap> {
        self.activity
            .filter(|active| self.now >= *active)
            .map(|elapsed| Overlap {
                run: 301,
                worker: 302,
                elapsed,
            })
    }

    fn load(&mut self) -> Option<Load> {
        let before = self.samples;
        while self.next_sample <= self.now && self.next_sample < seconds(10) {
            self.sum += (self.machine)(self.start + self.next_sample);
            self.samples += 1;
            self.next_sample += Duration::from_millis(100);
        }
        if self.samples == before {
            return None;
        }
        if let Some(counter) = self.measurements {
            counter.with(|count| count.set(count.get() + 1));
        }
        Some(Load {
            runnable: self.sum / f64::from(self.samples),
            processors: PROCESSORS,
            samples: self.samples,
            elapsed: self.next_sample.saturating_sub(Duration::from_millis(100)),
        })
    }

    fn wait(&mut self, duration: Duration) {
        self.now = (self.now + duration)
            .min(self.finishes)
            .min(self.profile_stop);
    }

    fn stop(&mut self) -> io::Result<bool> {
        self.stopped = true;
        Ok(false)
    }
}

fn profile_stop(profile: &str) -> Duration {
    let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.config/nextest.toml");
    let output = std::process::Command::new(std::env::var_os("THRUM_PYTHON").unwrap_or_else(|| "python3".into()))
        .args([
            "-c",
            "import sys, tomllib; f = open(sys.argv[1], 'rb'); p = tomllib.load(f)['profile'][sys.argv[2]]; \
             t = p['slow-timeout']; print(int(t['period'].removesuffix('s')) * t['terminate-after']); \
             print(p.get('scripts', [{}])[0].get('run-wrapper', ''))",
        ])
        .arg(config)
        .arg(profile)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let mut lines = stdout.lines();
    let duration = seconds(lines.next().unwrap().parse().unwrap());
    assert_eq!(lines.next(), Some("merge-retry"));
    duration
}

fn dispatch(test: &mut ScriptedTest) -> RetryReport {
    // Nextest's outer process deadline can preempt the wrapper. Simulate that by
    // feeding the supervisor a process that fails at the outer deadline.
    if test.profile_stop < test.finishes {
        test.finishes = test.profile_stop;
        test.succeeds = false;
    }
    supervise(test).unwrap()
}

fn first_attempts() -> Vec<crate::nextest::TestTime> {
    junit_times(
        r#"<testcase name="a" classname="p::bin" time="10.000"><failure type="test timeout"/></testcase>
           <testcase name="b" classname="p::bin" time="10.000"><failure type="test timeout"/></testcase>"#,
    )
}

fn junit_case(name: &str, report: RetryReport) -> String {
    let failure = if report.passed() {
        ""
    } else {
        "<failure type=\"test failure\"/>"
    };
    format!(
        "<testcase name=\"{name}\" classname=\"p::bin\" time=\"{}\">{failure}<system-out>\n{}\n</system-out></testcase>",
        report.elapsed.as_secs_f64(),
        report.line()
    )
}

#[test]
fn merge_timeout_policy_drains_each_case_once_and_uses_the_live_deadline() {
    let policy = RerunLimit::merge(true);
    let outer_limit = profile_stop(policy.profile());
    let first = first_attempts();
    let stopped: Vec<_> = first.iter().collect();
    let filter = crate::nextest::rerun_filter(&stopped);
    let args = serial_args(&["--workspace", "-E", "all()"], &filter);
    assert_eq!(
        args,
        [
            "--workspace",
            "-E",
            "(binary_id(=p::bin) & test(=a)) | (binary_id(=p::bin) & test(=b))",
            "--test-threads",
            "1"
        ]
    );

    for (row, a_activity, b_activity, b_succeeds, b_finishes, b_outcome) in [
        ("continuous", Some(1), Some(0), true, 15, Outcome::Pass),
        ("resumes", Some(0), Some(1), true, 15, Outcome::Pass),
        ("assertion", Some(0), Some(1), false, 15, Outcome::Failure),
        ("quiet", None, None, true, 10, Outcome::Timeout),
        ("deadline", None, None, true, 10, Outcome::Pass),
        (
            "overlap only in A",
            Some(1),
            None,
            true,
            10,
            Outcome::Timeout,
        ),
        (
            "overlap after cutoff",
            None,
            Some(11),
            true,
            10,
            Outcome::Timeout,
        ),
        (
            "repeat timeout",
            Some(0),
            Some(1),
            true,
            30,
            Outcome::Timeout,
        ),
    ] {
        let scripts = [
            ("a", 2, true, a_activity),
            (
                "b",
                match row {
                    "deadline" => 10,
                    "repeat timeout" => 31,
                    _ => 15,
                },
                b_succeeds,
                b_activity,
            ),
        ];
        let mut reports = Vec::new();
        for (name, finishes, succeeds, activity) in scripts {
            let mut test = ScriptedTest {
                profile_stop: outer_limit,
                ..scripted(finishes, succeeds, activity)
            };
            let report = dispatch(&mut test);
            assert_eq!(
                test.stopped,
                report.outcome == Outcome::Timeout,
                "{row} {name}"
            );
            reports.push(report);
        }
        let [a, b]: [RetryReport; 2] = reports.try_into().unwrap();
        assert!(a.passed(), "{row}");
        assert_eq!(a.elapsed, seconds(2), "{row}");
        assert_eq!(b.elapsed, seconds(b_finishes), "{row}");
        assert_eq!(b.outcome, b_outcome, "{row}");
        if let Some(elapsed) = b_activity.filter(|time| *time <= 10) {
            let seen = b.overlap.unwrap();
            assert_eq!(
                (seen.run, seen.worker, seen.elapsed),
                (301, 302, seconds(elapsed))
            );
        } else {
            assert!(b.overlap.is_none(), "{row}");
        }
        let results = junit_times(&(junit_case("a", a) + &junit_case("b", b)));
        let retries = reruns(&stopped, &results, policy);
        let passed = passes_after_reruns(&first, &retries, a.passed() && b.passed());
        assert_eq!(passed, b_outcome == Outcome::Pass, "{row}");
        writeln!(
            io::stdout().lock(),
            "{row} ({}, dispatches a=1 b=1, merge passes={passed})\n{}",
            policy.profile(),
            rerun_lines(&retries).join("\n")
        )
        .unwrap();
    }
}

#[test]
fn merge_timeout_policy_rejects_missing_or_over_limit_results_and_runner_errors() {
    let mut first = first_attempts();
    let policy = RerunLimit::merge(true);
    let passed = RetryReport {
        elapsed: seconds(2),
        outcome: Outcome::Pass,
        overlap: None,
        busy: None,
        queued: None,
    };
    let results = junit_times(&(junit_case("a", passed) + &junit_case("b", passed)));
    let stopped: Vec<_> = first.iter().collect();
    let retries = reruns(&stopped, &results, policy);
    assert!(passes_after_reruns(&first, &retries, true));
    assert!(!passes_after_reruns(&first, &retries, false));

    for b in [
        "",
        "<testcase name=\"b\" classname=\"p::bin\" time=\"2\"/>",
        &junit_case(
            "b",
            RetryReport {
                elapsed: seconds(11),
                ..passed
            },
        ),
    ] {
        let results = junit_times(&(junit_case("a", passed) + b));
        let retries = reruns(&stopped, &results, policy);
        assert!(!passes_after_reruns(&first, &retries, true));
    }
    first.extend(junit_times(
        r#"<testcase name="c" classname="p::bin" time="1"><failure type="test failure"/></testcase>"#,
    ));
    assert!(!passes_after_reruns(&first, &retries, true));
}

#[test]
fn merge_timeout_policy_observes_only_other_runs_executing_a_test() {
    let snapshot = "\
        100 1 S /checkout/xtask check\n\
        101 100 S /bin/cargo-nextest nextest run --workspace\n\
        102 101 S /checkout/xtask __merge-retry 100 /target/bin --exact own --nocapture\n\
        103 102 S /target/bin --exact own --nocapture\n\
        104 103 S /bin/cargo-nextest nextest run --workspace\n\
        105 104 R /target/bin --exact nested --nocapture\n\
        200 1 S /bin/cargo-nextest nextest run --workspace\n\
        201 200 R rustc --crate-name sim\n\
        202 200 S /target/bin --list --format terse\n\
        203 200 T /target/bin --exact suspended --nocapture\n\
        204 200 Z /target/bin --exact zombie --nocapture\n\
        205 200 S /checkout/xtask __merge-first /target/bin --exact waiting --nocapture\n\
        206 205 S /checkout/xtask __merge-first --supervise 205 /target/bin --exact waiting --nocapture";
    assert!(other_worker(snapshot, 100).is_none());
    assert!(other_worker("", 100).is_none());
    assert_eq!(
        other_worker(
            &format!("{snapshot}\n207 206 S /target/bin --exact live --nocapture"),
            100
        ),
        Some((200, 207))
    );
}

#[test]
fn merge_timeout_policy_reports_admission_wait_outside_the_execution_limit() {
    let report = RetryReport {
        elapsed: seconds(12),
        overlap: Some(Overlap {
            run: 102,
            worker: 103,
            elapsed: seconds(1),
        }),
        busy: None,
        queued: Some(seconds(40)),
        outcome: Outcome::Pass,
    };
    let stopped = first_attempts();
    let result = junit_times(&junit_case("a", report));
    let retries = reruns(&[&stopped[0]], &result, RerunLimit::merge(true));
    assert!(retries[0].passed);
    assert_eq!(retries[0].queued, Some(seconds(40)));
    let lines = rerun_lines(&retries);
    assert!(lines[1].ends_with("(limit 30 s)"));
    assert!(lines[2].contains(
        "queued 40.000 s for shared test capacity, 52.000 s from queue to execution outcome"
    ));
}

thread_local! {
    static MEASUREMENTS: Cell<u32> = const { Cell::new(0) };
}

/// One case of the fixture: on the check's clock it starts at `start` and, on its retry, finishes
/// at `finishes` seconds with `succeeds`, seeing another run's test at `activity`.
struct Case {
    name: &'static str,
    start: u64,
    finishes: u64,
    succeeds: bool,
    activity: Option<u64>,
}

/// Runs the builder checkout's Mac check over first-pass results with each named case stopped
/// at ten seconds, retrying through the live supervisor under the fixture's clock and machine.
/// Returns the check's verdict, each retry's report, its closing lines and the retry count.
fn check_with_retries(
    machine: fn(Duration) -> f64,
    cases: &[Case],
) -> (bool, Vec<RetryReport>, Vec<String>, usize) {
    let mut record = crate::CheckRecord::for_command(false, true, false);
    let first: Vec<_> = cases
        .iter()
        .map(|case| crate::nextest::TestTime {
            name: format!("p::bin {}", case.name),
            seconds: 10.0,
            timed_out: true,
            failed: true,
            probe: false,
            retry: None,
        })
        .collect();
    let reports = std::cell::RefCell::new(Vec::new());
    let retries = Cell::new(0);
    let verdict = record.finish_nextest_with(
        Path::new("unused"),
        false,
        &["--workspace"],
        Err("timeout".into()),
        first,
        |_, profile, _, admitted| {
            retries.set(retries.get() + 1);
            assert_eq!((profile, admitted), ("merge-rerun", false));
            let mut xml = String::new();
            for case in cases {
                let mut test = ScriptedTest {
                    start: seconds(case.start),
                    machine,
                    measurements: Some(&MEASUREMENTS),
                    ..scripted(case.finishes, case.succeeds, case.activity)
                };
                let report = dispatch(&mut test);
                assert_eq!(
                    test.stopped,
                    report.outcome == Outcome::Timeout,
                    "{}",
                    case.name
                );
                xml += &junit_case(case.name, report);
                reports.borrow_mut().push(report);
            }
            let passed = reports.borrow().iter().all(|report| report.passed());
            Ok((
                if passed {
                    Ok(())
                } else {
                    Err("serial test failed".into())
                },
                xml,
            ))
        },
    );
    let lines = rerun_lines(&record.reruns);
    writeln!(io::stdout().lock(), "{}", lines.join("\n")).unwrap();
    (verdict.is_ok(), reports.into_inner(), lines, retries.get())
}

fn case(name: &'static str, finishes: u64, succeeds: bool) -> Case {
    Case {
        name,
        start: 0,
        finishes,
        succeeds,
        activity: None,
    }
}

#[test]
fn busy_retry_passes_a_case_measured_busy_at_fourteen_seconds_and_names_the_value() {
    let (passed, reports, lines, retries) = check_with_retries(busy, &[case("slow", 14, true)]);
    assert!(passed);
    assert_eq!(retries, 1);
    let report = reports[0];
    assert_eq!(
        (report.outcome, report.elapsed),
        (Outcome::Pass, seconds(14))
    );
    assert!(report.overlap.is_none());
    let load = report
        .busy
        .expect("the busy value that allowed thirty seconds");
    assert_eq!((load.runnable, load.processors), (42.0, PROCESSORS));
    assert!(load.elapsed <= seconds(10) && load.samples == 100);
    // The value survives Nextest's captured output into the closing lines.
    assert_eq!(RetryReport::parse(&report.line()).unwrap().busy, Some(load));
    assert!(
        lines[1].contains("passed") && lines[1].ends_with("(limit 30 s)"),
        "{lines:?}"
    );
    assert!(lines.iter().any(|line| line.contains(
        "busy Mac: 42.0 runnable threads outside the case on 14 processors, mean of 100 samples"
    )));
}

#[test]
fn busy_retry_stops_a_case_measured_quiet_at_ten_seconds() {
    let (passed, reports, lines, _) = check_with_retries(quiet, &[case("slow", 14, true)]);
    assert!(!passed);
    let report = reports[0];
    assert_eq!(
        (report.outcome, report.elapsed),
        (Outcome::Timeout, seconds(10))
    );
    assert!(report.busy.is_none() && report.overlap.is_none());
    assert!(
        lines[1].contains("FAILED") && lines[1].ends_with("(limit 10 s)"),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|line| line.contains("busy Mac")));
}

#[test]
fn busy_retry_stops_a_busy_case_still_running_at_thirty_seconds() {
    let (passed, reports, _, _) = check_with_retries(busy, &[case("hung", 31, true)]);
    assert!(!passed);
    let report = reports[0];
    assert_eq!(
        (report.outcome, report.elapsed),
        (Outcome::Timeout, seconds(30))
    );
    assert!(report.busy.is_some());
}

#[test]
fn busy_retry_fails_an_assertion_at_three_seconds_without_another_run() {
    let (passed, reports, lines, retries) = check_with_retries(busy, &[case("asserts", 3, false)]);
    assert!(!passed);
    assert_eq!(retries, 1, "one exact retry, never a third run");
    assert_eq!(reports.len(), 1);
    assert_eq!(
        (reports[0].outcome, reports[0].elapsed),
        (Outcome::Failure, seconds(3))
    );
    // It finished inside ten seconds, so the busy value allowed nothing and is not reported.
    assert!(reports[0].busy.is_none());
    assert!(lines[1].contains("FAILED"));
}

#[test]
fn busy_retry_keeps_wp17_when_quiet_but_another_run_tests() {
    let (passed, reports, _, _) = check_with_retries(
        quiet,
        &[Case {
            activity: Some(1),
            ..case("slow", 14, true)
        }],
    );
    assert!(passed);
    let report = reports[0];
    assert_eq!(
        (report.outcome, report.elapsed),
        (Outcome::Pass, seconds(14))
    );
    assert!(report.busy.is_none());
    assert_eq!(report.overlap.unwrap().elapsed, seconds(1));
}

#[test]
fn busy_retry_measurement_of_an_earlier_case_does_not_extend_the_next() {
    // Busy for the check's first fourteen seconds, quiet after: the earlier case's whole retry.
    fn earlier(at: Duration) -> f64 {
        if at < seconds(14) { 42.0 } else { 3.0 }
    }
    let (passed, reports, _, retries) = check_with_retries(
        earlier,
        &[
            case("earlier", 14, true),
            Case {
                start: 14,
                ..case("next", 14, true)
            },
        ],
    );
    assert!(!passed);
    assert_eq!(retries, 1);
    let [earlier, next]: [RetryReport; 2] = reports.try_into().unwrap();
    assert!(earlier.passed());
    assert_eq!(earlier.busy.unwrap().runnable, 42.0);
    assert_eq!(
        (next.outcome, next.elapsed),
        (Outcome::Timeout, seconds(10))
    );
    assert!(next.busy.is_none());
}

#[test]
fn busy_retry_takes_no_measurement_on_a_first_pass_without_a_timeout() {
    MEASUREMENTS.with(|count| count.set(0));
    let mut record = crate::CheckRecord::for_command(false, true, false);
    let clean = vec![crate::nextest::TestTime {
        name: "p::bin fast".into(),
        seconds: 1.0,
        timed_out: false,
        failed: false,
        probe: false,
        retry: None,
    }];
    let verdict = record.finish_nextest_with(
        Path::new("unused"),
        false,
        &["--workspace"],
        Ok(()),
        clean,
        |_, _, _, _| panic!("a clean first pass has no retry"),
    );
    assert!(verdict.is_ok());
    assert_eq!(MEASUREMENTS.with(Cell::get), 0);
    // A retried case does measure, so the counter would have seen one.
    check_with_retries(busy, &[case("slow", 14, true)]);
    assert!(MEASUREMENTS.with(Cell::get) > 0);
}

#[test]
fn busy_retry_counts_runnable_threads_outside_the_case_only() {
    // pid: (parent, runnable). 50 is the retry wrapper; 51 its test; 52 a thread pool the test
    // started; 60 and 61 a compiler and another checkout's build; 1 is launchd.
    let processes: HashMap<u32, (u32, u64)> = [
        (1, (0, 1)),
        (40, (1, 0)),
        (50, (40, 1)),
        (51, (50, 14)),
        (52, (51, 4)),
        (60, (1, 9)),
        (61, (60, 7)),
    ]
    .into();
    assert_eq!(outside_runnable(&processes, 50), 17);
    // A malformed parent loop terminates.
    let looped: HashMap<u32, (u32, u64)> = [(7, (8, 2)), (8, (7, 3))].into();
    assert_eq!(outside_runnable(&looped, 50), 5);
}

#[test]
fn busy_retry_report_rejects_a_quiet_or_late_value() {
    let line = |busy: &str| format!("thrum merge retry: pass 14000000000 busy={busy}");
    assert!(RetryReport::parse(&line("42.000/14/100@9900000000")).is_some());
    for bad in [
        "12.000/14/100@9900000000",
        "42.000/14/100@10500000000",
        "42.000/14/0@9900000000",
        "42.000/14@9900000000",
    ] {
        assert!(RetryReport::parse(&line(bad)).is_none(), "{bad}");
    }
}
