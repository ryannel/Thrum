//! What a main-branch command judges (GATE-TIME WP40): `./dev gpu-tests --workspace`,
//! `./dev long-tests` and `./dev check-all` take what differs from their nearest passing ancestor
//! ([`pass_record::since_pass`]) and put it through the selection's rules.
//!
//! - `gpu-tests --workspace` and `long-tests` end at once, building nothing, when the change
//!   reaches no package, no shared input, none of the device-case lists they read, and no declared
//!   input of a package they run a case of. Otherwise they run everything.
//! - `check-all` runs what `./dev check` runs for the change, plus the controls of a guard whose
//!   inputs it touches, and no Rust test, when the change reaches no package, no shared input and
//!   none of those lists. Otherwise it runs every test and every step.
//!
//! No main-branch check selects by package: a selection there would need a second whole run to
//! cover what it missed. Each command writes its pass entry and its failure record through
//! [`pass_record::Recording::start_main`].

use std::{collections::BTreeSet, error::Error, io::Write as _, path::Path};

use crate::{
    check_schedule::Step,
    device_tests::{Inventory, proof::GPU_CONFIG_INPUTS},
    pass_record::{self, Judged, Recording},
    retrace::{self, Found, Plan},
    selection::{
        self, CheckSelection, Graph, Rule, Selection, declared_edges, matches, steps::Part,
        suites::Dependencies,
    },
};

/// The three main-branch commands, by the name their pass entries and failure records use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MainCommand {
    GpuWorkspace,
    LongTests,
    CheckAll,
}

impl MainCommand {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::GpuWorkspace => "gpu-tests-workspace",
            Self::LongTests => "long-tests",
            Self::CheckAll => "check-all",
        }
    }

    pub(crate) fn shown(self) -> &'static str {
        match self {
            Self::GpuWorkspace => "gpu-tests --workspace",
            Self::LongTests => "long-tests",
            Self::CheckAll => "check-all",
        }
    }
}

/// What a main-branch command does with what it judges.
pub(crate) enum Decision {
    /// Nothing new to judge: exit 0 at once, with this line naming the ancestor.
    Nothing(String),
    /// `check-all` only: the steps `./dev check` runs for this selection, the touched guards'
    /// controls, and no Rust test.
    Narrowed(Box<CheckSelection>),
    /// Everything the command runs, and why.
    Everything(String),
}

/// Runs `body`, a main-branch `command`, under its pass entry and failure record. `whole` is the
/// `--whole` flag. The body is given what this run takes ([`Plan`]): a run that a failure record
/// narrows (GATE-TIME WP42) says so first. Exit 0 on a clean committed tree writes the entry, exit
/// 75 writes nothing, and any other exit or an error leaves the failure record at the commit
/// checked out when it started, with what the body `found` failed; a narrowed run writes only as
/// [`retrace`] says.
pub(crate) fn recorded(
    dir: &Path,
    command: MainCommand,
    whole: bool,
    body: impl FnOnce(&Plan, &mut Found) -> Result<u8, Box<dyn Error>>,
) -> Result<u8, Box<dyn Error>> {
    let plan = retrace::plan(dir, command.name(), whole);
    if let Plan::Retrace(narrowed) = &plan {
        drop(writeln!(std::io::stdout().lock(), "{}", narrowed.line));
    }
    let recording = Recording::start_main(dir, command.name());
    let mut found = Found::default();
    let result = body(&plan, &mut found);
    retrace::finish(
        dir,
        command.name(),
        &plan,
        recording,
        *result.as_ref().unwrap_or(&1),
        &found,
    );
    result
}

/// The decision of a run given `--whole`: everything, whatever either record holds.
pub(crate) fn whole_decision(command: MainCommand) -> Decision {
    Decision::Everything(format!(
        "`./dev {} {}` was given, which takes nothing from the pass record or the failure record",
        command.shown(),
        retrace::WHOLE
    ))
}

/// What `command` judges on the checkout at `dir`.
pub(crate) fn judged(dir: &Path, command: MainCommand) -> Judged {
    pass_record::since_pass(dir, command.name())
}

/// The line a command that ends at once prints.
fn nothing_line(command: MainCommand, judged: &Judged, why: &str) -> String {
    match judged {
        Judged::Passed(entry) => format!(
            "nothing new to judge: `./dev {}` passed on {}, whose tree this checkout has (pass entry {}); exit 0, nothing built",
            command.shown(),
            entry.commit,
            entry.path.display()
        ),
        Judged::Change {
            from,
            whence,
            paths,
        } => format!(
            "nothing new to judge: the {} that {whence} {why}; `./dev {}` passed on that ancestor {from}, so it exits 0 and builds nothing",
            if paths.len() == 1 {
                "1 path".to_owned()
            } else {
                format!("{} paths", paths.len())
            },
            command.shown()
        ),
        Judged::Whole(_) => unreachable!("a whole run is never nothing to judge"),
    }
}

/// The packages whose device cases `./dev gpu-tests --workspace` runs.
pub(crate) fn device_case_packages(inventory: &Inventory) -> BTreeSet<String> {
    inventory
        .workspace_cases(true, None)
        .iter()
        .chain(&inventory.draw_probe_cases(true, None))
        .chain(inventory.ignored_device_cases())
        .map(|case| case.package().to_owned())
        .collect()
}

/// Why `paths` reach something a device command runs, or `None`: a shared input, a path with no
/// rule, a package's files, a device-case list, or a declared input of a package in
/// `case_packages`.
pub(crate) fn device_reach(
    graph: &Graph,
    paths: &[String],
    case_packages: &BTreeSet<String>,
) -> Option<String> {
    for path in paths {
        match selection::rule(graph, path) {
            Rule::Whole(why) => return Some(why),
            Rule::Package(name) => return Some(format!("{path} is in package {name}")),
            Rule::NoTest(_) => {}
        }
        if let Some(list) = GPU_CONFIG_INPUTS.iter().find(|list| matches(path, list)) {
            return Some(format!("{path} is {list}, which the command reads"));
        }
        if let Some(edge) = declared_edges()
            .find(|edge| matches(path, edge.path) && case_packages.contains(edge.package))
        {
            return Some(format!(
                "{path} is a declared input of {}, whose cases the command runs: {}",
                edge.package, edge.reader
            ));
        }
    }
    None
}

/// What `./dev gpu-tests --workspace` or `./dev long-tests` does with `judged`.
pub(crate) fn device_decision(
    command: MainCommand,
    judged: &Judged,
    graph: impl FnOnce() -> Result<Graph, String>,
    case_packages: impl FnOnce() -> Result<BTreeSet<String>, String>,
) -> Decision {
    match judged {
        Judged::Passed(_) => Decision::Nothing(nothing_line(command, judged, "")),
        Judged::Whole(why) => Decision::Everything(why.clone()),
        Judged::Change { paths, whence, .. } => {
            let reach = graph().and_then(|graph| {
                case_packages().map(|packages| device_reach(&graph, paths, &packages))
            });
            match reach {
                Ok(None) => Decision::Nothing(nothing_line(
                    command,
                    judged,
                    "reach no package, shared input, device-case list or declared input of a case it runs",
                )),
                Ok(Some(why)) => Decision::Everything(format!("the paths that {whence}: {why}")),
                Err(why) => {
                    Decision::Everything(format!("what the change reaches cannot be read: {why}"))
                }
            }
        }
    }
}

/// Why the selection reaches Rust, or `None` when it selects no package and compiles nothing.
fn reaches_rust(chosen: &CheckSelection) -> Option<String> {
    match &chosen.rust {
        Selection::Whole(why) => return Some(why.clone()),
        Selection::Packages(packages) => {
            if let Some((name, why)) = packages.iter().next() {
                return Some(format!("it selects package {name}, which {why}"));
            }
        }
    }
    match &chosen.direct {
        None => return Some("it reaches an unknown input".to_owned()),
        Some(names) if !names.is_empty() => {
            return Some(format!(
                "it reaches the packages {}",
                names.iter().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        Some(_) => {}
    }
    chosen
        .steps
        .runs(Part::Compile)
        .then(|| "it compiles Rust".to_owned())
}

/// What `./dev check-all` does with `judged`, where `closures` gives what the scripts reach.
pub(crate) fn check_all_decision(
    dir: &Path,
    judged: &Judged,
    graph: impl FnOnce() -> Result<Graph, String>,
    closures: impl FnOnce(&[String]) -> Result<Dependencies, String>,
) -> Decision {
    let command = MainCommand::CheckAll;
    let (paths, whence) = match judged {
        Judged::Passed(_) => return Decision::Nothing(nothing_line(command, judged, "")),
        Judged::Whole(why) => return Decision::Everything(why.clone()),
        Judged::Change { paths, whence, .. } => (paths, whence),
    };
    let graph = match graph() {
        Ok(graph) => graph,
        Err(why) => {
            return Decision::Everything(format!("the dependency graph cannot be read: {why}"));
        }
    };
    if let Some(path) = paths
        .iter()
        .find(|path| GPU_CONFIG_INPUTS.iter().any(|list| matches(path, list)))
    {
        return Decision::Everything(format!(
            "the paths that {whence} include {path}, a test list `./dev check-all` reads"
        ));
    }
    let chosen = CheckSelection::with_graph(dir, &graph, paths, whence, || closures(paths));
    match reaches_rust(&chosen) {
        Some(why) => Decision::Everything(format!("the paths that {whence}: {why}")),
        None => Decision::Narrowed(Box::new(chosen)),
    }
}

/// Whether a narrowed `./dev check-all` runs `step`: what `./dev check` runs for the change, and
/// a guard step whose controls the change selects. The external game rules suite, which only the
/// whole run adds, does not run, and nor do the doc tests: a narrowed run reaches no package, and
/// `./dev check` runs doc tests only for the packages it tests (GATE-TIME WP51).
pub(crate) fn narrowed_runs(steps: &selection::steps::Selection, step: Step) -> bool {
    !matches!(step, Step::GameRulesSuite | Step::DocTests) && steps.runs_step_for(step, true)
}

#[cfg(test)]
mod tests;
