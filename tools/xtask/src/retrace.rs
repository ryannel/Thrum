//! Confirming and tracing a failure on main runs only what failed (GATE-TIME WP42).
//!
//! From WP40 a run of `./dev gpu-tests --workspace`, `./dev long-tests` or `./dev check-all` that
//! exits 1 leaves the failure record of its commit. From WP42 the record also holds what failed
//! there, as items of the command's own kind ([`Found`]), and whether the run ran everything else.
//! A later run of the command on the failing commit, or on any ancestor of it, runs only those
//! items and says so ([`Plan::Retrace`]), whatever the pass record holds:
//!
//! - On the failing commit, a pass completes the first run. The two together write the commit's
//!   pass entry, but only when the first run ran everything else; the record is then dropped. A
//!   failure exits 1 and leaves the record as it was.
//! - On an ancestor, the run exits by what it ran, writes no pass entry, changes none and leaves
//!   every failure record as it was. An item that does not exist there counts as passing.
//! - A record that holds no item (written before WP42, or by a run whose failure names no item,
//!   such as a build error) narrows nothing: the run takes WP40's whole run.
//! - A commit that is neither a failing commit nor an ancestor of one ignores every record.
//! - `--whole` runs everything, whatever either record holds.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write as _,
    path::Path,
};

use crate::{
    FeatureTests, LongTestBinary, MainTierList,
    check_schedule::Step,
    device_tests::{Inventory, TestCase},
    long_build::LongHold,
    pass_record::{self, Recording},
};

/// The flag that runs the whole command whatever is recorded.
pub(crate) const WHOLE: &str = "--whole";

/// What a run found failed, for its failure record: items of the command's own kind, and whether
/// the run ran everything else it runs. Unknown until the command reaches its verdict: a failure
/// with no item narrows no later run.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    items: Option<BTreeSet<String>>,
    /// The run ran everything the command runs, and every part but `items` to its verdict.
    pub(crate) whole: bool,
}

impl Found {
    /// Records the run's verdict: these items failed, and `whole` says whether all else ran.
    pub(crate) fn set(&mut self, items: BTreeSet<String>, whole: bool) {
        self.items = Some(items);
        self.whole = whole;
    }

    /// The items, when there is at least one: only then can the record narrow a later run.
    pub(crate) fn failed(&self) -> Option<&BTreeSet<String>> {
        self.items.as_ref().filter(|items| !items.is_empty())
    }

    /// What the record does to a later run on its commit or an ancestor, in words.
    pub(crate) fn narrows(&self) -> String {
        match self.failed() {
            Some(items) => format!(
                "runs only what failed here ({} item(s): {})",
                items.len(),
                items.iter().cloned().collect::<Vec<_>>().join("; ")
            ),
            None => "runs whole, as no failed case, binary, line or step was named".to_owned(),
        }
    }
}

/// What a run of a main-branch command takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Plan {
    /// `--whole`: everything the command runs, whatever either record holds.
    Whole,
    /// No record narrows this run: the command decides from its pass record as from WP40.
    Decide,
    /// Only what failed on a commit this checkout is, or is an ancestor of.
    Retrace(Retrace),
}

/// The items a narrowed run takes, and the records they came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Retrace {
    pub(crate) items: BTreeSet<String>,
    /// `Some(whole)` when this commit is a failing commit, with whether its first run ran
    /// everything else; `None` on an ancestor.
    pub(crate) own: Option<bool>,
    /// The line the run prints first.
    pub(crate) line: String,
}

/// One failure record as read: its commit, its items, and whether everything else ran.
struct Record {
    commit: String,
    path: std::path::PathBuf,
    items: Option<BTreeSet<String>>,
    whole: bool,
}

fn read_record(commit: String, path: std::path::PathBuf) -> Record {
    let value: Option<serde_json::Value> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let items = value
        .as_ref()
        .and_then(|value| value.get("failed")?.as_array().cloned())
        .and_then(|items| {
            items
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect::<Option<BTreeSet<String>>>()
        })
        .filter(|items| !items.is_empty());
    let whole = value
        .as_ref()
        .and_then(|value| value.get("whole")?.as_bool())
        .unwrap_or(false);
    Record {
        commit,
        path,
        items,
        whole,
    }
}

/// What a run of `command` takes on the checkout at `dir`; `whole` is the `--whole` flag.
pub(crate) fn plan(dir: &Path, command: &str, whole: bool) -> Plan {
    if whole {
        return Plan::Whole;
    }
    let failures = pass_record::failures(dir, command);
    if failures.is_empty() {
        return Plan::Decide;
    }
    let Some(head) = pass_record::head(dir) else {
        return Plan::Decide;
    };
    let records: Vec<Record> = failures
        .into_iter()
        .filter(|(failed, _)| pass_record::is_ancestor(dir, &head, failed) == Some(true))
        .map(|(failed, path)| read_record(failed, path))
        .collect();
    if records.is_empty() || records.iter().any(|record| record.items.is_none()) {
        // None in force, or one that names nothing: WP40's decision, which runs whole for it.
        return Plan::Decide;
    }
    let items: BTreeSet<String> = records
        .iter()
        .flat_map(|record| record.items.iter().flatten().cloned())
        .collect();
    let own = records
        .iter()
        .find(|record| record.commit == head)
        .map(|record| record.whole);
    let shown = pass_record::shown(command);
    let failed = records
        .iter()
        .map(|record| {
            format!(
                "{} (failure record {})",
                pass_record::short(&record.commit),
                record.path.display()
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let whose = if own.is_some() {
        "this commit"
    } else {
        "a descendant of this commit"
    };
    let line = format!(
        "retrace: `./dev {shown}` failed on {whose} ({failed}); this run takes only what failed \
         there, {} item(s): {}. It is not the whole command: `./dev {shown} {WHOLE}` runs everything",
        items.len(),
        items.iter().cloned().collect::<Vec<_>>().join("; ")
    );
    Plan::Retrace(Retrace { items, own, line })
}

fn say(line: &str) {
    drop(writeln!(std::io::stdout().lock(), "{line}"));
}

/// Ends a run of `command` that took `plan` and exited `code`: a whole or decided run writes its
/// pass entry or failure record as from WP40, with what `found` says failed; a narrowed run writes
/// only as the module notes say.
pub(crate) fn finish(
    dir: &Path,
    command: &str,
    plan: &Plan,
    recording: Recording,
    code: u8,
    found: &Found,
) {
    let Plan::Retrace(retrace) = plan else {
        recording.finish_main(dir, code, found);
        return;
    };
    let shown = pass_record::shown(command);
    match (code, retrace.own) {
        (0, Some(true)) => {
            say(&format!(
                "retrace: what failed passes now, and the first run on this commit ran everything \
                 else, so together they pass `./dev {shown}`"
            ));
            recording.finish_main(dir, 0, found);
        }
        (0, Some(false)) => {
            if let Some(head) = pass_record::head(dir) {
                pass_record::clear_failures(dir, command, &head);
            }
            say(
                "retrace: what failed passes now, but the first run on this commit did not run \
                 everything else, so no pass entry is written; its failure record is dropped",
            );
        }
        (0, None) => say(&format!(
            "retrace: what failed on the descendant passes on this ancestor; a narrowed run \
             writes no pass entry for `./dev {shown}` and changes none, and the failure record \
             stays"
        )),
        (crate::device_tests::EXIT_UNJUDGED, _) => {}
        _ => say(
            "retrace: what failed fails here too; the failure record is unchanged and no pass \
             entry is written or changed",
        ),
    }
}

/// The items of `items` that start with `kind` and a space, without it.
fn of_kind<'a>(items: &'a BTreeSet<String>, kind: &'a str) -> impl Iterator<Item = &'a str> {
    items
        .iter()
        .filter_map(move |item| item.strip_prefix(kind)?.strip_prefix(' '))
}

/// Prints each recorded item that does not exist at this commit, which counts as passing.
pub(crate) fn say_absent(absent: &[String]) {
    for item in absent {
        say(&format!(
            "retrace: {item} does not exist at this commit, so it counts as passing here"
        ));
    }
}

// ----- `./dev gpu-tests --workspace` -----

/// The item of a device case of `./dev gpu-tests --workspace`.
pub(crate) fn gpu_item(case: &TestCase) -> String {
    format!("case {}", case.full_name())
}

/// The recorded device cases that exist at this commit, by full name, and the items that do not.
pub(crate) fn gpu_cases(
    inventory: &Inventory,
    items: &BTreeSet<String>,
) -> (Vec<String>, Vec<String>) {
    let known: BTreeSet<String> = inventory
        .workspace_cases(true, None)
        .iter()
        .chain(&inventory.draw_probe_cases(true, None))
        .map(TestCase::full_name)
        .collect();
    let mut run = Vec::new();
    let mut absent = Vec::new();
    for item in items {
        match item.strip_prefix("case ") {
            Some(name) if known.contains(name) => run.push(name.to_owned()),
            _ => absent.push(item.clone()),
        }
    }
    (run, absent)
}

// ----- `./dev long-tests` -----

/// The item of a whole long-test binary.
pub(crate) fn long_item(entry: &LongTestBinary) -> String {
    format!("long {} {}", entry.package, entry.binary)
}

/// The item of one case of a long-test binary.
pub(crate) fn long_case_item(entry: &LongTestBinary, case: &str) -> String {
    format!("long-case {} {} {case}", entry.package, entry.binary)
}

/// The item of a feature line: its line in `.config/long-tests.txt`.
pub(crate) fn feature_item(entry: &FeatureTests) -> String {
    let mut line = format!(
        "feature {} features={}",
        entry.package,
        entry.features.join(",")
    );
    for binary in &entry.binaries {
        line.push(' ');
        line.push_str(binary);
    }
    line
}

/// The items of one hold of a long-test binary: the binary when it ran whole, else its cases.
pub(crate) fn hold_items(entry: &LongTestBinary, cases: Option<&[String]>) -> Vec<String> {
    match cases {
        None => vec![long_item(entry)],
        Some(cases) => cases
            .iter()
            .map(|case| long_case_item(entry, case))
            .collect(),
    }
}

/// What a narrowed `./dev long-tests` takes of the list.
#[derive(Debug, Default)]
pub(crate) struct LongOnly {
    items: BTreeSet<String>,
}

impl LongOnly {
    pub(crate) fn new(items: &BTreeSet<String>) -> Self {
        Self {
            items: items.clone(),
        }
    }

    /// Whether `entry` runs whole: its binary item is recorded.
    fn whole_binary(&self, entry: &LongTestBinary) -> bool {
        self.items.contains(&long_item(entry))
    }

    /// The recorded cases of `entry`.
    fn cases(&self, entry: &LongTestBinary) -> BTreeSet<String> {
        let prefix = format!("{} {} ", entry.package, entry.binary);
        of_kind(&self.items, "long-case")
            .filter_map(|rest| rest.strip_prefix(&prefix).map(str::to_owned))
            .collect()
    }

    /// Whether `entry`'s line is recorded.
    pub(crate) fn feature(&self, entry: &FeatureTests) -> bool {
        self.items.contains(&feature_item(entry))
    }

    /// The holds of `entry` a narrowed run takes: every hold of a recorded binary; of a binary
    /// with recorded cases, each hold cut to those cases, dropping a hold left empty. A binary
    /// that runs whole here, as one hold, runs whole for any recorded case of it.
    pub(crate) fn holds(&self, entry: &LongTestBinary, holds: Vec<LongHold>) -> Vec<LongHold> {
        if self.whole_binary(entry) {
            return holds;
        }
        let recorded = self.cases(entry);
        holds
            .into_iter()
            .filter_map(|mut hold| match &mut hold.cases {
                None => Some(hold),
                Some(cases) => {
                    cases.retain(|case| recorded.contains(case));
                    (!cases.is_empty()).then_some(hold)
                }
            })
            .collect()
    }

    /// The part of `list` this run takes, and each recorded item that does not exist at this
    /// commit: a binary or line not on the list, or a case `inventory` does not give its binary.
    /// A binary left with no recorded case here is not taken, so it is not built.
    pub(crate) fn list(
        &self,
        list: &MainTierList,
        inventory: &Inventory,
    ) -> (MainTierList, Vec<String>) {
        let features: Vec<FeatureTests> = list
            .features
            .iter()
            .filter(|entry| self.feature(entry))
            .cloned()
            .collect();
        let mut present: BTreeSet<String> = features.iter().map(feature_item).collect();
        let mut long = Vec::new();
        for entry in &list.long {
            if self.whole_binary(entry) {
                present.insert(long_item(entry));
                long.push(entry.clone());
                continue;
            }
            let holds = crate::long_build::long_holds(entry, inventory);
            // A binary that runs as one hold here runs whole for any recorded case of it.
            let split = holds.iter().all(|hold| hold.cases.is_some());
            let known: Vec<String> = self
                .cases(entry)
                .into_iter()
                .filter(|case| {
                    !split
                        || holds
                            .iter()
                            .any(|hold| hold.cases.iter().flatten().any(|name| name == case))
                })
                .collect();
            if !known.is_empty() {
                present.extend(known.iter().map(|case| long_case_item(entry, case)));
                long.push(entry.clone());
            }
        }
        let absent = self
            .items
            .iter()
            .filter(|item| !present.contains(*item))
            .cloned()
            .collect();
        let narrowed = MainTierList {
            long,
            features,
            not_run: Vec::new(),
        };
        (narrowed, absent)
    }
}

// ----- `./dev check-all` -----

/// Every step of `./dev check`, for naming a recorded step.
pub(crate) const STEPS: [Step; 16] = [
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

/// The item of a step of `./dev check-all`.
pub(crate) fn step_item(step: Step) -> String {
    format!("step {}", step.name())
}

/// The item of one case of the workspace tests step.
pub(crate) fn test_item(name: &str) -> String {
    format!("test {name}")
}

/// What a narrowed `./dev check-all` takes: the recorded steps that exist here, and for the
/// workspace tests step, only the recorded cases, unless the whole step was recorded.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct CheckOnly {
    pub(crate) steps: BTreeSet<String>,
    /// The workspace tests step's recorded cases, or `None` when the step runs whole.
    pub(crate) tests: Option<Vec<TestCase>>,
    pub(crate) absent: Vec<String>,
}

impl CheckOnly {
    /// The steps and cases of `items` that exist at this commit, by `inventory`'s CPU cases.
    pub(crate) fn new(items: &BTreeSet<String>, inventory: &Inventory) -> Self {
        let mut only = Self::default();
        let names: BTreeMap<&str, Step> = STEPS.iter().map(|step| (step.name(), *step)).collect();
        for name in of_kind(items, "step") {
            match names.get(name) {
                Some(step) => {
                    only.steps.insert(step.name().to_owned());
                }
                None => only.absent.push(format!("step {name}")),
            }
        }
        let cpu: BTreeMap<String, TestCase> = inventory
            .workspace_cases(false, None)
            .into_iter()
            .map(|case| (case.full_name(), case))
            .collect();
        let mut tests = Vec::new();
        for name in of_kind(items, "test") {
            match cpu.get(name) {
                Some(case) => tests.push(case.clone()),
                None => only.absent.push(test_item(name)),
            }
        }
        let whole_tests = only.steps.contains(Step::WorkspaceTests.name());
        if !whole_tests && !tests.is_empty() {
            only.steps.insert(Step::WorkspaceTests.name().to_owned());
            only.tests = Some(tests);
        }
        for item in items {
            if !item.starts_with("step ") && !item.starts_with("test ") {
                only.absent.push(item.clone());
            }
        }
        only
    }

    /// Whether the narrowed run takes `step`.
    pub(crate) fn runs(&self, step: Step) -> bool {
        self.steps.contains(step.name())
    }
}

/// What a whole `./dev check-all` found failed: each failed step, except that the workspace tests
/// step is named by its failed cases when each is a CPU case of `inventory`. `None` when a failed
/// step has no name here or the step failed with no case named.
pub(crate) fn check_found(
    failed_steps: &[String],
    failed_tests: &BTreeSet<String>,
    inventory: &Inventory,
) -> Option<BTreeSet<String>> {
    let names: BTreeMap<&str, Step> = STEPS.iter().map(|step| (step.name(), *step)).collect();
    let cpu: BTreeSet<String> = inventory
        .workspace_cases(false, None)
        .iter()
        .map(TestCase::full_name)
        .collect();
    let by_case = !failed_tests.is_empty() && failed_tests.iter().all(|name| cpu.contains(name));
    let mut items = BTreeSet::new();
    for name in failed_steps {
        let step = names.get(name.as_str())?;
        if *step == Step::WorkspaceTests && by_case {
            continue;
        }
        items.insert(step_item(*step));
    }
    if !items.contains(&step_item(Step::WorkspaceTests)) {
        if by_case {
            items.extend(failed_tests.iter().map(|name| test_item(name)));
        } else if !failed_tests.is_empty() {
            items.insert(step_item(Step::WorkspaceTests));
        }
    }
    Some(items)
}

#[cfg(test)]
mod tests;
