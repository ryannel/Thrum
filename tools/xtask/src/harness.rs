//! Hold each build's inventory to Nextest discovery, including ignored tests.
//! Merge builds list directly selected packages. The two hourly checks together
//! list the whole workspace. The CPU and long commands share feature discovery.
use std::{collections::BTreeSet, io::Write, path::Path, process::Stdio, time::Instant};

use crate::{
    CheckRecord, FeatureTests, TaskResult, cargo_command,
    device_tests::{Inventory, TestCase, nextest_filter_args},
    read_main_tier_list,
    touched_builds::Builds,
};

impl FeatureTests {
    pub(super) fn variant(&self) -> String {
        format!("feature:{}:{}", self.package, self.features.join(","))
    }

    pub(super) fn targets(&self) -> Vec<String> {
        self.targets_for(None)
    }

    fn targets_for(&self, only: Option<&BTreeSet<String>>) -> Vec<String> {
        let mut args = vec![
            "-p".into(),
            self.package.clone(),
            "--features".into(),
            self.features.join(","),
        ];
        if self.binaries.is_empty() {
            args.push("--tests".into());
        }
        for binary in &self.binaries {
            if let Some(only) = only {
                let id = if binary == "lib" {
                    self.package.clone()
                } else {
                    format!("{}::{binary}", self.package)
                };
                if !only.contains(&id) {
                    continue;
                }
            }
            if binary == "lib" {
                args.push("--lib".into());
            } else {
                args.extend(["--test".into(), binary.clone()]);
            }
        }
        args
    }

    pub(super) fn device_cases(&self, inventory: &Inventory) -> Vec<TestCase> {
        inventory.select_cases(&self.variant(), true, None)
    }

    /// When long-tests owns discovery and no CPU proof remains, avoid
    /// building the same configuration twice on the scheduled revision.
    fn list_on_cpu(&self, inventory: &Inventory, additional: &[TestCase]) -> bool {
        !additional.is_empty() || self.device_cases(inventory).is_empty()
    }

    /// The device run checks the full feature line, including CPU siblings
    /// and ignored flags. In the hourly job link just the named targets that
    /// add a CPU proof. Keep whole discovery if this is the only listing or
    /// the feature line uses Cargo's implicit set of targets.
    fn cpu_binaries(
        &self,
        inventory: &Inventory,
        additional: &[TestCase],
    ) -> Option<BTreeSet<String>> {
        (!self.binaries.is_empty() && !self.device_cases(inventory).is_empty())
            .then(|| additional.iter().map(|case| case.binary.clone()).collect())
    }

    fn cpu_cases(
        &self,
        inventory: &Inventory,
        scheduled: &mut BTreeSet<TestCase>,
    ) -> Vec<TestCase> {
        inventory
            .select_cases(&self.variant(), false, None)
            .into_iter()
            .filter(|case| scheduled.insert(case.clone()))
            .collect()
    }
}

/// The CPU cases of the feature lines `builds` selects, a process each under the check's limit
/// and retry. `./dev check-all` passes its whole workspace partition as `workspace`; a merge's
/// check (`merge`) runs only the cases the workspace build lacks and no SDK setup case, and a
/// line with no such case builds nothing (GATE-TIME WP51).
pub(super) fn run_features(
    record: &mut CheckRecord,
    store: &Path,
    inventory: &Inventory,
    builds: &Builds,
    workspace: &[TestCase],
    merge: bool,
) -> TaskResult {
    if merge {
        return run_merge_features(record, store, inventory, builds);
    }
    let mut scheduled = workspace.iter().cloned().collect();
    for entry in read_main_tier_list()?.features {
        if !builds.runs_line(&entry) {
            continue;
        }
        let variant = entry.variant();
        let cases = entry.cpu_cases(inventory, &mut scheduled);
        // long-tests lists every feature build with a device proof. Keep
        // discovery here too when it has any additional CPU work or no
        // device case to ensure that even empty builds are accounted for.
        if !entry.list_on_cpu(inventory, &cases) {
            writeln!(
                std::io::stdout().lock(),
                "{variant}: 0 additional CPU cases. long-tests verifies this inventory and runs the device cases"
            )?;
            continue;
        }
        let listed = entry.cpu_binaries(inventory, &cases);
        run_line(record, store, inventory, &entry, &cases, listed.as_ref())?;
    }
    Ok(())
}

fn run_merge_features(
    record: &mut CheckRecord,
    store: &Path,
    inventory: &Inventory,
    builds: &Builds,
) -> TaskResult {
    let list = read_main_tier_list()?;
    if !list.features.iter().any(|line| builds.runs_line(line)) {
        writeln!(
            std::io::stdout().lock(),
            "feature lines: none of the tested packages has one"
        )?;
        return Ok(());
    }
    let held = inventory.workspace_cases(false, None);
    let setup = crate::scoped::sdk_setup_cases()?;
    for (entry, cases) in builds.feature_cases(&list.features, inventory, &held, &setup) {
        let variant = entry.variant();
        if cases.is_empty() {
            writeln!(
                std::io::stdout().lock(),
                "{variant}: no CPU case the workspace build lacks; builds nothing"
            )?;
            continue;
        }
        // List only the binaries that hold a selected case where the line names them.
        let listed = (!entry.binaries.is_empty())
            .then(|| cases.iter().map(|case| case.binary.clone()).collect());
        run_line(record, store, inventory, entry, &cases, listed.as_ref())?;
    }
    Ok(())
}

/// Builds `entry`'s binaries (only `listed`, where given), holds their listing to the inventory
/// and runs `cases`, checking that each ran once.
fn run_line(
    record: &mut CheckRecord,
    store: &Path,
    inventory: &Inventory,
    entry: &FeatureTests,
    cases: &[TestCase],
    listed: Option<&BTreeSet<String>>,
) -> TaskResult {
    let variant = entry.variant();
    let targets = entry.targets_for(listed);
    let mut args: Vec<_> = targets.iter().map(String::as_str).collect();
    verify_scoped(inventory, &variant, &args, listed)?;
    writeln!(
        std::io::stdout().lock(),
        "{variant}: {} additional CPU cases",
        cases.len()
    )?;
    if !cases.is_empty() {
        let filters = nextest_filter_args(cases);
        args.extend(filters.iter().map(String::as_str));
        args.push("--no-tests=fail");
        let start = record.tests.len();
        record.nextest(store, false, &args)?;
        crate::scoped::verify_run(
            cases,
            record.tests[start..].iter().map(|test| test.name.as_str()),
        )?;
    }
    Ok(())
}

pub(super) fn verify_scoped(
    inventory: &Inventory,
    variant: &str,
    args: &[&str],
    binaries: Option<&BTreeSet<String>>,
) -> TaskResult {
    verify_using(cargo_command(), inventory, variant, args, binaries)
}

pub(super) fn verify_using(
    mut command: std::process::Command,
    inventory: &Inventory,
    variant: &str,
    args: &[&str],
    binaries: Option<&BTreeSet<String>>,
) -> TaskResult {
    let start = Instant::now();
    command.args([
        "nextest",
        "list",
        "--ignore-default-filter",
        "--message-format",
        "json",
    ]);
    if !args.contains(&"--binaries-metadata") {
        command.args(["--locked", "--offline"]);
    }
    let output = command.args(args).stderr(Stdio::inherit()).output()?;
    writeln!(
        std::io::stdout().lock(),
        "{variant}: Nextest listing including build {:.3}s",
        start.elapsed().as_secs_f64()
    )?;
    if !output.status.success() {
        return Err(format!("{variant}: listing failed ({})", output.status).into());
    }
    compare(
        inventory,
        variant,
        &serde_json::from_slice(&output.stdout)?,
        binaries,
    )
}

fn compare(
    inventory: &Inventory,
    variant: &str,
    listing: &serde_json::Value,
    binaries: Option<&BTreeSet<String>>,
) -> TaskResult {
    let mut expected: BTreeSet<_> = inventory
        .cases(variant)
        .filter(|(case, _)| binaries.is_none_or(|ids| ids.contains(&case.binary)))
        .map(|(case, class)| (case.clone(), class.ignored))
        .collect();
    let mut errors = Vec::new();
    for (binary, suite) in listing["rust-suites"]
        .as_object()
        .ok_or("missing Nextest suites")?
    {
        if suite["status"] != "listed" {
            return Err(format!("{variant}: {binary} was not listed").into());
        }
        for (name, detail) in suite["testcases"]
            .as_object()
            .ok_or("missing Nextest cases")?
        {
            let ignored = detail["ignored"].as_bool().ok_or("missing ignored flag")?;
            let case = TestCase {
                binary: binary.clone(),
                name: name.clone(),
            };
            if !expected.remove(&(case, ignored)) {
                errors.push(format!(
                    "{variant}: no inventory row for {binary} {name} (ignored={ignored})"
                ));
            }
        }
    }
    for (case, ignored) in expected {
        errors.push(format!(
            "{variant}: no compiled test for {} (ignored={ignored})",
            case.full_name()
        ));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            ".config/device-tests.tsv differs from harnesses:\n{}",
            errors.join("\n")
        )
        .into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::Selection;

    #[test]
    fn feature_cpu_cases_follow_package_selection_and_run_once() {
        let inventory = Inventory::parse(concat!(
            "sdk\tcommon\tcpu\tfeature:sdk:dev, workspace\tx.rs\n",
            "sdk\tonly\tcpu\tfeature:sdk:dev\tx.rs\n",
            "sdk\tgpu\tdevice\tfeature:sdk:dev\tx.rs\n",
            "sdk\tsleeping\tcpu\tignored:feature:sdk:dev\tx.rs\n",
            "other\textra\tcpu\tfeature:other:web\ty.rs\n",
        ))
        .unwrap();
        let list = crate::main_tier_list("sdk features=dev lib\nother features=web\n").unwrap();
        let selected = |selection| {
            let mut cases: BTreeSet<_> = crate::select_cpu_cases(&inventory, &selection)
                .into_iter()
                .collect();
            let mut names: Vec<_> = cases.iter().map(|case| case.name.clone()).collect();
            for entry in &list.features {
                let builds = match &selection {
                    Selection::Whole(_) => Builds::Whole,
                    Selection::Packages(chosen) => Builds::Packages {
                        packages: chosen.keys().cloned().collect(),
                        docs: BTreeSet::new(),
                    },
                };
                if builds.runs_line(entry) {
                    names.extend(
                        entry
                            .cpu_cases(&inventory, &mut cases)
                            .into_iter()
                            .map(|case| case.name),
                    );
                }
            }
            names
        };
        let graph = crate::selection::Graph {
            packages: ["sdk", "other"]
                .map(|name| crate::selection::Package::simple(name, format!("crates/{name}"), &[]))
                .into(),
        };
        let package =
            |name: &str| crate::selection::select(&graph, &[format!("crates/{name}/src/lib.rs")]);
        assert_eq!(selected(package("sdk")), ["common", "only"]);
        assert_eq!(selected(package("other")), ["extra"]);
        assert_eq!(
            selected(Selection::Whole(String::new())),
            ["common", "only", "extra"]
        );
        let device: Vec<_> = list
            .features
            .iter()
            .flat_map(|entry| entry.device_cases(&inventory))
            .collect();
        assert_eq!(device.len(), 1);
        assert_eq!(device[0].name, "gpu");

        let mut scheduled = BTreeSet::new();
        let mixed = &list.features[0];
        let cases = mixed.cpu_cases(&inventory, &mut scheduled);
        assert!(mixed.list_on_cpu(&inventory, &cases));
        let repeated = mixed.cpu_cases(&inventory, &mut scheduled);
        assert_eq!(repeated, Vec::<TestCase>::new());
        assert!(!mixed.list_on_cpu(&inventory, &repeated));
        // A feature line without a runnable device test must be discovered
        // on CPU, even if its only case is ignored or the inventory is empty.
        let empty = Inventory::parse("").unwrap();
        let ignored =
            Inventory::parse("sdk\tsleeping\tdevice\tignored:feature:sdk:dev\tx.rs\n").unwrap();
        for inventory in [empty, ignored] {
            assert!(mixed.list_on_cpu(&inventory, &[]));
        }
    }

    #[test]
    fn mixed_feature_lists_the_extra_cpu_binaries_and_keeps_whole_device_discovery() {
        let inventory = Inventory::parse(concat!(
            "sdk\tonly\tcpu\tfeature:sdk:dev\tx.rs\n",
            "sdk::it\tother\tcpu\tfeature:sdk:dev\tx.rs\n",
            "sdk::it\tdraw\tdevice\tfeature:sdk:dev\tx.rs\n",
            "sdk::render\timage\tdevice\tfeature:sdk:dev\tx.rs\n",
            "sdk::ordinary\tcommon\tcpu\tfeature:sdk:dev, workspace\tx.rs\n",
        ))
        .unwrap();
        let list = crate::main_tier_list("sdk features=dev lib it render ordinary\n").unwrap();
        let entry = &list.features[0];
        let mut seen = inventory
            .select_cases("workspace", false, None)
            .into_iter()
            .collect();
        let cases = entry.cpu_cases(&inventory, &mut seen);
        let only = entry.cpu_binaries(&inventory, &cases).unwrap();
        assert_eq!(only, BTreeSet::from(["sdk".into(), "sdk::it".into()]));
        assert_eq!(
            entry.targets_for(Some(&only)),
            ["-p", "sdk", "--features", "dev", "--lib", "--test", "it"]
        );
        assert_eq!(
            entry.targets(),
            [
                "-p",
                "sdk",
                "--features",
                "dev",
                "--lib",
                "--test",
                "it",
                "--test",
                "render",
                "--test",
                "ordinary"
            ]
        );
        let cpu = Inventory::parse("sdk\tone\tcpu\tfeature:sdk:dev\tx.rs\n").unwrap();
        assert_eq!(entry.cpu_binaries(&cpu, &cases), None);
        let implicit = crate::main_tier_list("sdk features=dev\n").unwrap();
        assert_eq!(implicit.features[0].cpu_binaries(&inventory, &cases), None);
    }

    #[test]
    fn inventory_matches_harness_in_both_directions_including_ignored() {
        let inventory = Inventory::parse(concat!(
            "sdk\tinline::case\tcpu\tfeature:sdk:dev, workspace\tx.rs\n",
            "sdk\tsleeping\tdevice\tignored:feature:sdk:dev, ignored:workspace\tx.rs\n",
            "other\toutside\tcpu\tfeature:other:web, workspace\ty.rs\n",
        ))
        .unwrap();
        let mut listing = serde_json::json!({"rust-suites":{"sdk":{"status":"listed","testcases":{
            "inline::case":{"ignored":false}, "sleeping":{"ignored":true}
        }}}});
        let check =
            |listing: &serde_json::Value| compare(&inventory, "feature:sdk:dev", listing, None);
        let only_sdk = BTreeSet::from(["sdk".to_owned()]);
        let scoped = |listing: &serde_json::Value| {
            compare(&inventory, "workspace", listing, Some(&only_sdk))
        };
        scoped(&listing).unwrap();
        assert!(compare(&inventory, "workspace", &listing, None).is_err());
        listing["rust-suites"]["sdk"]["testcases"]["sleeping"]["ignored"] = false.into();
        assert!(scoped(&listing).is_err());
        listing["rust-suites"]["sdk"]["testcases"]["sleeping"]["ignored"] = true.into();
        check(&listing).unwrap();
        listing["rust-suites"]["sdk"]["testcases"]["generated"] =
            serde_json::json!({"ignored":false});
        assert!(scoped(&listing).is_err());
        let error = check(&listing).unwrap_err().to_string();
        assert!(error.contains("sdk generated"), "{error}");
        let cases = listing["rust-suites"]["sdk"]["testcases"]
            .as_object_mut()
            .unwrap();
        cases.remove("generated");
        cases.remove("inline::case");
        assert!(scoped(&listing).is_err());
        let error = check(&listing).unwrap_err().to_string();
        assert!(error.contains("sdk inline::case"), "{error}");
    }
}
