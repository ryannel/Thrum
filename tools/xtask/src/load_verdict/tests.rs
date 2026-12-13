//! The shared retry and verdict, with the clock and the measure supplied by the fixture.

use std::time::Duration;

use super::{
    Attempt, Retried, Stopped, Verdict, attempt_in, exact_filter, fixture, judge, lines,
    measure_while, retry_stopped,
};
use crate::merge_retry::Load;

fn stopped(name: &str) -> Stopped {
    Stopped {
        name: name.to_owned(),
        first: 61.0,
        run: 0,
    }
}

#[test]
fn load_verdict_measures_the_whole_retry_on_the_fixture_clock() {
    let mut rerun = fixture::ScriptedRerun::default().with("p::it slow", 60.0, true, false);
    let mut probe = fixture::FixedLoad::busy();
    let retried = retry_stopped(vec![stopped("p::it slow")], 60.0, &mut rerun, &mut probe).unwrap();
    let load = retried[0].load.unwrap();
    // One sample every quarter second for the sixty seconds of the scripted retry.
    assert_eq!(load.samples, 240);
    assert_eq!(load.elapsed, Duration::from_secs(60));
    assert!((load.runnable - 42.0).abs() < f64::EPSILON);
    assert_eq!(load.processors, 14);
    assert_eq!(retried[0].verdict(), Verdict::Unjudged);
}

#[test]
fn load_verdict_without_samples_is_quiet_and_a_second_stop_fails() {
    struct Blind;
    impl super::Probe for Blind {
        fn now(&self) -> Duration {
            Duration::ZERO
        }
        fn wait(&mut self, _: Duration) {}
        fn processors(&self) -> u32 {
            14
        }
        fn runnable_outside(&mut self, _: u32) -> Option<u64> {
            None
        }
    }
    let mut alone = fixture::Scripted::ending_after(8);
    assert_eq!(measure_while(&mut alone, &mut Blind).unwrap(), None);
    let retried = Retried {
        stopped: stopped("p::it slow"),
        alone: Some(Attempt {
            seconds: 60.0,
            timed_out: true,
            failed: true,
        }),
        limit: 60.0,
        load: None,
    };
    assert_eq!(retried.verdict(), Verdict::Fail);
}

#[test]
fn load_verdict_judges_a_fault_before_an_unjudged_case() {
    let case = |seconds, timed_out, failed, runnable| Retried {
        stopped: stopped("p::it case"),
        alone: Some(Attempt {
            seconds,
            timed_out,
            failed,
        }),
        limit: 60.0,
        load: Some(Load {
            runnable,
            processors: 14,
            samples: 4,
            elapsed: Duration::from_secs(1),
        }),
    };
    let busy = case(60.0, true, true, 42.0);
    let quiet = case(60.0, true, true, 3.0);
    let passed = case(20.0, false, false, 42.0);
    let asserted = case(2.0, false, true, 42.0);
    assert_eq!(judge(false, &[]), Verdict::Pass);
    assert_eq!(judge(false, std::slice::from_ref(&passed)), Verdict::Pass);
    assert_eq!(judge(false, std::slice::from_ref(&busy)), Verdict::Unjudged);
    assert_eq!(judge(true, std::slice::from_ref(&busy)), Verdict::Fail);
    assert_eq!(judge(false, &[busy.clone(), quiet]), Verdict::Fail);
    assert_eq!(judge(false, &[busy, asserted]), Verdict::Fail);
    assert_eq!(Verdict::Unjudged.exit_code(), 75);
    let missing = Retried {
        alone: None,
        ..passed
    };
    assert_eq!(missing.verdict(), Verdict::Fail);
    assert!(lines("gpu-tests", &[])[0].contains("no case was stopped"));
}

#[test]
fn load_verdict_reads_one_exact_case_from_the_retry_report() {
    let xml = fixture::junit(&[
        ("p::it", "slow", 60.0, fixture::Ended::Stopped),
        ("p::it", "other", 1.0, fixture::Ended::Pass),
    ]);
    assert_eq!(
        attempt_in(&xml, "p::it slow"),
        Some(Attempt {
            seconds: 60.0,
            timed_out: true,
            failed: true,
        })
    );
    assert_eq!(attempt_in(&xml, "p::it absent"), None);
    let skipped = "<testcase name=\"gpu\" classname=\"p::it\" time=\"0.1\"><system-err>thrum-gpu-skip: no adapter</system-err></testcase>";
    assert!(attempt_in(skipped, "p::it gpu").unwrap().failed);
    assert_eq!(
        exact_filter("p::it a::b"),
        "binary_id(=p::it) & test(=a::b)"
    );
}
