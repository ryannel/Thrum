//! GATE-TIME WP41 fixtures: a stand-in for the orchestrate script's `lock` command logs each
//! request and release into the same log as the stand-in build and device steps, so the order of
//! builds, requests, device work and releases is read from one file.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

use super::*;
use crate::{
    FeatureTests, LongTestBinary, MainTierList,
    load_verdict::{Stopped, Verdict},
    long_build::{self, LongSteps},
    main_tier_list,
};

/// A scratch folder with the stand-in `lock` command and the shared log.
struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    fn new(name: &str, mode: &str) -> Self {
        let dir = env::temp_dir().join(format!("thrum-gpu-slot-{name}-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).expect("scratch folder");
        let log = dir.join("log");
        // `python3 <stand-in> lock gpu -- COMMAND...`: logs the request, grants it (runs COMMAND
        // with this process's standard streams, as `lock` does), and logs the release. `deny`
        // never grants; `cut` ends the holder after half a second with the hold limit's 124.
        let script = format!(
            r#"import subprocess, sys, time
LOG = {log:?}
MODE = {mode:?}
def note(text):
    with open(LOG, "a") as log:
        log.write(text + "\n")
args = sys.argv[1:]
if args[:3] != ["lock", "gpu", "--"]:
    note("refused " + " ".join(args))
    sys.exit(2)
note("request")
if MODE == "deny":
    time.sleep(600)
holder = subprocess.Popen(args[3:])
if MODE == "cut":
    time.sleep(0.5)
    holder.kill()
    holder.wait()
    note("release")
    sys.exit(124)
code = holder.wait()
note("release")
sys.exit(code)
"#
        );
        std::fs::write(dir.join("agent_loop.py"), script).expect("stand-in");
        Self { dir }
    }

    fn script(&self) -> PathBuf {
        self.dir.join("agent_loop.py")
    }

    fn slot(&self, wait: &str) -> Slot {
        Slot::open(
            true,
            Some(TAKE),
            Some(wait),
            Some(self.script()),
            "python3".into(),
            &self.dir,
        )
        .expect("the stand-in is reachable")
    }

    fn note(&self, text: &str) {
        use std::io::Write;
        let mut log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join("log"))
            .expect("log");
        writeln!(log, "{text}").expect("log line");
    }

    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.dir));
    }
}

/// The `gpu-tests` shape: build, then the device pass under the slot.
fn gpu_tests(scratch: &Scratch, slot: &mut Slot, device_code: u8) -> u8 {
    build_then_device(
        slot,
        "the gpu-tests device pass",
        || {
            scratch.note("build start");
            scratch.note("build end");
            Ok(())
        },
        |(), _| {
            scratch.note("device pass");
            Ok(device_code)
        },
        || panic!("the stand-in slot does not end under the device pass"),
    )
    .expect("gpu-tests shape")
}

#[test]
fn gpu_slot_gpu_tests_builds_first_and_holds_the_slot_for_its_device_pass_only() {
    let scratch = Scratch::new("gpu-tests", "grant");
    let mut slot = scratch.slot("30");
    assert_eq!(gpu_tests(&scratch, &mut slot, 0), 0);
    assert_eq!(
        scratch.log(),
        [
            "build start",
            "build end",
            "request",
            "device pass",
            "release"
        ]
    );
    // A failing device pass keeps its failure.
    let scratch = Scratch::new("gpu-tests-fail", "grant");
    assert_eq!(gpu_tests(&scratch, &mut scratch.slot("30"), 1), 1);
}

#[test]
fn gpu_slot_request_not_granted_within_the_wait_exits_75_and_starts_no_device_case() {
    let scratch = Scratch::new("deny", "deny");
    let started = Instant::now();
    assert_eq!(
        gpu_tests(&scratch, &mut scratch.slot("1"), 0),
        EXIT_UNJUDGED
    );
    assert!(started.elapsed() < Duration::from_secs(30));
    assert_eq!(scratch.log(), ["build start", "build end", "request"]);
}

#[test]
fn gpu_slot_hold_ended_by_the_hold_limit_stops_the_gpu_tests_device_pass_within_seconds() {
    // The stand-in ends the holder after half a second, as the hold limit would. The device pass
    // would run for a minute; the watchdog stops it, and the run is unjudged.
    let scratch = Scratch::new("cut", "cut");
    let mut slot = scratch.slot("30");
    let stopped = std::sync::atomic::AtomicBool::new(false);
    let started = Instant::now();
    let code = build_then_device(
        &mut slot,
        "the gpu-tests device pass",
        || Ok(()),
        |(), _| {
            while !stopped.load(std::sync::atomic::Ordering::Relaxed) {
                assert!(started.elapsed() < Duration::from_secs(60), "never stopped");
                thread::sleep(Duration::from_millis(50));
            }
            scratch.note("device pass stopped");
            Ok(0)
        },
        || {
            scratch.note("stop device cases");
            stopped.store(true, std::sync::atomic::Ordering::Relaxed);
        },
    )
    .expect("cut run");
    assert_eq!(code, EXIT_UNJUDGED);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(
        scratch.log(),
        [
            "request",
            "release",
            "stop device cases",
            "device pass stopped"
        ]
    );
}

#[test]
fn gpu_slot_hold_ended_by_the_hold_limit_stops_a_long_test_binary() {
    let scratch = Scratch::new("cut-long", "cut");
    let mut slot = scratch.slot("30");
    let held = slot
        .hold("a long-test case", Need::Device, |watch| {
            let mut child = spawn_group(Command::new("sleep").arg("30")).expect("sleep");
            watch.wait(&mut child).expect("wait")
        })
        .expect("hold");
    assert!(matches!(held, Held::Cut(Err(_), _)));
}

#[test]
fn gpu_slot_without_a_lock_command_exits_75_before_anything_is_built() {
    let missing = Slot::open(
        true,
        Some(TAKE),
        None,
        None,
        "python3".into(),
        Path::new("."),
    );
    assert!(missing.is_err());
    let ran = RefCell::new(false);
    let code = decided(
        "gpu-tests",
        "every workspace device case",
        Decision::Everything("a fixture".into()),
        || missing,
        |_| {
            *ran.borrow_mut() = true;
            Ok(0)
        },
    )
    .expect("decided");
    assert_eq!(code, EXIT_UNJUDGED);
    assert!(!*ran.borrow());
    // A named script that does not exist is not reached either.
    assert_eq!(
        find_script(Some(PathBuf::from("/nonexistent/agent_loop.py")), None),
        None
    );
    // A lock command that cannot start leaves the device pass unstarted, with exit 75.
    let scratch = Scratch::new("no-python", "grant");
    let mut slot = Slot::open(
        true,
        Some(TAKE),
        Some("5"),
        Some(scratch.script()),
        "/nonexistent/python3".into(),
        &scratch.dir,
    )
    .expect("open");
    assert_eq!(gpu_tests(&scratch, &mut slot, 0), EXIT_UNJUDGED);
    assert_eq!(scratch.log(), ["build start", "build end"]);
}

#[test]
fn gpu_slot_nothing_to_judge_ends_at_once_with_no_request() {
    let scratch = Scratch::new("nothing", "grant");
    let code = decided(
        "gpu-tests",
        "every workspace device case",
        Decision::Nothing("nothing new to judge".into()),
        || Ok(scratch.slot("30")),
        |slot| Ok(gpu_tests(&scratch, slot, 0)),
    )
    .expect("decided");
    assert_eq!(code, 0);
    assert_eq!(scratch.log(), Vec::<String>::new());
}

#[test]
fn gpu_slot_builder_forms_of_gpu_tests_make_no_request_of_their_own() {
    let forms: [&[&str]; 4] = [
        &["--changed"],
        &["-p", "thrum-render"],
        &["--short"],
        &["--workspace", "--list"],
    ];
    for form in forms {
        let args: Vec<String> = form.iter().map(|arg| (*arg).to_owned()).collect();
        assert!(crate::device_tests::main_form(&args).is_none(), "{form:?}");
    }
    assert_eq!(
        crate::device_tests::main_form(&["--workspace".to_owned()]),
        Some(false)
    );
    // A builder's run reaches the device pass with no slot of its own, whatever its environment.
    let scratch = Scratch::new("builder", "grant");
    assert_eq!(gpu_tests(&scratch, &mut Slot::NotOwn, 0), 0);
    assert_eq!(scratch.log(), ["build start", "build end", "device pass"]);
    // Only the main form, asked by its settings line, takes one.
    for (main, asked) in [(false, Some(TAKE)), (true, None), (true, Some(""))] {
        let slot = Slot::open(
            main,
            asked,
            None,
            Some(scratch.script()),
            "python3".into(),
            &scratch.dir,
        )
        .expect("open");
        assert!(matches!(slot, Slot::NotOwn));
    }
}

/// Stand-in long-test steps that log into the scratch log.
struct LoggedSteps<'a> {
    scratch: &'a Scratch,
    failing: Vec<String>,
    stopped: bool,
}

impl LongSteps for LoggedSteps<'_> {
    fn build(&mut self, _: &MainTierList, _: &Inventory, _: &mut Vec<String>) -> crate::TaskResult {
        self.scratch.note("build start");
        self.scratch.note("build end");
        Ok(())
    }

    fn binary(
        &mut self,
        entry: &LongTestBinary,
        cases: Option<&[String]>,
        _: &Watch<'_>,
    ) -> Result<Option<String>, Box<dyn Error>> {
        match cases {
            Some(cases) => {
                self.scratch
                    .note(&format!("binary {} {}", entry.binary, cases.join(" ")));
            }
            None => self.scratch.note(&format!("binary {}", entry.binary)),
        }
        Ok(self
            .failing
            .contains(&entry.binary)
            .then(|| entry.binary.clone()))
    }

    fn feature(
        &mut self,
        index: usize,
        entry: &FeatureTests,
        cases: &[crate::device_tests::TestCase],
        _: &Watch<'_>,
    ) -> Result<Vec<Stopped>, String> {
        self.scratch.note(&format!(
            "feature {} ({} device case(s))",
            entry.features.join(","),
            cases.len()
        ));
        Ok(if self.stopped {
            vec![Stopped {
                name: cases[0].full_name(),
                first: 120.0,
                run: index,
            }]
        } else {
            Vec::new()
        })
    }

    fn judge(
        &mut self,
        failed: &[String],
        stopped: Vec<Stopped>,
    ) -> Result<long_build::Judged, Box<dyn Error>> {
        self.scratch
            .note(&format!("judge {} stopped", stopped.len()));
        Ok((
            if failed.is_empty() {
                Verdict::Pass
            } else {
                Verdict::Fail
            },
            Vec::new(),
            Vec::new(),
        ))
    }
}

const LIST: &str = "game cpu_soak release\ngame gpu_soak release\ngame unlisted_soak release\n\
                    game features=draw it\ngame features=quiet it\n";

fn inventory() -> Inventory {
    Inventory::parse(
        "game::cpu_soak\tdrifts\tcpu\tlong:game:cpu_soak:release\tsrc/a.rs\n\
         game::gpu_soak\tsettles\tcpu\tlong:game:gpu_soak:release\tsrc/b.rs\n\
         game::gpu_soak\tdraws\tdevice\tlong:game:gpu_soak:release\tsrc/b.rs\n\
         game::gpu_soak\tflies\tdevice\tlong:game:gpu_soak:release\tsrc/b.rs\n\
         game::it\tdraws_probe\tdevice\tfeature:game:draw\tsrc/c.rs\n\
         game::it\tparses\tcpu\tfeature:game:quiet\tsrc/c.rs\n",
    )
    .expect("inventory")
}

fn long_tests(scratch: &Scratch, slot: &mut Slot, stopped: bool) -> long_build::LongRun {
    let list = main_tier_list(LIST).expect("list");
    long_build::run_lines(
        &list,
        &inventory(),
        slot,
        None,
        &mut LoggedSteps {
            scratch,
            failing: Vec::new(),
            stopped,
        },
    )
    .expect("long-tests shape")
}

#[test]
fn gpu_slot_long_tests_hold_one_slot_per_device_case_or_line_and_none_for_cpu_cases() {
    assert_eq!(
        Need::of_variant(&inventory(), "long:game:cpu_soak:release"),
        Need::NoDevice
    );
    assert_eq!(
        Need::of_variant(&inventory(), "long:game:unlisted_soak:release"),
        Need::Uncovered
    );
    let scratch = Scratch::new("long", "grant");
    let run = long_tests(&scratch, &mut scratch.slot("30"), false);
    assert_eq!(run.exit_code(), 0);
    assert!(run.unjudged.is_empty() && run.failed.is_empty());
    assert_eq!(
        scratch.log(),
        [
            "build start",
            "build end",
            "binary cpu_soak",
            "binary gpu_soak settles",
            "request",
            "binary gpu_soak draws",
            "release",
            "request",
            "binary gpu_soak flies",
            "release",
            "request",
            "binary unlisted_soak",
            "release",
            "request",
            "feature draw (1 device case(s))",
            "release",
            "judge 0 stopped",
        ]
    );
}

#[test]
fn gpu_slot_long_tests_retry_stopped_cases_under_a_slot_of_their_own() {
    let scratch = Scratch::new("long-retry", "grant");
    let run = long_tests(&scratch, &mut scratch.slot("30"), true);
    assert_eq!(run.exit_code(), 0);
    let log = scratch.log();
    assert_eq!(
        log[log.len() - 6..],
        [
            "request",
            "feature draw (1 device case(s))",
            "release",
            "request",
            "judge 1 stopped",
            "release",
        ]
    );
}

#[test]
fn gpu_slot_long_tests_not_granted_stops_device_work_and_exits_75() {
    let scratch = Scratch::new("long-deny", "deny");
    let run = long_tests(&scratch, &mut scratch.slot("1"), false);
    assert_eq!(run.exit_code(), EXIT_UNJUDGED);
    assert_eq!(
        scratch.log(),
        [
            "build start",
            "build end",
            "binary cpu_soak",
            "binary gpu_soak settles",
            "request",
            "judge 0 stopped"
        ]
    );
    // A failure already seen still fails the run.
    let scratch = Scratch::new("long-deny-fail", "deny");
    let list = main_tier_list(LIST).expect("list");
    let run = long_build::run_lines(
        &list,
        &inventory(),
        &mut scratch.slot("1"),
        None,
        &mut LoggedSteps {
            scratch: &scratch,
            failing: vec!["cpu_soak".into()],
            stopped: false,
        },
    )
    .expect("run");
    assert_eq!(run.verdict, Verdict::Fail);
    assert_eq!(run.exit_code(), 1);
}

#[test]
fn gpu_slot_long_tests_nothing_to_judge_or_no_lock_command_makes_no_request() {
    let scratch = Scratch::new("long-nothing", "grant");
    let body = |slot: &mut Slot| Ok(long_tests(&scratch, slot, false).exit_code());
    let code = decided(
        "long-tests",
        "every listed binary and feature line",
        Decision::Nothing("nothing new to judge".into()),
        || Ok(scratch.slot("30")),
        body,
    )
    .expect("decided");
    assert_eq!(code, 0);
    let code = decided(
        "long-tests",
        "every listed binary and feature line",
        Decision::Everything("a fixture".into()),
        || Err("no lock command".into()),
        body,
    )
    .expect("decided");
    assert_eq!(code, EXIT_UNJUDGED);
    assert_eq!(scratch.log(), Vec::<String>::new());
}

#[test]
fn gpu_slot_finds_the_newest_installed_script_when_none_is_named() {
    let home = Scratch::new("home", "grant");
    for (host, version) in [
        (".claude", "3.9.0"),
        (".codex", "3.14.10"),
        (".claude", "x"),
    ] {
        let dir = home.dir.join(host).join(format!(
            "plugins/cache/ryannel-skills/orchestrate/{version}/skills/orchestration/lead/scripts"
        ));
        std::fs::create_dir_all(&dir).expect("cache");
        std::fs::write(dir.join("agent_loop.py"), "").expect("script");
    }
    let found = find_script(None, Some(&home.dir)).expect("found");
    assert!(found.to_string_lossy().contains("/.codex/"), "{found:?}");
    assert!(found.to_string_lossy().contains("/3.14.10/"), "{found:?}");
    assert_eq!(find_script(None, Some(Path::new("/nonexistent"))), None);
}

#[test]
fn gpu_slot_long_holds_split_the_real_list_so_no_hold_runs_two_device_cases() {
    let list = main_tier_list(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.config/long-tests.txt"),
        )
        .expect("list"),
    )
    .expect("parsed list");
    let inventory =
        Inventory::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).expect("inventory");
    let mut device_holds = 0;
    for entry in &list.long {
        for hold in long_build::long_holds(entry, &inventory) {
            if hold.need.takes_slot() {
                device_holds += 1;
                let cases = hold.cases.expect("a covered binary names its cases");
                assert_eq!(
                    cases.len(),
                    1,
                    "{} {}: {cases:?}",
                    entry.package,
                    entry.binary
                );
            }
        }
    }
    assert!(device_holds > 0);
    // The field flythroughs (together 1,282-2,612 s on main before WP50 cut the mixed-mesh one into
    // ten spans) take a hold each: the sprite flythrough and the ten spans.
    let field = list
        .long
        .iter()
        .find(|entry| entry.binary == "field_occlusion_gpu")
        .expect("field_occlusion_gpu is listed");
    let holds = long_build::long_holds(field, &inventory);
    assert_eq!(
        holds
            .iter()
            .filter(|hold| hold.need == Need::Device)
            .count(),
        11
    );
}

#[test]
fn gpu_slot_long_case_counts_come_from_libtest_result_lines() {
    assert_eq!(
        long_build::result_count(
            "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.0s"
        ),
        2
    );
    assert_eq!(
        long_build::result_count("test result: FAILED. 1 passed; 1 failed; 3 ignored;"),
        2
    );
    assert_eq!(
        long_build::result_count("test result: ok. 0 passed; 0 failed;"),
        0
    );
    assert_eq!(long_build::result_count("test a ... ok"), 0);
}

#[test]
fn gpu_slot_long_binary_run_by_named_cases_fails_when_fewer_ran_than_were_named() {
    let named = vec!["renamed_case".to_owned(), "kept_case".to_owned()];
    // `--exact` with a misnamed case: libtest exits 0 having run only the case it found.
    let output = "running 1 test\ntest kept_case ... ok\n\n\
                  test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.1s\n";
    let ran = long_build::relay_counts(output.as_bytes());
    assert_eq!(ran, 1);
    let verdict = long_build::binary_verdict("pkg bin", true, Some(&named), ran);
    assert_eq!(
        verdict.as_deref(),
        Some("pkg bin (ran 1 of the 2 named case(s))")
    );
    // Every named case ran: a pass.
    assert_eq!(
        long_build::binary_verdict("pkg bin", true, Some(&named), 2),
        None
    );
    // A whole-binary run is judged by its exit alone; a failed harness fails either way.
    assert_eq!(long_build::binary_verdict("pkg bin", true, None, 0), None);
    assert_eq!(
        long_build::binary_verdict("pkg bin", false, Some(&named), 2).as_deref(),
        Some("pkg bin")
    );
}
