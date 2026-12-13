use super::{
    Completion, Execution, Load, Outcome, Overlap, RetryReport, other_worker, outside_runnable,
    supervise,
};
use crate::nextest::{RerunLimit, junit_times, rerun_lines, reruns, serial_args};
use std::{collections::HashMap, io, path::Path, time::Duration};

fn seconds(value: u64) -> Duration {
    Duration::from_secs(value)
}

struct ScriptedTest {
    now: Duration,
    finishes: Duration,
    processor_time: Duration,
    succeeds: bool,
    overlap: Option<Overlap>,
    load: Option<Load>,
    stopped: bool,
}

impl Execution for ScriptedTest {
    fn elapsed(&self) -> Duration {
        self.now
    }

    fn completed(&mut self) -> io::Result<Option<Completion>> {
        Ok((self.now >= self.finishes).then_some(Completion {
            succeeded: self.succeeds,
            elapsed: self.now,
            processor_time: self.processor_time,
        }))
    }

    fn overlap(&mut self) -> Option<Overlap> {
        self.overlap
    }

    fn load(&mut self) -> Option<Load> {
        self.load.take()
    }

    fn wait(&mut self, duration: Duration) {
        self.now = (self.now + duration).min(self.finishes);
    }

    fn stop(&mut self) -> io::Result<(Duration, bool)> {
        self.stopped = true;
        Ok((self.processor_time, false))
    }
}

fn scripted(wall: u64, processor: u64) -> ScriptedTest {
    ScriptedTest {
        now: Duration::ZERO,
        finishes: seconds(wall),
        processor_time: seconds(processor),
        succeeds: true,
        overlap: None,
        load: None,
        stopped: false,
    }
}

fn loaded() -> Load {
    Load {
        runnable: 42.0,
        processors: 14,
        samples: 100,
        elapsed: Duration::from_millis(9900),
    }
}

fn check_retry(test: &mut ScriptedTest, threads: u32) -> (RetryReport, Vec<String>) {
    let mut record = crate::CheckRecord::for_command(false, true, false);
    let first = junit_times(
        r#"<testcase name="a" classname="p::bin" time="10"><failure type="test timeout"/></testcase>"#,
    );
    let mut report = None;
    let verdict = record.finish_nextest_with(
        Path::new("unused"),
        false,
        &["--workspace", "-E", "all()"],
        Err("timeout".into()),
        first,
        |_, profile, args, admitted| {
            assert_eq!((profile, admitted), ("merge-rerun", false));
            assert_eq!(
                args,
                serial_args(&["--workspace"], "(binary_id(=p::bin) & test(=a))")
            );
            assert!(report.is_none(), "one exact retry");
            let result = supervise(test, threads).unwrap();
            report = Some(result);
            Ok((
                if result.passed() {
                    Ok(())
                } else {
                    Err("serial test failed".into())
                },
                junit_case(result),
            ))
        },
    );
    let report = report.unwrap();
    assert_eq!(verdict.is_ok(), report.passed());
    (report, rerun_lines(&record.reruns))
}

fn junit_case(report: RetryReport) -> String {
    let failure = if report.passed() {
        ""
    } else {
        "<failure type=\"test failure\"/>"
    };
    format!(
        "<testcase name=\"a\" classname=\"p::bin\" time=\"{}\">{failure}<system-out>\n{}\n</system-out></testcase>",
        report.elapsed.as_secs_f64(),
        report.line()
    )
}

#[test]
fn processor_time_passes_at_25_wall_seconds_with_no_other_run_or_busy_mac() {
    let (report, lines) = check_retry(&mut scripted(25, 4), 1);
    assert_eq!(report.outcome, Outcome::Pass);
    assert!(report.overlap.is_none() && report.load.is_none());
    assert_eq!(report.elapsed, seconds(25));
    assert_eq!(report.processor_time, seconds(4));
    assert!(
        report
            .line()
            .contains("pass 25000000000 processor=4000000000 bound=10000000000")
    );
    assert!(lines[1].contains("25.000 s alone, passed"));
    assert!(lines[1].ends_with("(wall limit 30 s)"));
    assert_eq!(lines[2], "    processor time 4.000 s (bound 10 s)");
}

#[test]
fn processor_time_fails_a_slow_case_even_with_a_busy_mac_and_another_run() {
    let mut test = scripted(12, 11);
    test.load = Some(loaded());
    test.overlap = Some(Overlap {
        run: 301,
        worker: 302,
        elapsed: seconds(1),
    });
    let (report, lines) = check_retry(&mut test, 1);
    assert_eq!(report.outcome, Outcome::Slow);
    assert_eq!(report.load, Some(loaded()));
    assert_eq!(report.overlap.unwrap().worker, 302);
    assert!(lines[1].contains("12.000 s alone, FAILED"));
    assert_eq!(lines[2], "    processor time 11.000 s (bound 10 s)");
    assert!(
        lines
            .iter()
            .any(|line| line.contains("busy Mac: 42.0 runnable threads"))
    );
}

#[test]
fn processor_time_bound_scales_with_declared_threads() {
    for (used, outcome) in [
        (39, Outcome::Pass),
        (40, Outcome::Pass),
        (41, Outcome::Slow),
    ] {
        let (report, _) = check_retry(&mut scripted(12, used), 4);
        assert_eq!(report.processor_bound, seconds(40));
        assert_eq!(report.outcome, outcome);
    }
}

#[test]
fn processor_time_preserves_assertion_failures() {
    for (wall, cpu) in [(3, 1), (12, 11)] {
        let mut test = scripted(wall, cpu);
        test.succeeds = false;
        let (report, _) = check_retry(&mut test, 1);
        assert_eq!(report.outcome, Outcome::Failure);
    }
}

#[test]
fn processor_time_stops_at_30_seconds_on_a_busy_or_quiet_mac() {
    assert!(profile_stop("merge-rerun") > seconds(30));
    for load in [Some(loaded()), None] {
        let mut test = scripted(31, 4);
        test.load = load;
        let (report, _) = check_retry(&mut test, 1);
        assert_eq!(report.outcome, Outcome::Timeout);
        assert_eq!(report.elapsed, seconds(30));
        assert!(test.stopped);
    }
}

#[test]
fn processor_time_is_not_measured_when_the_first_pass_finishes_inside_ten_seconds() {
    let mut record = crate::CheckRecord::for_command(false, true, false);
    let first = junit_times(r#"<testcase classname="p" name="fast" time="1"/>"#);
    let verdict = record.finish_nextest_with(
        Path::new("unused"),
        false,
        &["--workspace"],
        Ok(()),
        first,
        |_, _, _, _| panic!("the first pass completed without a retry or measurement"),
    );
    assert!(verdict.is_ok());
    assert!(record.reruns.is_empty());
}

#[test]
fn processor_time_report_rejects_unproven_passes() {
    let first = junit_times(
        r#"<testcase name="a" classname="p::bin" time="10"><failure type="test timeout"/></testcase>"#,
    );
    let passed = supervise(&mut scripted(12, 2), 1).unwrap();
    let xml = junit_case(passed);
    let policy = RerunLimit::merge(true);
    for bad in [
        String::new(),
        xml.repeat(2),
        xml.replace("processor=2000000000 bound=10000000000", ""),
        xml.replace("processor=2000000000", "processor=11000000000"),
        xml.replace("pass 12000000000", "pass 31000000000"),
        xml.replace("bound=10000000000", "bound=0"),
    ] {
        assert!(!reruns(&[&first[0]], &junit_times(&bad), policy)[0].passed);
    }
    let report = RetryReport {
        queued: Some(seconds(40)),
        ..passed
    };
    let reruns = reruns(&[&first[0]], &junit_times(&junit_case(report)), policy);
    assert!(reruns[0].passed);
    assert!(rerun_lines(&reruns).iter().any(|line| line.contains(
        "queued 40.000 s for shared test capacity, 52.000 s from queue to execution outcome"
    )));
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
