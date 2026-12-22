//! Scratch repositories for confirming and tracing a failure on main (GATE-TIME WP42.1). Every
//! test name contains `retrace`, which is how the item's check finds them.
//!
//! Each run goes through the real command's path: [`recorded`] around the [`Plan`] that
//! [`plan`](super::plan) reads from the failure record, and the real narrowing of each command
//! (`gpu_cases`, `LongOnly` through `long_build::run_lines`, `CheckOnly` and `check_found`) over
//! the inventory and main-tier list of the commit checked out. A stand-in runs each case, binary,
//! line or step: it fails those the test names and records what ran.

use std::{collections::BTreeSet, error::Error, path::PathBuf};

use super::{
    CheckOnly, Found, LongOnly, Plan, STEPS, check_found, gpu_cases, gpu_item, step_item, test_item,
};
use crate::{
    FeatureTests, LongTestBinary, MainTierList,
    check_schedule::Step,
    device_tests::{Inventory, TestCase},
    gpu_slot::{Slot, Watch},
    load_verdict::{Stopped, Verdict},
    long_build::{self, LongSteps},
    selection::{Graph, Package},
    since_pass::{Decision, MainCommand, check_all_decision, device_decision, judged, recorded},
};

const COMMANDS: [MainCommand; 3] = [
    MainCommand::GpuWorkspace,
    MainCommand::LongTests,
    MainCommand::CheckAll,
];

/// Package `a`'s cases: two workspace device cases, two CPU cases, a long-test binary with a
/// CPU case and two device cases, and a device case behind feature `draw`.
const INVENTORY: &str = "\
a::it\tgpu_one\tdevice\tworkspace\tcrates/a/tests/it.rs
a::it\tgpu_two\tdevice\tworkspace\tcrates/a/tests/it.rs
a::it\tcpu_one\tcpu\tworkspace\tcrates/a/tests/it.rs
a::it\tcpu_two\tcpu\tworkspace\tcrates/a/tests/it.rs
a::soak\tsettles\tcpu\tignored:workspace, long:a:soak:release\tcrates/a/tests/soak.rs
a::soak\tdraws\tdevice\tignored:workspace, long:a:soak:release\tcrates/a/tests/soak.rs
a::soak\tflies\tdevice\tignored:workspace, long:a:soak:release\tcrates/a/tests/soak.rs
a::it\tprobe\tdevice\tfeature:a:draw\tcrates/a/tests/it.rs
";

const LIST: &str = "a soak release\na cpu_soak release\na features=draw it\n";

/// One item of each command that a test makes fail, and one it leaves passing.
fn failing(command: MainCommand) -> (String, String) {
    match command {
        MainCommand::GpuWorkspace => ("case a::it gpu_one".into(), "case a::it gpu_two".into()),
        MainCommand::LongTests => (
            "long-case a soak draws".into(),
            "feature a features=draw it".into(),
        ),
        MainCommand::CheckAll => ("test a::it cpu_one".into(), step_item(Step::Format)),
    }
}

/// What one run did.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ran {
    /// Ended at once, running nothing.
    Nothing,
    /// The whole command, or a run decided from the pass record: these items ran.
    Whole(BTreeSet<String>),
    /// A run a failure record narrowed: these items ran.
    Narrowed(BTreeSet<String>),
}

struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("xtask-retrace-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        std::fs::create_dir_all(&root).unwrap();
        let scratch = Self { root };
        scratch.git(&["init", "--quiet", "--initial-branch=main"]);
        for (path, text) in [
            ("Cargo.toml", "[workspace]\n"),
            ("crates/a/src/lib.rs", "a"),
            ("docs/plans/M/PLAN.md", "plan"),
            (".config/architecture.toml", "[packages.a]\n"),
            (".config/device-tests.tsv", INVENTORY),
            (".config/long-tests.txt", LIST),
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

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "--quiet", "--allow-empty", "-m", message]);
        crate::pass_record::head(&self.root).unwrap()
    }

    /// A commit that changes package `a`, which every command runs for.
    fn land(&self) -> String {
        let old = self.read("crates/a/src/lib.rs");
        self.write("crates/a/src/lib.rs", &format!("{old}+"));
        self.commit("a")
    }

    fn checkout(&self, commit: &str) {
        self.git(&["checkout", "--quiet", "--detach", commit]);
    }

    /// Runs `command` as the real command does, where each item in `fails` fails. `partial`
    /// makes a whole run stop short of running everything else, as a check-all lane does after
    /// a failed step.
    fn run_with(
        &self,
        command: MainCommand,
        whole: bool,
        fails: &[&str],
        partial: bool,
    ) -> (u8, Ran) {
        let dir = self.root.as_path();
        let fails: BTreeSet<String> = fails.iter().map(|item| (*item).to_owned()).collect();
        let inventory = Inventory::read(dir).unwrap();
        let list = crate::main_tier_list(&self.read(".config/long-tests.txt")).unwrap();
        let mut ran = None;
        let code = recorded(dir, command, whole, |plan, found| {
            let (code, what) = match plan {
                Plan::Retrace(narrowed) => {
                    let items = narrowed_run(command, &narrowed.items, &inventory, &list, &fails);
                    (failed(&items, &fails), Ran::Narrowed(items))
                }
                Plan::Whole => whole_run(command, &inventory, &list, &fails, partial, found),
                Plan::Decide => {
                    let judged = judged(dir, command);
                    let decision = match command {
                        MainCommand::CheckAll => check_all_decision(
                            dir,
                            &judged,
                            || Ok(graph()),
                            |_| Err("no scripts here".into()),
                        ),
                        _ => device_decision(
                            command,
                            &judged,
                            || Ok(graph()),
                            || Ok(BTreeSet::from(["a".to_owned()])),
                        ),
                    };
                    match decision {
                        Decision::Nothing(_) => (0, Ran::Nothing),
                        _ => whole_run(command, &inventory, &list, &fails, partial, found),
                    }
                }
            };
            ran = Some(what);
            Ok(code)
        })
        .unwrap();
        (code, ran.unwrap())
    }

    fn run(&self, command: MainCommand, fails: &[&str]) -> (u8, Ran) {
        self.run_with(command, false, fails, false)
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

    fn record(&self, command: MainCommand, commit: &str) -> Option<String> {
        let path = self
            .root
            .join(".git/thrum-failure-record")
            .join(command.name())
            .join(format!("{commit}.json"));
        std::fs::read_to_string(path).ok()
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
        packages: vec![Package::simple("a", "crates/a", &[])],
    }
}

fn failed(ran: &BTreeSet<String>, fails: &BTreeSet<String>) -> u8 {
    u8::from(ran.iter().any(|item| fails.contains(item)))
}

fn cpu_tests(inventory: &Inventory) -> Vec<String> {
    inventory
        .workspace_cases(false, None)
        .iter()
        .map(TestCase::full_name)
        .collect()
}

/// The whole command: every item it runs, with its failure record's items in `found`.
fn whole_run(
    command: MainCommand,
    inventory: &Inventory,
    list: &MainTierList,
    fails: &BTreeSet<String>,
    partial: bool,
    found: &mut Found,
) -> (u8, Ran) {
    let (ran, items) = match command {
        MainCommand::GpuWorkspace => {
            let ran: BTreeSet<String> = inventory
                .workspace_cases(true, None)
                .iter()
                .chain(&inventory.draw_probe_cases(true, None))
                .map(gpu_item)
                .collect();
            let items = ran.intersection(fails).cloned().collect();
            (ran, items)
        }
        MainCommand::LongTests => {
            let run = long_run(list, inventory, None, fails);
            (run.0, run.1.unwrap())
        }
        MainCommand::CheckAll => {
            let mut ran: BTreeSet<String> = STEPS.into_iter().map(step_item).collect();
            ran.extend(cpu_tests(inventory).iter().map(|name| test_item(name)));
            let failed_tests: BTreeSet<String> = cpu_tests(inventory)
                .into_iter()
                .filter(|name| fails.contains(&test_item(name)))
                .collect();
            let mut failed_steps: Vec<String> = STEPS
                .into_iter()
                .filter(|step| fails.contains(&step_item(*step)))
                .map(|step| step.name().to_owned())
                .collect();
            if !failed_tests.is_empty() {
                failed_steps.push(Step::WorkspaceTests.name().to_owned());
            }
            let items = check_found(&failed_steps, &failed_tests, inventory).unwrap();
            (ran, items)
        }
    };
    found.set(items, !partial);
    (failed(&ran, fails), Ran::Whole(ran))
}

/// A narrowed run: only what `items` names that exists at this commit.
fn narrowed_run(
    command: MainCommand,
    items: &BTreeSet<String>,
    inventory: &Inventory,
    list: &MainTierList,
    fails: &BTreeSet<String>,
) -> BTreeSet<String> {
    match command {
        MainCommand::GpuWorkspace => gpu_cases(inventory, items)
            .0
            .iter()
            .map(|name| format!("case {name}"))
            .collect(),
        MainCommand::LongTests => {
            let only = LongOnly::new(items);
            let (narrowed, _) = only.list(list, inventory);
            if narrowed.long.is_empty() && narrowed.features.is_empty() {
                return BTreeSet::new();
            }
            long_run(&narrowed, inventory, Some(&only), fails).0
        }
        MainCommand::CheckAll => {
            let only = CheckOnly::new(items, inventory);
            let mut ran: BTreeSet<String> = STEPS
                .into_iter()
                .filter(|step| only.runs(*step) && *step != Step::WorkspaceTests)
                .map(step_item)
                .collect();
            if only.runs(Step::WorkspaceTests) {
                if let Some(cases) = &only.tests {
                    ran.extend(cases.iter().map(|case| test_item(&case.full_name())));
                } else {
                    ran.insert(step_item(Step::WorkspaceTests));
                    ran.extend(cpu_tests(inventory).iter().map(|name| test_item(name)));
                }
            }
            ran
        }
    }
}

/// `./dev long-tests` through the real [`long_build::run_lines`] with stand-in steps: what ran,
/// and the run's failure-record items.
fn long_run(
    list: &MainTierList,
    inventory: &Inventory,
    only: Option<&LongOnly>,
    fails: &BTreeSet<String>,
) -> (BTreeSet<String>, Option<BTreeSet<String>>) {
    let mut steps = StandIn {
        fails,
        ran: BTreeSet::new(),
    };
    let run = long_build::run_lines(list, inventory, &mut Slot::NotOwn, only, &mut steps).unwrap();
    (steps.ran, run.items)
}

struct StandIn<'a> {
    fails: &'a BTreeSet<String>,
    ran: BTreeSet<String>,
}

impl LongSteps for StandIn<'_> {
    fn build(&mut self, _: &MainTierList, _: &Inventory, _: &mut Vec<String>) -> crate::TaskResult {
        Ok(())
    }

    fn binary(
        &mut self,
        entry: &LongTestBinary,
        cases: Option<&[String]>,
        _: &Watch<'_>,
    ) -> Result<Option<String>, Box<dyn Error>> {
        let items = super::hold_items(entry, cases);
        let failed = items.iter().any(|item| self.fails.contains(item));
        self.ran.extend(items);
        Ok(failed.then(|| format!("{} {}", entry.package, entry.binary)))
    }

    fn feature(
        &mut self,
        _: usize,
        entry: &FeatureTests,
        _: &[TestCase],
        _: &Watch<'_>,
    ) -> Result<Vec<Stopped>, String> {
        let item = super::feature_item(entry);
        let failed = self.fails.contains(&item);
        self.ran.insert(item);
        if failed {
            Err("exit 100".into())
        } else {
            Ok(Vec::new())
        }
    }

    fn judge(
        &mut self,
        failed: &[String],
        _: Vec<Stopped>,
    ) -> Result<long_build::Judged, Box<dyn Error>> {
        let verdict = if failed.is_empty() {
            Verdict::Pass
        } else {
            Verdict::Fail
        };
        Ok((verdict, Vec::new(), Vec::new()))
    }
}

fn narrowed(items: &[&str]) -> Ran {
    Ran::Narrowed(items.iter().map(|item| (*item).to_owned()).collect())
}

/// A passing first commit with every command's entry, and a commit after it on which each
/// command's failing item fails: the ancestor, the failing commit and each command's record.
fn failing_line_all(scratch: &Scratch) -> (String, String, Vec<(MainCommand, String)>) {
    let ancestor = scratch.land();
    for command in COMMANDS {
        assert_eq!(scratch.run(command, &[]).0, 0);
        assert!(scratch.entry(command).is_some());
    }
    let failing = scratch.land();
    let mut records = Vec::new();
    for command in COMMANDS {
        let (bad, _) = failing_items(command);
        let (code, ran) = scratch.run(command, &[&bad]);
        assert_eq!(code, 1, "{command:?}");
        assert!(matches!(ran, Ran::Whole(_)), "{command:?}: {ran:?}");
        let record = scratch
            .record(command, &failing)
            .expect("the failure record");
        records.push((command, record));
    }
    (ancestor, failing, records)
}

fn failing_items(command: MainCommand) -> (String, String) {
    failing(command)
}

#[test]
fn retrace_failure_record_holds_what_failed_and_whether_all_else_ran() {
    let scratch = Scratch::new("record");
    let (_, _, records) = failing_line_all(&scratch);
    for (command, record) in records {
        let (bad, good) = failing(command);
        let value: serde_json::Value = serde_json::from_str(&record).unwrap();
        assert_eq!(value["failed"], serde_json::json!([bad]), "{command:?}");
        assert_eq!(value["whole"], serde_json::json!(true));
        assert!(!record.contains(&good), "{command:?}: {record}");
    }
}

#[test]
fn retrace_second_run_on_the_failing_commit_runs_only_what_failed_says_so_and_a_pass_writes_the_entry()
 {
    let scratch = Scratch::new("confirm-pass");
    let (_, failing_commit, _) = failing_line_all(&scratch);
    for command in COMMANDS {
        let (bad, _) = failing(command);
        // (1) It says so, before it runs.
        let Plan::Retrace(plan) = super::plan(&scratch.root, command.name(), false) else {
            panic!("{command:?}: not narrowed");
        };
        assert_eq!(plan.own, Some(true));
        assert!(
            plan.line.contains("takes only what failed"),
            "{}",
            plan.line
        );
        assert!(plan.line.contains(&bad), "{}", plan.line);
        assert!(
            plan.line.contains("--whole` runs everything"),
            "{}",
            plan.line
        );
        // (2) What was recorded passes now: exit 0, the pass entry, the record dropped.
        let (code, ran) = scratch.run(command, &[]);
        assert_eq!(ran, narrowed(&[&bad]), "{command:?}");
        assert_eq!(code, 0, "{command:?}");
        assert!(scratch.entry(command).is_some(), "{command:?}: no entry");
        assert!(
            scratch.record(command, &failing_commit).is_none(),
            "{command:?}"
        );
        // The commit now passed: the next run has nothing new to judge.
        assert_eq!(
            scratch.run(command, &[&bad]),
            (0, Ran::Nothing),
            "{command:?}"
        );
    }
}

#[test]
fn retrace_narrowed_failure_on_the_failing_commit_exits_1_and_leaves_the_record_unchanged() {
    let scratch = Scratch::new("confirm-fail");
    let (_, failing_commit, records) = failing_line_all(&scratch);
    for (command, record) in records {
        let (bad, good) = failing(command);
        // (3) Even with another item failing too, it runs and records only what was recorded.
        let (code, ran) = scratch.run(command, &[&bad, &good]);
        assert_eq!((code, ran), (1, narrowed(&[&bad])), "{command:?}");
        assert_eq!(scratch.record(command, &failing_commit).unwrap(), record);
        assert!(scratch.entry(command).is_none(), "{command:?}");
    }
}

#[test]
fn retrace_narrowed_pass_writes_no_entry_when_the_first_run_did_not_run_everything_else() {
    let scratch = Scratch::new("partial");
    scratch.land();
    let failing_commit = scratch.land();
    for command in COMMANDS {
        let (bad, _) = failing(command);
        assert_eq!(scratch.run_with(command, false, &[&bad], true).0, 1);
        let record = scratch.record(command, &failing_commit).unwrap();
        assert!(record.contains("\"whole\":false"), "{record}");
        let (code, ran) = scratch.run(command, &[]);
        assert_eq!((code, ran), (0, narrowed(&[&bad])), "{command:?}");
        assert!(
            scratch.entry(command).is_none(),
            "{command:?}: a narrowed pass wrote one"
        );
        // The record is dropped, so the next run takes WP40's whole run, which can write it.
        assert!(scratch.record(command, &failing_commit).is_none());
        let (code, ran) = scratch.run(command, &[]);
        assert!(matches!(ran, Ran::Whole(_)), "{command:?}: {ran:?}");
        assert_eq!(code, 0);
        assert!(scratch.entry(command).is_some());
    }
}

#[test]
fn retrace_ancestor_without_an_entry_runs_only_what_failed_and_writes_no_entry() {
    let scratch = Scratch::new("ancestor-none");
    let ancestor = scratch.land();
    let failing_commit = scratch.land();
    let mut records = Vec::new();
    for command in COMMANDS {
        let (bad, _) = failing(command);
        assert_eq!(scratch.run(command, &[&bad]).0, 1);
        records.push((command, scratch.record(command, &failing_commit).unwrap()));
    }
    // (4) Two commits back, where no run ever passed.
    scratch.checkout(&ancestor);
    for (command, record) in records {
        let (bad, good) = failing(command);
        for verdict in [0, 1] {
            let fails: &[&str] = if verdict == 1 {
                &[&bad, &good]
            } else {
                &[&good]
            };
            let (code, ran) = scratch.run(command, fails);
            assert_eq!((code, ran), (verdict, narrowed(&[&bad])), "{command:?}");
            assert!(scratch.entry(command).is_none(), "{command:?}");
            assert!(scratch.record(command, &ancestor).is_none(), "{command:?}");
            assert_eq!(scratch.record(command, &failing_commit).unwrap(), record);
        }
    }
}

#[test]
fn retrace_ancestor_with_its_own_entry_runs_what_failed_and_keeps_its_entry() {
    let scratch = Scratch::new("ancestor-entry");
    let (ancestor, failing_commit, records) = failing_line_all(&scratch);
    scratch.checkout(&ancestor);
    for (command, record) in records {
        let (bad, _) = failing(command);
        let entry = scratch.entry(command).unwrap();
        // (5) The recorded case really runs on the last passing commit, as for a fault from
        // the machine, and the exit is its verdict there.
        for verdict in [0, 1] {
            let fails: &[&str] = if verdict == 1 { &[&bad] } else { &[] };
            let (code, ran) = scratch.run(command, fails);
            assert_eq!((code, ran), (verdict, narrowed(&[&bad])), "{command:?}");
            assert_eq!(scratch.entry(command).unwrap(), entry, "{command:?}");
            assert!(scratch.record(command, &ancestor).is_none(), "{command:?}");
            assert_eq!(scratch.record(command, &failing_commit).unwrap(), record);
        }
    }
}

#[test]
fn retrace_case_that_does_not_exist_at_the_ancestor_counts_as_passing() {
    // Each command's new item: a device case, a long-test binary's case, a CPU case.
    let added = [
        (
            MainCommand::GpuWorkspace,
            "a::it\tgpu_new\tdevice\tworkspace\tcrates/a/tests/it.rs\n",
            "case a::it gpu_new",
        ),
        (
            MainCommand::LongTests,
            "a::soak\tsinks\tdevice\tignored:workspace, long:a:soak:release\tcrates/a/tests/soak.rs\n",
            "long-case a soak sinks",
        ),
        (
            MainCommand::CheckAll,
            "a::it\tcpu_new\tcpu\tworkspace\tcrates/a/tests/it.rs\n",
            "test a::it cpu_new",
        ),
    ];
    let scratch = Scratch::new("absent");
    let ancestor = scratch.land();
    for (command, row, item) in added {
        let (bad, _) = failing(command);
        scratch.checkout(&ancestor);
        scratch.clear_records();
        scratch.write(".config/device-tests.tsv", &format!("{INVENTORY}{row}"));
        let failing_commit = scratch.commit("adds a case");
        assert_eq!(scratch.run(command, &[item, &bad]).0, 1);
        // (6) The added case is absent at the ancestor; the other recorded one still runs.
        scratch.checkout(&ancestor);
        let (code, ran) = scratch.run(command, &[item]);
        assert_eq!((code, ran), (0, narrowed(&[&bad])), "{command:?}");
        assert!(scratch.record(command, &failing_commit).is_some());
        // With only the added case recorded, nothing runs there at all.
        scratch.checkout(&failing_commit);
        scratch.clear_records();
        assert_eq!(scratch.run(command, &[item]).0, 1);
        scratch.checkout(&ancestor);
        let (code, ran) = scratch.run(command, &[item]);
        assert_eq!(
            (code, ran),
            (0, Ran::Narrowed(BTreeSet::new())),
            "{command:?}"
        );
        assert!(scratch.entry(command).is_none());
    }
    // A feature line or long-test binary the ancestor's list does not hold counts as passing too.
    scratch.checkout(&ancestor);
    scratch.clear_records();
    scratch.write(
        ".config/long-tests.txt",
        &format!("{LIST}a features=fast it\n"),
    );
    scratch.write(
        ".config/device-tests.tsv",
        &format!("{INVENTORY}a::it\tquick\tdevice\tfeature:a:fast\tcrates/a/tests/it.rs\n"),
    );
    scratch.commit("adds a line");
    let line = "feature a features=fast it";
    assert_eq!(scratch.run(MainCommand::LongTests, &[line]).0, 1);
    scratch.checkout(&ancestor);
    assert_eq!(
        scratch.run(MainCommand::LongTests, &[line]),
        (0, Ran::Narrowed(BTreeSet::new()))
    );
}

#[test]
fn retrace_commit_neither_failing_nor_its_ancestor_ignores_the_record() {
    let scratch = Scratch::new("off-line");
    let (ancestor, failing_commit, records) = failing_line_all(&scratch);
    // (7) A branch from the passing ancestor: the record narrows nothing there.
    scratch.checkout(&ancestor);
    scratch.git(&["checkout", "--quiet", "-b", "side"]);
    scratch.write("crates/a/src/lib.rs", "side");
    scratch.commit("side");
    for (command, _) in &records {
        let (code, ran) = scratch.run(*command, &[]);
        assert!(matches!(ran, Ran::Whole(_)), "{command:?}: {ran:?}");
        assert_eq!(code, 0);
    }
    // A descendant of the failing commit is judged from its pass record as from WP40.
    scratch.checkout(&failing_commit);
    scratch.git(&["checkout", "--quiet", "-b", "later"]);
    scratch.land();
    for (command, record) in &records {
        let (code, ran) = scratch.run(*command, &[]);
        assert!(matches!(ran, Ran::Whole(_)), "{command:?}: {ran:?}");
        assert_eq!(code, 0);
        // Its pass answers the failing commit's record.
        assert!(
            scratch.record(*command, &failing_commit).is_none(),
            "{record}"
        );
    }
}

#[test]
fn retrace_whole_runs_everything_whatever_is_recorded() {
    let scratch = Scratch::new("whole");
    let (ancestor, failing_commit, records) = failing_line_all(&scratch);
    let mut alls = Vec::new();
    for (command, record) in &records {
        let (bad, _) = failing(*command);
        // (8) On the failing commit: everything, and its verdict writes as a whole run does.
        let (code, ran) = scratch.run_with(*command, true, &[&bad], false);
        let Ran::Whole(all) = ran else {
            panic!("{command:?}: {ran:?}");
        };
        assert!(all.len() > 1 && all.contains(&bad), "{command:?}: {all:?}");
        assert_eq!(code, 1);
        assert_eq!(scratch.record(*command, &failing_commit).unwrap(), *record);
        alls.push((*command, all));
    }
    // On the ancestor with an entry, whose pass record alone would run nothing.
    scratch.checkout(&ancestor);
    for (command, all) in alls {
        let (code, ran) = scratch.run_with(command, true, &[], false);
        assert!(
            matches!(ran, Ran::Whole(ref ran) if *ran == all),
            "{command:?}"
        );
        assert_eq!(code, 0);
    }
}

#[test]
fn retrace_record_that_names_nothing_runs_whole_as_before() {
    let scratch = Scratch::new("unnamed");
    let ancestor = scratch.land();
    for command in COMMANDS {
        assert_eq!(scratch.run(command, &[]).0, 0);
    }
    let failing_commit = scratch.land();
    for command in COMMANDS {
        // A failure before any verdict, such as a build error, names no item.
        assert!(recorded(&scratch.root, command, false, |_, _| Err("build".into())).is_err());
        let record = scratch.record(command, &failing_commit).unwrap();
        assert!(!record.contains("failed"), "{record}");
        assert_eq!(
            super::plan(&scratch.root, command.name(), false),
            Plan::Decide
        );
    }
    scratch.checkout(&ancestor);
    for command in COMMANDS {
        let (code, ran) = scratch.run(command, &[]);
        assert!(matches!(ran, Ran::Whole(_)), "{command:?}: {ran:?}");
        assert_eq!(code, 0);
    }
}

#[test]
fn retrace_check_all_names_failed_cases_and_falls_back_to_the_whole_step() {
    let inventory = Inventory::parse(INVENTORY).unwrap();
    let tests = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    let steps = |steps: &[Step]| -> Vec<String> {
        steps.iter().map(|step| step.name().to_owned()).collect()
    };
    // CPU cases name the tests step's failure.
    assert_eq!(
        check_found(
            &steps(&[Step::WorkspaceTests, Step::Format]),
            &tests(&["a::it cpu_one"]),
            &inventory
        ),
        Some(BTreeSet::from([
            step_item(Step::Format),
            test_item("a::it cpu_one")
        ]))
    );
    // A case that is no CPU case of the partition, or none named, takes the whole step.
    for named in [tests(&["a::it feature_only"]), BTreeSet::new()] {
        assert_eq!(
            check_found(&steps(&[Step::WorkspaceTests]), &named, &inventory),
            Some(BTreeSet::from([step_item(Step::WorkspaceTests)]))
        );
    }
    // A failure outside the steps, such as the selection, names nothing.
    assert_eq!(
        check_found(&["selection".to_owned()], &BTreeSet::new(), &inventory),
        None
    );
    // A narrowed run of a recorded case takes the tests step with only that case.
    let only = CheckOnly::new(
        &BTreeSet::from([test_item("a::it cpu_two"), step_item(Step::ClippyWasm)]),
        &inventory,
    );
    assert!(only.runs(Step::WorkspaceTests) && only.runs(Step::ClippyWasm));
    assert!(!only.runs(Step::Format) && !only.runs(Step::DocTests));
    assert_eq!(
        only.tests.as_deref().map(|cases| cases[0].full_name()),
        Some("a::it cpu_two".to_owned())
    );
}

#[test]
fn retrace_long_tests_runs_each_recorded_device_case_alone_and_cpu_cases_together() {
    let scratch = Scratch::new("long-holds");
    let inventory = Inventory::read(&scratch.root).unwrap();
    let list = crate::main_tier_list(LIST).unwrap();
    let only = LongOnly::new(&BTreeSet::from([
        "long-case a soak settles".to_owned(),
        "long-case a soak flies".to_owned(),
    ]));
    let (narrowed, absent) = only.list(&list, &inventory);
    assert!(absent.is_empty(), "{absent:?}");
    assert_eq!(narrowed.long.len(), 1);
    assert!(narrowed.features.is_empty());
    let holds = only.holds(
        &narrowed.long[0],
        long_build::long_holds(&narrowed.long[0], &inventory),
    );
    let cases: Vec<Option<Vec<String>>> = holds.into_iter().map(|hold| hold.cases).collect();
    assert_eq!(
        cases,
        [
            Some(vec!["settles".to_owned()]),
            Some(vec!["flies".to_owned()])
        ]
    );
}
