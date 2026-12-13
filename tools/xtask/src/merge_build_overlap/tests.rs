use std::cell::RefCell;

use super::*;

fn first(name: &str, failure: bool, timed_out: bool) -> nextest::TestTime {
    nextest::TestTime {
        name: name.into(),
        seconds: if timed_out { 10.0 } else { 0.1 },
        failed: failure,
        timed_out,
        probe: false,
        retry: None,
    }
}

#[test]
fn merge_build_overlap_propagates_late_build_failure_after_early_pass() {
    let events = RefCell::new(Vec::new());
    let verdict = joined_first_pass(
        || {
            events.borrow_mut().push("early");
            Ok(Some((Ok(()), vec![first("crate succeeds", false, false)])))
        },
        || {
            events.borrow_mut().push("build");
            Err("late build failure".into())
        },
        || panic!("cannot read a partial final inventory"),
        |_, _| panic!("cannot retry a failed build"),
    );
    assert_eq!(*events.borrow(), ["early", "build"]);
    assert_eq!(verdict.unwrap_err().to_string(), "late build failure");
}

#[test]
fn merge_build_overlap_assertion_fails_even_after_passing_late_batch() {
    let mut record = CheckRecord::default();
    let verdict = joined_first_pass(
        || {
            Ok(Some((
                Err("early assertion".into()),
                vec![first("crate asserts", true, false)],
            )))
        },
        || Ok(()),
        || Ok((Ok(()), vec![first("crate succeeds", false, false)])),
        |status, tests| {
            record.finish_nextest_with(
                Path::new("unused"),
                false,
                &[],
                status,
                tests,
                |_, _, _, _| panic!("assertions must not be retried"),
            )
        },
    );
    assert_eq!(verdict.unwrap_err().to_string(), "early assertion");
    assert_eq!(record.tests.len(), 2);
}

#[test]
fn merge_build_overlap_retries_exact_timeout_once_after_build_and_both_batches() {
    let events = RefCell::new(Vec::new());
    let mut record = CheckRecord {
        admit_first_pass: true,
        rerun_limit: nextest::RerunLimit::ProcessorTimeMerge,
        ..CheckRecord::default()
    };
    let verdict = joined_first_pass(
        || {
            events.borrow_mut().push("early");
            Ok(Some((
                Err("early timeout".into()),
                vec![first("early-lib exact::stopped", true, true)],
            )))
        },
        || {
            events.borrow_mut().push("workspace build completed");
            Ok(())
        },
        || {
            events.borrow_mut().push("remaining");
            Ok((Ok(()), vec![first("late-lib succeeds", false, false)]))
        },
        |status, tests| {
            let args = [
                "--cargo-metadata",
                "cargo.json",
                "--binaries-metadata",
                "full.json",
            ];
            record.finish_nextest_with(Path::new("unused"), false, &args, status, tests, |_, profile, args, admitted| {
                events.borrow_mut().push("serial retry");
                assert!(admitted);
                assert_eq!(profile, "merge-first");
                assert_eq!(args, [
                    "--cargo-metadata", "cargo.json", "--binaries-metadata", "full.json",
                    "-E", "(binary_id(=early-lib) & test(=exact::stopped))", "--test-threads", "1",
                ]);
                Ok((Ok(()), r#"<testcase classname="early-lib" name="exact::stopped" time="1.0"><system-out>thrum merge retry: pass 1000000000 processor=500000000 bound=10000000000 queue=0
</system-out></testcase>"#.into()))
            })
        },
    );
    assert_eq!(
        *events.borrow(),
        [
            "early",
            "workspace build completed",
            "remaining",
            "serial retry"
        ]
    );
    assert_eq!(record.reruns.len(), 1);
    // The existing retry deadline verifier also rejects a missing or malformed receipt.
    assert_eq!(record.reruns[0].name, "early-lib exact::stopped");
    verdict.unwrap();
}

#[test]
fn merge_build_overlap_rejects_duplicate_inventory() {
    let verdict = joined_first_pass(
        || Ok(Some((Ok(()), vec![first("crate repeats", false, false)]))),
        || Ok(()),
        || Ok((Ok(()), vec![first("crate repeats", false, false)])),
        |_, _| panic!("duplicate inventory must not be accepted"),
    );
    assert!(verdict.unwrap_err().to_string().contains("duplicate case"));
}

#[test]
fn merge_build_overlap_reads_planned_counts_from_nextest() {
    assert_eq!(
        nextest::announced_cases("    Starting 2206 tests across 276 binaries\n"),
        Some(2206)
    );
    assert_eq!(
        nextest::announced_cases("    Starting 1 test across 1 binary\n"),
        Some(1)
    );
    assert_eq!(
        nextest::announced_cases("    Starting 0 tests across 0 binaries\n"),
        Some(0)
    );
    assert_eq!(nextest::announced_cases("Starting a setup script\n"), None);
}

#[test]
fn merge_build_overlap_post_build_checks_wait_for_release_and_join_before_docs() {
    use crate::check_schedule::{OnFailure, Step, run_selected};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, mpsc};
    let released = AtomicBool::new(false);
    let post_build_complete = AtomicBool::new(false);
    let (done, controls) = mpsc::channel();
    let controls = Mutex::new(controls);
    let mut record = CheckRecord::default();
    run_selected(
        &mut record,
        true,
        true,
        OnFailure::StopAtFirst,
        &|_| true,
        |step, record| {
            match step {
                Step::WorkspaceTests => {
                    assert!(!post_build_complete.load(Ordering::Acquire));
                    released.store(true, Ordering::Release);
                    record.test_build_release.take().unwrap().send(())?;
                    controls
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(1))?;
                }
                Step::ClippyFeatureTests => {
                    post_build_complete.store(true, Ordering::Release);
                    done.send(())?;
                }
                Step::DocTests | Step::DrawProbe => {
                    assert!(post_build_complete.load(Ordering::Acquire));
                }
                Step::Profile2d | Step::SdkSurface | Step::ClippyWasm | Step::ClippyWorkspace => {
                    assert!(released.load(Ordering::Acquire));
                }
                _ => {}
            }
            Ok(())
        },
    )
    .unwrap();
}
