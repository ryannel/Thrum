//! Build the packages that own changed inputs and their declared readers.
//! The full reverse dependency closure still drives lint and GPU selection.
//! Hourly workspace-tests checks the complete unified graph and every feature line.

use std::{collections::BTreeSet, io::Write, path::Path};

use crate::{
    CheckRecord, TaskResult, cargo_command,
    device_tests::{Inventory, TestCase, nextest_filter_args},
    selection::{DECLARED_EDGES, Graph, Rule, SHARED_INPUTS, matches, rule},
};

/// None means the path rules cannot prove a scope. Keep the whole-workspace fallback.
pub(super) fn packages(graph: &Graph, paths: &[String]) -> Option<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for path in paths {
        match rule(graph, path) {
            Rule::Package(name) => {
                names.insert(name);
            }
            Rule::NoTest(_) => {}
            Rule::Whole(_) if SHARED_INPUTS.iter().any(|(input, _)| matches(path, input)) => {
                // Shared inputs still compile/lint every target and exercise the gate itself.
                names.insert("xtask".to_owned());
            }
            Rule::Whole(_) => return None,
        }
        for edge in DECLARED_EDGES {
            if matches(path, edge.path) {
                names.insert(edge.package.to_owned());
            }
        }
    }
    Some(names)
}

/// These integration groups run SDK binaries linked in several configurations
/// by Nextest setup scripts. Keep them intact in the hourly workspace run.
pub(super) fn fast(case: &TestCase) -> bool {
    // Match the package filters in .config/nextest.toml across all of
    // the package's binaries, including integration and library tests.
    match case.package() {
        "thrum-cli" => !matches!(
            case.name.split("::").next(),
            Some(
                "dev_reads"
                    | "dev_changes"
                    | "dev_cost"
                    | "match_dev_authority"
                    | "match_dev_network"
                    | "match_dev_reads"
                    | "match_lobby"
                    | "match_pause"
                    | "match_prediction"
                    | "match_prediction_3d"
                    | "match_profiles"
                    | "match_roster"
                    | "match_saves"
                    | "match_world"
            )
        ),
        "thrum-engine" => !case.name.starts_with("sound_mix::a_predicted_"),
        _ => true,
    }
}

/// Keep features enabled on each selected package by other workspace members.
/// Ask Cargo for the host graph with dev dependencies. The inventory comparison
/// below rejects a changed harness even if a resolver change alters this view.
fn targets(names: &BTreeSet<String>, tree: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut found = BTreeSet::new();
    for row in tree.lines().filter(|row| !row.trim().is_empty()) {
        let (package, features) = row
            .rsplit_once('\t')
            .ok_or_else(|| format!("unexpected Cargo tree row {row}"))?;
        let name = package
            .split_whitespace()
            .next()
            .ok_or("missing package name")?;
        if !names.contains(name) {
            continue;
        }
        if !found.insert(name.to_owned()) {
            return Err(format!("ambiguous Cargo tree row for {name}"));
        }
        args.extend(["-p".to_owned(), name.to_owned()]);
        if name == "xtask" {
            // Match the check runner. This flag affects every selected package.
            // Their workspace features (including default) are explicit below.
            // The CLI-enabled runner is linted and tested by workspace-tests.
            args.push("--no-default-features".to_owned());
            continue;
        }
        for feature in features.split(',').filter(|feature| !feature.is_empty()) {
            args.extend(["--features".to_owned(), format!("{name}/{feature}")]);
        }
    }
    if &found != names {
        return Err(format!(
            "packages absent from Cargo tree: {:?}",
            names.difference(&found)
        ));
    }
    Ok(args)
}

/// A library's Nextest ID is the package itself. Other targets have a
/// suffix, for example `::it` or `::bin/xtask`.
fn target(case: &TestCase) -> Option<&str> {
    case.binary.split_once("::").map(|(_, suffix)| suffix)
}

/// Cargo applies target names to the entire set of -p arguments. A selected
/// `--test it` may also build another package's GPU-only `it`. Verify every
/// harness in that union, even if none of its cases will run here.
fn binaries(
    inventory: &Inventory,
    names: &BTreeSet<String>,
    cases: &[TestCase],
    args: &mut Vec<String>,
) -> Result<BTreeSet<String>, String> {
    let targets: BTreeSet<_> = cases.iter().map(target).collect();
    for suffix in &targets {
        match suffix {
            None => args.push("--lib".to_owned()),
            Some(name) => {
                let (kind, name) = match name.split_once('/') {
                    Some(("bin", bin)) => ("--bin", bin),
                    Some(("example", example)) => ("--example", example),
                    Some(("bench", bench)) => ("--bench", bench),
                    Some(_) => return Err(format!("unknown Nextest target {name}")),
                    None => ("--test", *name),
                };
                args.extend([kind.to_owned(), name.to_owned()]);
            }
        }
    }
    Ok(inventory
        .cases("workspace")
        .map(|(case, _)| case)
        .filter(|case| names.contains(case.package()) && targets.contains(&target(case)))
        .map(|case| case.binary.clone())
        .collect())
}

pub(super) fn run(
    record: &mut CheckRecord,
    store: &Path,
    inventory: &Inventory,
    names: &BTreeSet<String>,
    cases: &[TestCase],
) -> TaskResult {
    if names.is_empty() {
        return Err("compile step selected without a package".into());
    }
    if cases.is_empty() {
        writeln!(
            std::io::stdout().lock(),
            "No fast CPU cases in the selected packages. Hourly workspace-tests verifies every harness."
        )?;
        return Ok(());
    }
    let tree = cargo_command()
        .args([
            "tree",
            "--locked",
            "--offline",
            "--workspace",
            "--prefix",
            "none",
            "--depth",
            "0",
            "--format",
            "{p}\t{f}",
        ])
        .output()?;
    if !tree.status.success() {
        return Err(format!(
            "cargo tree failed: {}",
            String::from_utf8_lossy(&tree.stderr)
        )
        .into());
    }
    let mut targets = targets(names, std::str::from_utf8(&tree.stdout)?)?;
    let listed = binaries(inventory, names, cases, &mut targets)?;
    let mut args: Vec<_> = targets.iter().map(String::as_str).collect();
    crate::harness::verify_scoped(inventory, "workspace", &args, Some(&listed))?;
    let filters = nextest_filter_args(cases);
    args.extend(filters.iter().map(String::as_str));
    args.push("--no-tests=fail");
    let start = record.tests.len();
    record.nextest(store, false, &args)?;
    verify_run(
        cases,
        record.tests[start..].iter().map(|test| test.name.as_str()),
    )?;
    writeln!(
        std::io::stdout().lock(),
        "verified {} direct CPU cases against the run report",
        cases.len()
    )?;
    Ok(())
}

pub(super) fn verify_run<'a>(cases: &[TestCase], ran: impl Iterator<Item = &'a str>) -> TaskResult {
    let mut pending: BTreeSet<_> = cases.iter().map(TestCase::full_name).collect();
    for name in ran {
        if !pending.remove(name) {
            return Err(format!("unexpected or duplicate CPU case: {name}").into());
        }
    }
    if let Some(name) = pending.first() {
        return Err(format!(
            "{} CPU cases did not run, starting with {name}",
            pending.len()
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::Package;

    #[test]
    fn cargo_selects_the_union_of_cpu_target_names_across_packages() {
        let inventory = Inventory::parse(concat!(
            "sdk\tcommon\tcpu\tworkspace\tx.rs\n",
            "sdk::it\tproof\tcpu\tworkspace\tx.rs\n",
            "sdk::device\tmetal\tdevice\tworkspace\tx.rs\n",
            "xtask::bin/xtask\tguard\tcpu\tworkspace\tx.rs\n",
            "other::it\tdevice\tdevice\tworkspace\ty.rs\n",
            "other::it\tlong\tcpu\tignored:workspace\ty.rs\n",
            "other::extra\tdevice\tdevice\tworkspace\ty.rs\n",
            "outside::it\tproof\tcpu\tworkspace\tz.rs\n",
        ))
        .unwrap();
        let names = BTreeSet::from(["sdk".into(), "other".into(), "xtask".into()]);
        let cases = inventory.workspace_cases(false, Some(&names));
        let mut args = Vec::new();
        let expected = binaries(&inventory, &names, &cases, &mut args).unwrap();
        assert_eq!(args, ["--lib", "--bin", "xtask", "--test", "it"]);
        assert_eq!(
            expected,
            BTreeSet::from([
                "sdk".into(),
                "sdk::it".into(),
                "xtask::bin/xtask".into(),
                "other::it".into()
            ])
        );
        assert_eq!(cases.len(), 3);
    }

    #[test]
    fn direct_scope_includes_readers_and_checks_what_ran() {
        let graph = Graph {
            packages: vec![
                Package::simple("thrum-core", "crates/thrum-core", &[]),
                Package::simple("downstream", "crates/downstream", &["thrum-core"]),
            ],
        };
        let names = packages(&graph, &["crates/thrum-core/src/lib.rs".into()]).unwrap();
        assert_eq!(names, BTreeSet::from(["thrum-core".to_owned()]));
        // A guide has a fast reader, while the CLI's direct source reads
        // above all belong to the SDK fixture groups on main.
        assert_eq!(
            packages(&graph, &["docs/sdk/guide.md".into()]).unwrap(),
            BTreeSet::from(["thrum-cli".to_owned()])
        );
        let mixed = packages(
            &graph,
            &["crates/thrum-core/src/lib.rs".into(), "dev".into()],
        )
        .unwrap();
        assert_eq!(
            mixed,
            BTreeSet::from(["thrum-core".to_owned(), "xtask".to_owned()])
        );
        let names = BTreeSet::from(["thrum-core".to_owned(), "thrum-cli".to_owned()]);
        assert!(packages(&graph, &["mystery/input".into()]).is_none());
        assert_eq!(
            packages(&graph, &["Cargo.lock".into()]).unwrap(),
            BTreeSet::from(["xtask".to_owned()])
        );
        assert!(targets(&names, "thrum-core v0.1.0\tdev").is_err());
        assert_eq!(
            targets(
                &names,
                "thrum-core v0.1.0 (a path)\tdev,extra\n\nthrum-cli v0.1.0\t\n"
            )
            .unwrap(),
            [
                "-p",
                "thrum-core",
                "--features",
                "thrum-core/dev",
                "--features",
                "thrum-core/extra",
                "-p",
                "thrum-cli"
            ]
        );
        assert_eq!(
            targets(
                &BTreeSet::from(["xtask".to_owned()]),
                "xtask v0.1.0\tdefault,play"
            )
            .unwrap(),
            ["-p", "xtask", "--no-default-features"]
        );
        assert_eq!(
            targets(
                &BTreeSet::from(["xtask".to_owned(), "app".to_owned()]),
                "xtask v1\tdefault,play\napp v1\tdefault,feature"
            )
            .unwrap(),
            [
                "-p",
                "xtask",
                "--no-default-features",
                "-p",
                "app",
                "--features",
                "app/default",
                "--features",
                "app/feature"
            ]
        );
        let fixture = TestCase {
            binary: "thrum-cli::it".into(),
            name: "dev_reads::input".into(),
        };
        assert!(!fast(&fixture));
        assert!(fast(&TestCase {
            name: "dev_messages::guide".into(),
            ..fixture.clone()
        }));
        assert!(!fast(&TestCase {
            binary: "thrum-engine::it".into(),
            name: "sound_mix::a_predicted_note".into()
        }));
        assert!(fast(&TestCase {
            binary: "other::it".into(),
            ..fixture
        }));
        let cases = [TestCase {
            binary: "pkg::it".into(),
            name: "proof".into(),
        }];
        verify_run(&cases, ["pkg::it proof"].into_iter()).unwrap();
        assert!(verify_run(&cases, std::iter::empty()).is_err());
        assert!(verify_run(&cases, ["pkg::it wrong"].into_iter()).is_err());
        assert!(verify_run(&cases, ["pkg::it proof", "pkg::it proof"].into_iter()).is_err());
    }
}
