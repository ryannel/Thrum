//! Share the configured Cargo budget between the release builds of the long-test binaries and
//! discovery of the debug feature builds. No test executes in this phase: from GATE-TIME WP41
//! every build step ends before `./dev long-tests` asks for its first GPU slot.
//! Join discovery before starting any feature test or reading its JUnit report.
use std::{collections::BTreeSet, error::Error, io::Write, process::Command, thread};

use crate::{
    FeatureTests, LongTestBinary, MainTierList, TaskResult,
    device_tests::{EXIT_UNJUDGED, Inventory, TestCase},
    gpu_slot::{Held, Need, Slot, Watch, long_variant},
    harness,
    load_verdict::{Stopped, Verdict},
    main_tier_cargo,
    retrace::{self, LongOnly},
};

/// Keep independent build directories and respect the caller's total.
fn split(list: &MainTierList, budget: Option<&str>) -> Option<(usize, usize)> {
    let jobs = budget?.parse::<usize>().ok()?;
    if jobs < 2 || list.long.is_empty() || list.long.iter().any(|entry| !entry.release) {
        return None;
    }
    let discovery = (jobs / 2).min(3);
    Some((jobs - discovery, discovery))
}

fn cargo(jobs: Option<usize>) -> Command {
    let mut command = main_tier_cargo();
    if let Some(n) = jobs {
        command.env("CARGO_BUILD_JOBS", n.to_string());
    }
    command
}

/// `cargo test` for a long-test binary: built with `--no-run` here, then run with `-- --ignored`
/// under its GPU slot, when Cargo finds the build fresh.
pub(crate) fn long_test_args(entry: &LongTestBinary) -> Vec<&str> {
    let mut args = vec!["test", "--locked", "--offline"];
    if entry.release {
        args.push("--release");
    }
    args.extend(["-p", &entry.package, "--test", &entry.binary]);
    args
}

fn ignored(list: &MainTierList, jobs: Option<usize>, failed: &mut Vec<String>) -> TaskResult {
    for entry in &list.long {
        let mut args = long_test_args(entry);
        args.push("--no-run");
        if !cargo(jobs).args(args).status()?.success() {
            failed.push(format!("{} {} (build)", entry.package, entry.binary));
        }
    }
    Ok(())
}

fn discover(list: &MainTierList, inventory: &Inventory, jobs: Option<usize>) -> Vec<String> {
    let mut failed = Vec::new();
    for entry in &list.features {
        if entry.device_cases(inventory).is_empty() {
            continue;
        }
        let targets = entry.targets();
        let args: Vec<_> = targets.iter().map(String::as_str).collect();
        let variant = entry.variant();
        if let Err(error) = harness::verify_using(cargo(jobs), inventory, &variant, &args, None) {
            // Continue to collect the other proofs. A successful execution
            // cannot erase a failed inventory comparison.
            failed.push(format!("{variant} discovery: {error}"));
        }
    }
    failed
}

pub(super) fn prepare(
    list: &MainTierList,
    inventory: &Inventory,
    failed: &mut Vec<String>,
) -> TaskResult {
    let budget = std::env::var("CARGO_BUILD_JOBS").ok();
    if let Some((release, debug)) = split(list, budget.as_deref()) {
        writeln!(
            std::io::stdout().lock(),
            "long-tests: {release} release build jobs alongside {debug} feature discovery jobs"
        )?;
        thread::scope(|scope| -> TaskResult {
            let listings = scope.spawn(|| discover(list, inventory, Some(debug)));
            ignored(list, Some(release), failed)?;
            failed.extend(listings.join().map_err(|_| "feature discovery panicked")?);
            Ok(())
        })
    } else {
        ignored(list, None, failed)?;
        failed.extend(discover(list, inventory, None));
        Ok(())
    }
}

/// The steps of `./dev long-tests` after its decision, so the order of builds and GPU slots is
/// one function, [`run_lines`], whatever runs each step.
pub(crate) trait LongSteps {
    /// Every build: the long-test binaries and the feature lines' discovery.
    fn build(
        &mut self,
        list: &MainTierList,
        inventory: &Inventory,
        failed: &mut Vec<String>,
    ) -> TaskResult;
    /// The ignored tests of one long-test binary, all of them or only `cases` (exact names): a
    /// failure's text, or `None`.
    fn binary(
        &mut self,
        entry: &LongTestBinary,
        cases: Option<&[String]>,
        watch: &Watch<'_>,
    ) -> Result<Option<String>, Box<dyn Error>>;
    /// One feature line's device cases: the cases its limit stopped, or its failure.
    fn feature(
        &mut self,
        index: usize,
        entry: &FeatureTests,
        cases: &[TestCase],
        watch: &Watch<'_>,
    ) -> Result<Vec<Stopped>, String>;
    /// The verdict, after each stopped case runs once more alone, with its lines and the runs
    /// (feature lines, by index) of each stopped case that did not pass alone.
    fn judge(&mut self, failed: &[String], stopped: Vec<Stopped>)
    -> Result<Judged, Box<dyn Error>>;
}

/// [`LongSteps::judge`]'s verdict, its lines, and the runs of the stopped cases that did not pass.
pub(crate) type Judged = (Verdict, Vec<String>, Vec<usize>);

/// What a run of `./dev long-tests` ends with: its verdict lines, its failures, and why it is
/// unjudged when a slot was not granted or was cut short.
pub(crate) struct LongRun {
    pub(crate) verdict: Verdict,
    pub(crate) lines: Vec<String>,
    pub(crate) failed: Vec<String>,
    pub(crate) unjudged: Vec<String>,
    /// What failed or went unjudged, as failure-record items (GATE-TIME WP42), or `None` when a
    /// failure names no binary, case or line.
    pub(crate) items: Option<BTreeSet<String>>,
    /// Whether every binary and line was granted its slot and ran.
    pub(crate) whole: bool,
}

impl LongRun {
    /// The exit code, where failures are returned as an error by the caller.
    pub(crate) fn exit_code(&self) -> u8 {
        if self.unjudged.is_empty() || self.verdict == Verdict::Fail {
            self.verdict.exit_code()
        } else {
            EXIT_UNJUDGED
        }
    }
}

/// Copies a libtest run's output to standard output, line by line, and returns how many cases
/// its `test result:` lines say passed or failed.
pub(crate) fn relay_counts(output: impl std::io::Read) -> usize {
    use std::io::BufRead;
    let mut ran = 0;
    for line in std::io::BufReader::new(output).lines() {
        let Ok(line) = line else { break };
        drop(writeln!(std::io::stdout().lock(), "{line}"));
        ran += result_count(&line);
    }
    ran
}

/// The cases a libtest `test result:` line counts as passed or failed, or 0 for any other line.
pub(crate) fn result_count(line: &str) -> usize {
    let Some(rest) = line.trim().strip_prefix("test result: ") else {
        return 0;
    };
    rest.split(';')
        .filter_map(|part| {
            let mut words = part
                .split_whitespace()
                .skip_while(|word| word.ends_with('.'));
            let count = words.next()?.parse::<usize>().ok()?;
            matches!(words.next(), Some("passed" | "failed")).then_some(count)
        })
        .sum()
}

/// A long-test binary run's failure text, or `None` when it passed: it fails when the test
/// harness failed, or when it was run by named cases and its result lines count fewer (or more)
/// cases run than were named, so a case the inventory misnames cannot pass unrun.
pub(crate) fn binary_verdict(
    label: &str,
    succeeded: bool,
    cases: Option<&[String]>,
    ran: usize,
) -> Option<String> {
    if !succeeded {
        return Some(label.to_owned());
    }
    cases.and_then(|cases| {
        (ran != cases.len())
            .then(|| format!("{label} (ran {ran} of the {} named case(s))", cases.len()))
    })
}

/// One run of a long-test binary's ignored cases under one hold, or under none.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LongHold {
    pub(crate) need: Need,
    /// The exact cases to run, or `None` for every ignored case of the binary.
    pub(crate) cases: Option<Vec<String>>,
}

/// How `./dev long-tests` splits a long-test binary into holds (GATE-TIME WP41). A binary whose
/// `long:` inventory cases include a device case runs its CPU cases together with no slot, then
/// each device case alone under a slot of its own, so no hold is longer than one case: a binary's
/// cases run in parallel and together can outlast the lock's hold limit. A binary the inventory
/// shows has no device case runs whole with no slot; one it does not cover runs whole under one.
pub(crate) fn long_holds(entry: &LongTestBinary, inventory: &Inventory) -> Vec<LongHold> {
    let variant = long_variant(&entry.package, &entry.binary, entry.release);
    let need = Need::of_variant(inventory, &variant);
    if need != Need::Device {
        return vec![LongHold { need, cases: None }];
    }
    let (device, cpu): (Vec<_>, Vec<_>) = inventory
        .cases(&variant)
        .map(|(case, class)| (case.name.clone(), class.device))
        .partition(|(_, device)| *device);
    let mut holds = Vec::new();
    if !cpu.is_empty() {
        holds.push(LongHold {
            need: Need::NoDevice,
            cases: Some(cpu.into_iter().map(|(name, _)| name).collect()),
        });
    }
    holds.extend(device.into_iter().map(|(name, _)| LongHold {
        need: Need::Device,
        cases: Some(vec![name]),
    }));
    holds
}

/// Builds everything, then runs each long-test binary and each feature line with a device case,
/// each under a GPU slot of its own when `slot` takes one, released before the next: a long-test
/// binary's device cases one at a time ([`long_holds`]). A request not granted ends the device
/// work; a binary the inventory shows needs no device takes no slot.
pub(crate) fn run_lines(
    list: &MainTierList,
    inventory: &Inventory,
    slot: &mut Slot,
    only: Option<&LongOnly>,
    steps: &mut impl LongSteps,
) -> Result<LongRun, Box<dyn Error>> {
    let mut failed = Vec::new();
    steps.build(list, inventory, &mut failed)?;
    // GATE-TIME WP42: each failure as an item; one no item names leaves the items unknown.
    let mut items = BTreeSet::new();
    let mut named = true;
    for failure in &failed {
        if let Some(entry) = list
            .long
            .iter()
            .find(|entry| *failure == format!("{} {} (build)", entry.package, entry.binary))
        {
            items.insert(retrace::long_item(entry));
        } else if let Some(entry) = list
            .features
            .iter()
            .find(|entry| failure.starts_with(&format!("{} discovery:", entry.variant())))
        {
            items.insert(retrace::feature_item(entry));
        } else {
            named = false;
        }
    }
    writeln!(
        std::io::stdout().lock(),
        "gpu slot: every build step ended at {}",
        crate::gpu_slot::stamp()
    )?;
    let mut unjudged = Vec::new();
    let mut granted = true;
    'binaries: for entry in &list.long {
        let label = format!("{} {}", entry.package, entry.binary);
        if failed.contains(&format!("{label} (build)")) {
            continue;
        }
        let mut holds = long_holds(entry, inventory);
        if let Some(only) = only {
            holds = only.holds(entry, holds);
        }
        for part in holds {
            let what = match &part.cases {
                Some(cases) if part.need == Need::Device => {
                    format!("long-test binary {label}, case {}", cases.join(" "))
                }
                Some(cases) => format!("long-test binary {label}, {} CPU case(s)", cases.len()),
                None => format!("long-test binary {label}"),
            };
            let failing = retrace::hold_items(entry, part.cases.as_deref());
            match slot.hold(&what, part.need, |watch| {
                steps.binary(entry, part.cases.as_deref(), watch)
            })? {
                Held::Ran(result) => {
                    let result = result?;
                    if result.is_some() {
                        items.extend(failing);
                    }
                    failed.extend(result);
                }
                Held::Cut(result, why) => {
                    failed.extend(result?);
                    items.extend(failing);
                    unjudged.push(why);
                }
                Held::NotGranted(why) => {
                    unjudged.push(why);
                    granted = false;
                    break 'binaries;
                }
            }
        }
    }
    let mut stopped = Vec::new();
    for (index, entry) in list.features.iter().enumerate() {
        if !granted {
            break;
        }
        if only.is_some_and(|only| !only.feature(entry)) {
            continue;
        }
        let cases = entry.device_cases(inventory);
        if cases.is_empty() {
            continue;
        }
        let what = format!(
            "feature line {} with {}",
            entry.package,
            entry.features.join(",")
        );
        let result = slot.hold(&what, Need::Device, |watch| {
            steps.feature(index, entry, &cases, watch)
        })?;
        let line = match result {
            Held::Ran(line) => line,
            Held::Cut(line, why) => {
                unjudged.push(why);
                items.insert(retrace::feature_item(entry));
                line
            }
            Held::NotGranted(why) => {
                unjudged.push(why);
                granted = false;
                continue;
            }
        };
        match line {
            Ok(line) => stopped.extend(line),
            Err(error) => {
                items.insert(retrace::feature_item(entry));
                failed.push(format!("{what} ({error})"));
            }
        }
    }
    let lines_stopped: Vec<usize> = stopped.iter().map(|case| case.run).collect();
    let not_retried = !stopped.is_empty() && !granted;
    let (verdict, lines, not_passed) = if stopped.is_empty() || !granted {
        if !stopped.is_empty() {
            unjudged.push(format!(
                "{} stopped feature-line case(s) not run again",
                stopped.len()
            ));
        }
        steps.judge(&failed, Vec::new())?
    } else {
        match slot.hold("the feature-line retries", Need::Device, |_| {
            steps.judge(&failed, stopped)
        })? {
            Held::Ran(judged) => judged?,
            Held::Cut(judged, why) => {
                unjudged.push(why);
                let (verdict, lines, _) = judged?;
                (verdict, lines, lines_stopped.clone())
            }
            Held::NotGranted(why) => {
                unjudged.push(why);
                let (verdict, lines, _) = steps.judge(&failed, Vec::new())?;
                (verdict, lines, lines_stopped.clone())
            }
        }
    };
    let retried = if not_retried {
        &lines_stopped
    } else {
        &not_passed
    };
    items.extend(
        retried
            .iter()
            .filter_map(|run| list.features.get(*run))
            .map(retrace::feature_item),
    );
    Ok(LongRun {
        verdict,
        lines,
        failed,
        unjudged,
        items: named.then_some(items),
        whole: granted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_release_soaks_overlap_discovery_within_the_cargo_budget() {
        let list = crate::main_tier_list("game it release\ngame features=draw it\n").unwrap();
        assert_eq!(split(&list, Some("8")), Some((5, 3)));
        assert_eq!(split(&list, Some("2")), Some((1, 1)));
        for jobs in [None, Some("1"), Some("default"), Some("-1")] {
            assert_eq!(split(&list, jobs), None);
        }
        let mixed = crate::main_tier_list("game it release\nsky slow debug\n").unwrap();
        assert_eq!(split(&mixed, Some("8")), None);
        let empty = crate::main_tier_list("game features=draw it\n").unwrap();
        assert_eq!(split(&empty, Some("8")), None);
    }
}
