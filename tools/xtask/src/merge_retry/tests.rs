use super::{Execution, Outcome, Overlap, RetryReport, other_worker, supervise};
use crate::nextest::{
    RerunLimit, junit_times, passes_after_reruns, rerun_lines, reruns, serial_args,
};
use std::{
    io::{self, Write},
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
    let config =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.config/nextest.toml");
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
                now: Duration::ZERO,
                finishes: seconds(finishes),
                profile_stop: outer_limit,
                succeeds,
                activity: activity.map(seconds),
                stopped: false,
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
