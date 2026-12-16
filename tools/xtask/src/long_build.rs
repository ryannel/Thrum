//! Share the configured Cargo budget between release soaks and discovery
//! of the debug feature builds. Only the ignored tests execute in this phase.
//! Join discovery before starting any feature test or reading its JUnit report.
use std::{io::Write, process::Command, thread};

use crate::{MainTierList, TaskResult, device_tests::Inventory, harness, main_tier_cargo};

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

fn ignored(list: &MainTierList, jobs: Option<usize>, failed: &mut Vec<String>) -> TaskResult {
    for entry in &list.long {
        let mut args = vec!["test", "--locked", "--offline"];
        if entry.release {
            args.push("--release");
        }
        args.extend([
            "-p",
            &entry.package,
            "--test",
            &entry.binary,
            "--",
            "--ignored",
        ]);
        if !cargo(jobs).args(args).status()?.success() {
            failed.push(format!("{} {}", entry.package, entry.binary));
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
