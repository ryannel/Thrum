//! Scratch repositories for the main-branch commands' pass entries and failure record (GATE-TIME
//! WP40.1). Every test name contains `since_pass`, which is how the item's check finds them.
//!
//! Each run here goes through the same path as the real command: [`recorded`] around the
//! decision, which ends at once for nothing to judge and otherwise calls a stand-in for the
//! command's work. The stand-in records that it ran ("built") and exits as the test asks.

use super::{
    Decision, MainCommand, check_all_decision, device_decision, judged, narrowed_runs, recorded,
};
use crate::{
    check_schedule::Step,
    selection::{CheckSelection, Graph, Package, steps::Part, suites},
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

const COMMANDS: [MainCommand; 3] = [
    MainCommand::GpuWorkspace,
    MainCommand::LongTests,
    MainCommand::CheckAll,
];

const STEPS: [Step; 16] = [
    Step::Profile2d,
    Step::SdkSurface,
    Step::SdkGuides,
    Step::ExactBaseline,
    Step::RepoGuards,
    Step::UndeclaredReads,
    Step::ScriptSuites,
    Step::GameRulesSuite,
    Step::Format,
    Step::ClippyWorkspace,
    Step::ClippyWasm,
    Step::CheckWindows,
    Step::ClippyFeatureTests,
    Step::WorkspaceTests,
    Step::DocTests,
    Step::DrawProbe,
];

/// What one run did.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ran {
    /// Ended at once, building nothing, with this line.
    Nothing(String),
    /// `check-all` only: the steps a narrowed run takes, and the guards' controls it dispatches.
    Narrowed {
        steps: Vec<Step>,
        merge_steps: Vec<Step>,
        controls: Vec<Part>,
    },
    /// Ran everything the command runs, for this reason.
    Everything(String),
}

impl Ran {
    fn everything(&self) -> bool {
        matches!(self, Self::Everything(_))
    }
}

/// A scratch repository with packages `a` (whose cases the device commands run) and `b`, the
/// guards' scripts, the 2D profile's configuration and a plan.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("xtask-since-pass-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        std::fs::create_dir_all(&root).unwrap();
        let scratch = Self { root };
        scratch.git(&["init", "--quiet", "--initial-branch=main"]);
        for (path, text) in [
            ("Cargo.toml", "[workspace]\n"),
            ("crates/a/src/lib.rs", "a"),
            ("crates/b/src/lib.rs", "b"),
            ("docs/plans/M/PLAN.md", "plan"),
            ("scripts/sim2d_profile.py", "print('profile')\n"),
            ("scripts/sdk_surface.py", "print('surface')\n"),
            (".config/sim2d-profile/fixture.rs", "fixture"),
            (".config/architecture.toml", "[packages.a]\n"),
            (".config/device-tests.tsv", "a\n"),
        ] {
            scratch.write(path, text);
        }
        scratch.commit("start");
        scratch
    }

    fn git(&self, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(&self.root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "core.fsync=none",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "--quiet", "--allow-empty", "-m", message]);
        self.head()
    }

    fn head(&self) -> String {
        crate::pass_record::head(&self.root).unwrap()
    }

    /// Changes each of `paths` in one commit and returns it.
    fn land(&self, paths: &[&str]) -> String {
        for path in paths {
            let old = std::fs::read_to_string(self.root.join(path)).unwrap_or_default();
            self.write(path, &format!("{old}+"));
        }
        self.commit(&paths.join(" "))
    }

    fn checkout(&self, commit: &str) {
        self.git(&["checkout", "--quiet", "--detach", commit]);
    }

    /// Runs `command`'s decision on the current checkout without re-checking tree cleanliness.
    fn decide(&self, command: MainCommand) -> Ran {
        let dir = self.root.as_path();
        let judged = judged(dir, command);
        let decision = match command {
            MainCommand::CheckAll => {
                check_all_decision(dir, &judged, || Ok(graph()), |paths| closures(dir, paths))
            }
            _ => device_decision(command, &judged, || Ok(graph()), || Ok(case_packages())),
        };
        match decision {
            Decision::Nothing(line) => Ran::Nothing(line),
            Decision::Narrowed(chosen) => narrowed(&chosen),
            Decision::Everything(why) => Ran::Everything(why),
        }
    }

    /// Runs `command` as the real command does, where everything it runs exits `code`.
    fn run(&self, command: MainCommand, code: u8) -> (u8, Ran) {
        let dir = self.root.as_path();
        let mut ran = None;
        let exit = recorded(dir, command, false, |_, _| {
            let judged = judged(dir, command);
            let decision = match command {
                MainCommand::CheckAll => {
                    check_all_decision(dir, &judged, || Ok(graph()), |paths| closures(dir, paths))
                }
                _ => device_decision(command, &judged, || Ok(graph()), || Ok(case_packages())),
            };
            let (result, what) = match decision {
                Decision::Nothing(line) => (0, Ran::Nothing(line)),
                Decision::Narrowed(chosen) => (code, narrowed(&chosen)),
                Decision::Everything(why) => (code, Ran::Everything(why)),
            };
            ran = Some(what);
            Ok(result)
        })
        .unwrap();
        (exit, ran.unwrap())
    }

    fn entry(&self, command: MainCommand) -> Option<String> {
        let tree = self.git(&["rev-parse", "HEAD^{tree}"]);
        let path = self
            .root
            .join(".git/thrum-pass-record")
            .join(command.name())
            .join(format!("{tree}.json"));
        std::fs::read_to_string(path).ok()
    }

    fn failure(&self, command: MainCommand, commit: &str) -> bool {
        self.root
            .join(".git/thrum-failure-record")
            .join(command.name())
            .join(format!("{commit}.json"))
            .is_file()
    }

    fn clear_records(&self) {
        drop(std::fs::remove_dir_all(
            self.root.join(".git/thrum-pass-record"),
        ));
        drop(std::fs::remove_dir_all(
            self.root.join(".git/thrum-failure-record"),
        ));
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.root));
    }
}

fn graph() -> Graph {
    Graph {
        packages: vec![
            Package::simple("a", "crates/a", &[]),
            Package::simple("b", "crates/b", &["a"]),
        ],
    }
}

fn case_packages() -> BTreeSet<String> {
    BTreeSet::from(["a".to_owned()])
}

fn closures(dir: &Path, paths: &[String]) -> Result<suites::Dependencies, String> {
    suites::script_closures(dir, paths, &CheckSelection::script_roots())
        .map_err(|error| error.to_string())
}

/// What a narrowed `check-all` takes: its steps, the steps `./dev check` takes for the same
/// selection, and the guard controls it dispatches.
fn narrowed(chosen: &CheckSelection) -> Ran {
    let steps = STEPS
        .into_iter()
        .filter(|step| narrowed_runs(&chosen.steps, *step))
        .collect();
    let merge_steps = STEPS
        .into_iter()
        .filter(|step| chosen.steps.runs_step_for(*step, false))
        .collect();
    let mut controls = Vec::new();
    for (check, control) in [
        (Part::Profile2dCheck, Part::Profile2dControls),
        (Part::SdkSurfaceCheck, Part::SdkSurfaceControls),
    ] {
        for (part, action, active) in
            crate::guard_actions(&chosen.steps, check, control, false, true)
        {
            if action == "controls" && active {
                controls.push(part);
            }
            if part == Part::Profile2dCheck && active {
                assert_eq!(
                    action, "check-merge",
                    "a narrowed run checks as the merge does"
                );
            }
        }
    }
    Ran::Narrowed {
        steps,
        merge_steps,
        controls,
    }
}

fn assert_narrowed(ran: &Ran, controls: &[Part]) {
    let Ran::Narrowed {
        steps,
        merge_steps,
        controls: dispatched,
    } = ran
    else {
        panic!("expected a narrowed check-all, got {ran:?}");
    };
    for step in [Step::WorkspaceTests, Step::DocTests, Step::GameRulesSuite] {
        assert!(!steps.contains(&step), "{step:?} ran: {steps:?}");
    }
    // Every step `./dev check` takes, and beyond them only a guard step for its controls.
    for step in merge_steps {
        assert!(steps.contains(step), "{step:?} missing from {steps:?}");
    }
    for step in steps {
        assert!(
            merge_steps.contains(step) || matches!(step, Step::Profile2d | Step::SdkSurface),
            "{step:?} is not a step `./dev check` takes: {merge_steps:?}"
        );
    }
    assert_eq!(dispatched, controls);
}

/// Passes every command on the first commit, so each has an entry there.
fn passed_everywhere(scratch: &Scratch) {
    for command in COMMANDS {
        let (code, ran) = scratch.run(command, 0);
        assert_eq!(code, 0);
        assert!(ran.everything(), "{command:?} has no entry yet: {ran:?}");
        assert!(scratch.entry(command).is_some());
    }
}

#[test]
fn since_pass_docs_only_change_ends_at_once_for_the_device_commands_and_narrows_check_all() {
    let scratch = Scratch::new("docs");
    passed_everywhere(&scratch);
    let ancestor = scratch.head();
    scratch.land(&["docs/plans/M/PLAN.md", "docs/plans/M/LOG.md"]);
    for command in [MainCommand::GpuWorkspace, MainCommand::LongTests] {
        // The stand-in would fail: a run that built anything could not exit 0.
        let (code, ran) = scratch.run(command, 1);
        assert_eq!(code, 0, "{command:?}");
        let Ran::Nothing(line) = ran else {
            panic!("{command:?} built: {ran:?}");
        };
        assert!(line.contains(&ancestor), "names the ancestor: {line}");
        assert!(line.contains("builds nothing"), "{line}");
        assert!(scratch.entry(command).is_some(), "the tip is recorded");
    }
    let (code, ran) = scratch.run(MainCommand::CheckAll, 0);
    assert_eq!(code, 0);
    assert_narrowed(&ran, &[]);
    // Its own tree passed now: nothing more to judge on it.
    assert!(matches!(
        scratch.run(MainCommand::CheckAll, 1).1,
        Ran::Nothing(_)
    ));
}

#[test]
fn since_pass_guard_script_or_profile_change_ends_device_commands_and_runs_its_controls() {
    let scratch = Scratch::new("guards");
    passed_everywhere(&scratch);
    let ancestor = scratch.head();
    for (path, controls) in [
        ("scripts/sim2d_profile.py", vec![Part::Profile2dControls]),
        (
            ".config/sim2d-profile/fixture.rs",
            vec![Part::Profile2dControls],
        ),
        ("scripts/sdk_surface.py", vec![Part::SdkSurfaceControls]),
    ] {
        scratch.checkout(&ancestor);
        scratch.land(&[path]);
        for command in [MainCommand::GpuWorkspace, MainCommand::LongTests] {
            let (code, ran) = scratch.run(command, 1);
            assert_eq!(code, 0, "{path}: {command:?}");
            let Ran::Nothing(line) = ran else {
                panic!("{path}: {command:?} built: {ran:?}");
            };
            assert!(line.contains(&ancestor), "{line}");
        }
        let (code, ran) = scratch.run(MainCommand::CheckAll, 0);
        assert_eq!(code, 0);
        assert_narrowed(&ran, &controls);
    }
}

#[test]
fn since_pass_rust_file_shared_input_or_unruled_path_runs_everything() {
    let scratch = Scratch::new("everything");
    passed_everywhere(&scratch);
    let ancestor = scratch.head();
    for (index, path) in [
        "crates/a/src/lib.rs",
        "crates/b/src/lib.rs",
        "Cargo.toml",
        "tools/xtask/src/main.rs",
        "unruled/file.txt",
        ".config/device-tests.tsv",
    ]
    .into_iter()
    .enumerate()
    {
        scratch.checkout(&ancestor);
        scratch.land(&[path]);
        for command in COMMANDS {
            let ran = if index == 0 {
                let (code, ran) = scratch.run(command, 0);
                assert_eq!(code, 0);
                ran
            } else {
                scratch.decide(command)
            };
            assert!(ran.everything(), "{path}: {command:?} {ran:?}");
        }
    }
}

#[test]
fn since_pass_without_an_entry_for_the_command_runs_everything() {
    let scratch = Scratch::new("none");
    scratch.land(&["docs/plans/M/PLAN.md"]);
    for command in COMMANDS {
        let (_, ran) = scratch.run(command, 0);
        let Ran::Everything(why) = ran else {
            panic!("{command:?}: {ran:?}");
        };
        assert!(why.contains("has a pass entry"), "{why}");
    }
}

#[test]
fn since_pass_entries_of_another_command_or_of_the_test_command_are_not_used() {
    let scratch = Scratch::new("other");
    // A pass of `./dev check` and of `gpu-tests --workspace` alone.
    let check = crate::pass_record::Recording::start(&scratch.root, Some("check")).unwrap();
    check.finish(&scratch.root, 0);
    scratch.run(MainCommand::GpuWorkspace, 0);
    scratch.land(&["docs/plans/M/PLAN.md"]);
    assert!(matches!(
        scratch.run(MainCommand::GpuWorkspace, 1).1,
        Ran::Nothing(_)
    ));
    for command in [MainCommand::LongTests, MainCommand::CheckAll] {
        assert!(scratch.run(command, 0).1.everything(), "{command:?}");
    }
}

#[test]
fn since_pass_failure_leaves_a_record_and_no_entry_and_unjudged_leaves_neither() {
    let scratch = Scratch::new("exits");
    let commit = scratch.head();
    for command in COMMANDS {
        let (code, ran) = scratch.run(command, 75);
        assert_eq!((code, ran.everything()), (75, true));
        assert!(scratch.entry(command).is_none(), "{command:?}");
        assert!(!scratch.failure(command, &commit), "{command:?}");
        let (code, _) = scratch.run(command, 1);
        assert_eq!(code, 1);
        assert!(scratch.entry(command).is_none(), "{command:?}");
        assert!(scratch.failure(command, &commit), "{command:?}");
    }
    // An error is a failure too.
    scratch.clear_records();
    for command in COMMANDS {
        let failed = recorded(&scratch.root, command, false, |_, _| Err("broken".into()));
        assert!(failed.is_err());
        assert!(scratch.failure(command, &commit), "{command:?}");
    }
}

#[test]
fn since_pass_ancestor_with_its_own_entry_runs_everything_while_a_descendant_failed() {
    let scratch = Scratch::new("ancestor");
    passed_everywhere(&scratch);
    let ancestor = scratch.head();
    let before: Vec<_> = COMMANDS
        .iter()
        .map(|&command| (command, scratch.entry(command).unwrap()))
        .collect();
    let failing = scratch.land(&["crates/a/src/lib.rs"]);
    for command in COMMANDS {
        assert_eq!(scratch.run(command, 1).0, 1);
        assert!(scratch.failure(command, &failing));
    }
    // The last passing commit really runs again, and exits by what it ran.
    scratch.checkout(&ancestor);
    for (command, before) in before {
        for verdict in [0, 1] {
            let (code, ran) = scratch.run(command, verdict);
            let Ran::Everything(why) = ran else {
                panic!("{command:?}: {ran:?}");
            };
            assert!(why.contains("failure record"), "{why}");
            assert_eq!(code, verdict, "{command:?}");
            assert_eq!(scratch.entry(command).unwrap(), before, "entry as it was");
            assert!(scratch.failure(command, &failing), "still in force");
        }
    }
}

#[test]
fn since_pass_ancestor_without_an_entry_runs_everything_while_a_descendant_failed() {
    let scratch = Scratch::new("docs-ancestor");
    passed_everywhere(&scratch);
    let docs = scratch.land(&["docs/plans/M/PLAN.md"]);
    scratch.land(&["crates/a/src/lib.rs"]);
    for command in COMMANDS {
        assert_eq!(scratch.run(command, 1).0, 1);
    }
    scratch.checkout(&docs);
    for command in COMMANDS {
        let (code, ran) = scratch.run(command, 0);
        assert_eq!(code, 0);
        assert!(ran.everything(), "{command:?}: {ran:?}");
    }
}

#[test]
fn since_pass_commit_off_the_failing_line_uses_the_pass_record() {
    let scratch = Scratch::new("off-line");
    passed_everywhere(&scratch);
    let ancestor = scratch.head();
    // A branch from the passing commit fails; main's next tip changes only docs.
    scratch.git(&["checkout", "--quiet", "-b", "side"]);
    let failing = scratch.land(&["crates/a/src/lib.rs"]);
    for command in COMMANDS {
        assert_eq!(scratch.run(command, 1).0, 1);
    }
    scratch.git(&["checkout", "--quiet", "main"]);
    scratch.land(&["docs/plans/M/PLAN.md"]);
    for command in COMMANDS {
        // The device commands' stand-in would fail if they built; a narrowed check-all passes.
        let stand_in = u8::from(command != MainCommand::CheckAll);
        let (code, ran) = scratch.run(command, stand_in);
        assert_eq!(code, 0, "{command:?}");
        match command {
            MainCommand::CheckAll => assert_narrowed(&ran, &[]),
            _ => assert!(matches!(ran, Ran::Nothing(ref line) if line.contains(&ancestor))),
        }
    }
    // A pass on the failing commit itself drops its record.
    scratch.checkout(&failing);
    for command in COMMANDS {
        assert_eq!(scratch.run(command, 0).0, 0);
        assert!(!scratch.failure(command, &failing), "{command:?}");
    }
}
