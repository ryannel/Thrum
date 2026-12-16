//! Split link work between CPU and device checks without changing the unified workspace
//! feature graph. Cargo applies each target name to *all* workspace members.
//! GPU lists every device name. CPU lists every other name plus shared names,
//! including new, empty and ignored-only targets. Both compare what they find.
use std::{collections::BTreeSet, error::Error, io::Write};

use super::{Inventory, TestCase, cargo_command, select_binaries, target};
use crate::harness;

type Arguments = Result<Vec<String>, Box<dyn Error>>;

pub(crate) fn list_workspace_gpu(inventory: &Inventory, cases: &[TestCase]) -> Arguments {
    let targets = cases.iter().map(target).collect();
    let mut args = vec!["--workspace".to_owned()];
    let listed = select_binaries(inventory, None, &targets, &mut args)?;
    let refs: Vec<_> = args.iter().map(String::as_str).collect();
    let mut cargo = cargo_command();
    cargo.env("CARGO_INCREMENTAL", "0");
    harness::verify_using(cargo, inventory, "workspace", &refs, Some(&listed))?;
    Ok(args)
}

/// The same Cargo selectors must reach a normal listing, the live overlap
/// build and each replay of a partial Cargo stream. None retains the full
/// inventory check if the metadata cannot establish a safe partition.
pub(crate) struct CpuBuild {
    pub(crate) args: Vec<String>,
    pub(crate) listed: Option<BTreeSet<String>>,
}

pub(crate) fn list_workspace_cpu(inventory: &Inventory) -> Arguments {
    let build = cpu_build(inventory)?;
    let refs: Vec<_> = build.args.iter().map(String::as_str).collect();
    harness::verify_scoped(inventory, "workspace", &refs, build.listed.as_ref())?;
    Ok(build.args)
}

pub(crate) fn cpu_build(inventory: &Inventory) -> Result<CpuBuild, Box<dyn Error>> {
    let output = cargo_command()
        .args([
            "metadata",
            "--locked",
            "--offline",
            "--no-deps",
            "--format-version",
            "1",
        ])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let metadata = serde_json::from_slice(&output.stdout)?;
    let mut args = vec!["--workspace".to_owned()];
    let listed = if let Some(targets) = cpu_targets(inventory, &metadata) {
        let names = targets.iter().map(|name| name.as_deref()).collect();
        Some(select_binaries(inventory, None, &names, &mut args)?)
    } else {
        writeln!(
            std::io::stderr().lock(),
            "Cannot establish every test target. Listing the whole workspace."
        )?;
        None
    };
    Ok(CpuBuild { args, listed })
}

/// Never drop a new target just because the checked-in inventory does not
/// mention it. The broad Cargo default handles unfamiliar and conditional
/// targets if we cannot say whether explicitly requesting them is valid.
fn cpu_targets(
    inventory: &Inventory,
    metadata: &serde_json::Value,
) -> Option<BTreeSet<Option<String>>> {
    let mut cpu = BTreeSet::new();
    let mut gpu = BTreeSet::new();
    let mut targets = BTreeSet::new();
    for (case, class) in inventory.cases("workspace") {
        let name = target(case).map(str::to_owned);
        targets.insert(name.clone());
        if !class.ignored {
            if class.device {
                gpu.insert(name);
            } else {
                cpu.insert(name);
            }
        }
    }
    for package in metadata["packages"].as_array()? {
        for member in package["targets"].as_array()? {
            if !member["test"].as_bool()? {
                continue;
            }
            let name = member["name"].as_str()?;
            let selector = match member["kind"][0].as_str()? {
                "lib" | "rlib" | "cdylib" | "dylib" | "staticlib" | "proc-macro" => None,
                "test" => Some(name.to_owned()),
                kind @ ("bin" | "example" | "bench") => Some(format!("{kind}/{name}")),
                _ => return None,
            };
            if let Some(required) = member.get("required-features")
                && !targets.contains(&selector)
                && required.as_array()?.iter().any(|feature| {
                    package["features"]["default"]
                        .as_array()
                        .is_none_or(|f| !f.contains(feature))
                })
            {
                return None;
            }
            targets.insert(selector);
        }
    }
    targets.retain(|name| cpu.contains(name) || !gpu.contains(name));
    (!targets.is_empty()).then_some(targets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hourly_listings_cover_shared_ignored_and_unclassified_targets() {
        let inventory = Inventory::parse(concat!(
            "sdk\tcommon\tcpu\tworkspace\tx.rs\n",
            "sdk::it\tproof\tcpu\tworkspace\tx.rs\n",
            "sdk::device\tmetal\tdevice\tworkspace\tx.rs\n",
            "sdk::sleep\tslow\tcpu\tignored:workspace\tx.rs\n",
            "other::it\tmetal\tdevice\tworkspace\ty.rs\n",
            "other::device\tlong\tcpu\tignored:workspace\ty.rs\n",
        ))
        .unwrap();
        let mut metadata = json!({"packages": [{"targets": [
            {"name":"new", "kind":["test"], "test":true},
            {"name":"demo", "kind":["example"], "test":false},
            {"name":"cli", "kind":["bin"], "test":true, "required-features":["play"]}
        ], "features":{"default":["play"]}}]});
        let cpu = cpu_targets(&inventory, &metadata).unwrap();
        assert_eq!(
            cpu,
            BTreeSet::from([
                None,
                Some("it".into()),
                Some("new".into()),
                Some("sleep".into()),
                Some("bin/cli".into())
            ])
        );
        let device = inventory.workspace_cases(true, None);
        let gpu = device.iter().map(target).collect();
        let mut args = Vec::new();
        let listed = select_binaries(&inventory, None, &gpu, &mut args).unwrap();
        assert_eq!(args, ["--test", "device", "--test", "it"]);
        assert!(
            inventory
                .cases("workspace")
                .all(|(case, _)| listed.contains(&case.binary)
                    || cpu.contains(&target(case).map(str::to_owned)))
        );
        metadata["packages"][0]["features"]["default"] = json!([]);
        assert!(cpu_targets(&inventory, &metadata).is_none());
        assert!(cpu_targets(&inventory, &json!({})).is_none());
    }
}
