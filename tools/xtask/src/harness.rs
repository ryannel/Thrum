//! Hold each build's inventory to Nextest discovery, including ignored tests.
//! A workspace build always covers the workspace, even for a scoped execution.
//! Feature builds cover only the selected lines of the main-tier list.
use std::{collections::BTreeSet, io::Write, path::Path, process::Stdio, time::Instant};

use crate::{
    CheckRecord, FeatureTests, TaskResult, cargo_command,
    device_tests::{Inventory, TestCase, nextest_filter_args},
    read_main_tier_list,
    selection::Selection,
};

impl FeatureTests {
    pub(super) fn variant(&self) -> String {
        format!("feature:{}:{}", self.package, self.features.join(","))
    }

    pub(super) fn targets(&self) -> Vec<String> {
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
            if binary == "lib" {
                args.push("--lib".into());
            } else {
                args.extend(["--test".into(), binary.clone()]);
            }
        }
        args
    }

    fn selected(&self, selection: &Selection) -> bool {
        match selection {
            Selection::Whole(_) => true,
            Selection::Packages(packages) => packages.contains_key(&self.package),
        }
    }

    pub(super) fn device_cases(&self, inventory: &Inventory) -> Vec<TestCase> {
        inventory.select_cases(&self.variant(), true, None)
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

pub(super) fn run_features(
    record: &mut CheckRecord,
    store: &Path,
    inventory: &Inventory,
    selection: &Selection,
    workspace: &[TestCase],
) -> TaskResult {
    let mut scheduled = workspace.iter().cloned().collect();
    for entry in read_main_tier_list()?.features {
        if !entry.selected(selection) {
            continue;
        }
        let variant = entry.variant();
        let targets = entry.targets();
        let mut args: Vec<_> = targets.iter().map(String::as_str).collect();
        verify(inventory, &variant, &args)?;
        let cases = entry.cpu_cases(inventory, &mut scheduled);
        writeln!(
            std::io::stdout().lock(),
            "{variant}: {} additional CPU cases",
            cases.len()
        )?;
        if !cases.is_empty() {
            let filters = nextest_filter_args(&cases);
            args.extend(filters.iter().map(String::as_str));
            args.push("--no-tests=fail");
            record.nextest(store, false, &args)?;
        }
    }
    Ok(())
}

pub(super) fn verify(inventory: &Inventory, variant: &str, args: &[&str]) -> TaskResult {
    let start = Instant::now();
    let mut command = cargo_command();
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
    compare(inventory, variant, &serde_json::from_slice(&output.stdout)?)
}

fn compare(inventory: &Inventory, variant: &str, listing: &serde_json::Value) -> TaskResult {
    let mut expected: BTreeSet<_> = inventory
        .cases(variant)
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
                if entry.selected(&selection) {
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
                .map(|name| crate::selection::Package {
                    name: name.into(),
                    folder: format!("crates/{name}"),
                    dependencies: Vec::new(),
                })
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
    }

    #[test]
    fn inventory_matches_harness_in_both_directions_including_ignored() {
        let inventory = Inventory::parse(concat!(
            "sdk\tinline::case\tcpu\tfeature:sdk:dev\tx.rs\n",
            "sdk\tsleeping\tdevice\tignored:feature:sdk:dev\tx.rs\n",
            "other\toutside\tcpu\tfeature:other:web\ty.rs\n",
        ))
        .unwrap();
        let mut listing = serde_json::json!({"rust-suites":{"sdk":{"status":"listed","testcases":{
            "inline::case":{"ignored":false}, "sleeping":{"ignored":true}
        }}}});
        let check = |listing: &serde_json::Value| compare(&inventory, "feature:sdk:dev", listing);
        check(&listing).unwrap();
        listing["rust-suites"]["sdk"]["testcases"]["generated"] =
            serde_json::json!({"ignored":false});
        let error = check(&listing).unwrap_err().to_string();
        assert!(error.contains("sdk generated"), "{error}");
        let cases = listing["rust-suites"]["sdk"]["testcases"]
            .as_object_mut()
            .unwrap();
        cases.remove("generated");
        cases.remove("inline::case");
        let error = check(&listing).unwrap_err().to_string();
        assert!(error.contains("sdk inline::case"), "{error}");
    }
}
