//! Share the configured Cargo budget between the release builds of the long-test binaries and
//! discovery of the debug feature builds. No test executes in this phase: from GATE-TIME WP41
//! every build step ends before `./dev long-tests` asks for its first GPU slot.
//! Join discovery before starting any feature test or reading its JUnit report.
use std::{error::Error, io::Write, process::Command, thread};

use crate::{
    FeatureTests, LongTestBinary, MainTierList, TaskResult,
    device_tests::{EXIT_UNJUDGED, Inventory, TestCase},
    gpu_slot::{Held, Need, Slot, Watch, long_variant},
    harness,
    load_verdict::{Stopped, Verdict},
    main_tier_cargo,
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
    /// The ignored tests of one long-test binary: a failure's text, or `None`.
    fn binary(
        &mut self,
        entry: &LongTestBinary,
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
    /// The verdict, after each stopped case runs once more alone.
    fn judge(
        &mut self,
        failed: &[String],
        stopped: Vec<Stopped>,
    ) -> Result<(Verdict, Vec<String>), Box<dyn Error>>;
}

/// What a run of `./dev long-tests` ends with: its verdict lines, its failures, and why it is
/// unjudged when a slot was not granted or was cut short.
pub(crate) struct LongRun {
    pub(crate) verdict: Verdict,
    pub(crate) lines: Vec<String>,
    pub(crate) failed: Vec<String>,
    pub(crate) unjudged: Vec<String>,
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

/// Builds everything, then runs each long-test binary and each feature line with a device case,
/// each under a GPU slot of its own when `slot` takes one, released before the next. A request
/// not granted ends the device work; a binary the inventory shows needs no device takes no slot.
pub(crate) fn run_lines(
    list: &MainTierList,
    inventory: &Inventory,
    slot: &mut Slot,
    steps: &mut impl LongSteps,
) -> Result<LongRun, Box<dyn Error>> {
    let mut failed = Vec::new();
    steps.build(list, inventory, &mut failed)?;
    writeln!(
        std::io::stdout().lock(),
        "gpu slot: every build step ended at {}",
        crate::gpu_slot::stamp()
    )?;
    let mut unjudged = Vec::new();
    let mut granted = true;
    for entry in &list.long {
        let label = format!("{} {}", entry.package, entry.binary);
        if failed.contains(&format!("{label} (build)")) {
            continue;
        }
        let need = Need::of_variant(
            inventory,
            &long_variant(&entry.package, &entry.binary, entry.release),
        );
        let what = format!("long-test binary {label}");
        match slot.hold(&what, need, |watch| steps.binary(entry, watch))? {
            Held::Ran(result) => failed.extend(result?),
            Held::Cut(result, why) => {
                failed.extend(result?);
                unjudged.push(why);
            }
            Held::NotGranted(why) => {
                unjudged.push(why);
                granted = false;
                break;
            }
        }
    }
    let mut stopped = Vec::new();
    for (index, entry) in list.features.iter().enumerate() {
        if !granted {
            break;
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
            Err(error) => failed.push(format!("{what} ({error})")),
        }
    }
    let (verdict, lines) = if stopped.is_empty() || !granted {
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
                judged?
            }
            Held::NotGranted(why) => {
                unjudged.push(why);
                steps.judge(&failed, Vec::new())?
            }
        }
    };
    Ok(LongRun {
        verdict,
        lines,
        failed,
        unjudged,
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
