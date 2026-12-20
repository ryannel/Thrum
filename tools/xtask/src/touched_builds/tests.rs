//! GATE-TIME WP51.1: the packages a merge runs fast CPU tests for decide its doc tests and its
//! feature lines too. Every test here has `touched_package_builds` in its name, the guard
//! WP51.1's check selects.

use std::collections::BTreeSet;

use super::Builds;
use crate::{
    check_schedule::{DOC_TESTS_NOT_RUN, Step},
    device_tests::Inventory,
    selection::{CheckSelection, Graph, Package, steps},
};

const MAIN_TIER: &str = "\
thrum-engine features=multiplayer,dev lib it
thrum-core features=extra lib
";

/// `thrum-engine` depends on `thrum-core`; `thrum-cli` on `thrum-engine` and reads `docs/sdk/`
/// through a declared edge. `xtask`, the runner, has no doc-tested target.
fn graph() -> Graph {
    let mut xtask = Package::simple("xtask", "tools/xtask", &[]);
    xtask.doc_tests = false;
    Graph {
        packages: vec![
            Package::simple("thrum-core", "crates/thrum-core", &[]),
            Package::simple("thrum-engine", "crates/thrum", &["thrum-core"]),
            Package::simple("thrum-cli", "tools/thrum-cli", &["thrum-engine"]),
            xtask,
        ],
    }
}

fn inventory() -> Inventory {
    Inventory::parse(concat!(
        "thrum-engine\tbase\tcpu\tworkspace\ta.rs\n",
        "thrum-engine\tboth\tcpu\tfeature:thrum-engine:multiplayer,dev, workspace\ta.rs\n",
        "thrum-engine::it\tonly_with_features\tcpu\tfeature:thrum-engine:multiplayer,dev\tb.rs\n",
        "thrum-engine::it\tsdk_setup\tcpu\tfeature:thrum-engine:multiplayer,dev\tb.rs\n",
        "thrum-engine::it\ton_the_gpu\tdevice\tfeature:thrum-engine:multiplayer,dev\tb.rs\n",
        "thrum-core\tcore_with_extra\tcpu\tfeature:thrum-core:extra\tc.rs\n",
        "thrum-core\tcore_gpu\tdevice\tfeature:thrum-core:extra\tc.rs\n",
        "thrum-cli\tcli\tcpu\tworkspace\td.rs\n",
    ))
    .unwrap()
}

fn setup() -> BTreeSet<String> {
    BTreeSet::from(["thrum-engine::it sdk_setup".to_owned()])
}

/// The builds a `./dev check` selects for `paths`, through the set the tests step takes.
fn merge(paths: &[&str]) -> Builds {
    let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
    Builds::for_set(&graph(), crate::scoped::packages(&graph(), &paths).as_ref())
}

/// Each selected feature line, by its variant, with the names of the `cpu` cases it runs.
fn feature_cases(builds: &Builds) -> Vec<(String, Vec<String>)> {
    let list = crate::main_tier_list(MAIN_TIER).unwrap();
    let inventory = inventory();
    let held = inventory.workspace_cases(false, None);
    builds
        .feature_cases(&list.features, &inventory, &held, &setup())
        .into_iter()
        .map(|(line, cases)| {
            (
                line.variant(),
                cases.into_iter().map(|case| case.name).collect(),
            )
        })
        .collect()
}

fn docs(builds: &Builds) -> Option<Vec<String>> {
    builds.docs().map(|docs| docs.iter().cloned().collect())
}

fn report(builds: &Builds) -> String {
    let list = crate::main_tier_list(MAIN_TIER).unwrap();
    builds.report(Ok(&list.features)).join("\n")
}

const ENGINE_LINE: &str = "feature:thrum-engine:multiplayer,dev";
const CORE_LINE: &str = "feature:thrum-core:extra";

/// (1) A change to a file of a package selects that package's doc tests and no other package's.
/// (2) In a package with a feature line it selects that line's `cpu` cases that the workspace
/// build lacks, and none of its `device` cases. (7) A `cpu` case listed under both the line and
/// `workspace` is selected once, by the workspace build, and an SDK setup case is not selected.
#[test]
fn touched_package_builds_take_the_changed_package_alone_and_its_feature_cases() {
    let builds = merge(&["crates/thrum/src/game/screen.rs"]);
    assert_eq!(docs(&builds), Some(vec!["thrum-engine".to_owned()]));
    assert_eq!(
        feature_cases(&builds),
        [(
            ENGINE_LINE.to_owned(),
            vec!["only_with_features".to_owned()]
        )]
    );
    // The workspace build's own cases of the package hold `both`, so it runs there, once.
    let workspace =
        inventory().workspace_cases(false, Some(&BTreeSet::from(["thrum-engine".into()])));
    let names: Vec<_> = workspace.iter().map(|case| case.name.as_str()).collect();
    assert_eq!(names, ["base", "both"]);
    let text = report(&builds);
    assert!(
        text.contains("doc tests: the packages [thrum-engine]"),
        "{text}"
    );
    assert!(
        text.contains(ENGINE_LINE) && !text.contains(CORE_LINE),
        "{text}"
    );
}

/// (3) A change in a package selects neither the doc tests nor a feature line of a package that
/// only depends on it.
#[test]
fn touched_package_builds_leave_a_dependant_to_main() {
    let builds = merge(&["crates/thrum-core/src/lib.rs"]);
    assert_eq!(docs(&builds), Some(vec!["thrum-core".to_owned()]));
    assert_eq!(
        feature_cases(&builds),
        [(CORE_LINE.to_owned(), vec!["core_with_extra".to_owned()])]
    );
    let text = report(&builds);
    assert!(
        !text.contains("thrum-engine") && !text.contains("thrum-cli"),
        "{text}"
    );
}

/// (4) A change to a path with a declared edge selects both for the package the edge names as
/// its reader.
#[test]
fn touched_package_builds_follow_a_declared_edge_to_its_reader() {
    let builds = merge(&["docs/sdk/guide.md"]);
    assert_eq!(docs(&builds), Some(vec!["thrum-cli".to_owned()]));
    assert!(builds.runs_line(&crate::FeatureTests {
        package: "thrum-cli".into(),
        features: vec!["dev".into()],
        binaries: Vec::new(),
    }));
    // The reader has no line in this list, so no feature case runs.
    assert_eq!(feature_cases(&builds), []);
}

/// (5) A change that touches no package and no shared input selects neither, and the check says
/// that neither ran. A shared input tests the runner, which has no doc test and no line.
#[test]
fn touched_package_builds_run_neither_for_a_change_outside_every_package() {
    let builds = merge(&["README.md", "docs/plans/GATE-TIME/PLAN.md"]);
    assert!(!builds.any());
    assert_eq!(docs(&builds), Some(Vec::new()));
    assert_eq!(feature_cases(&builds), []);
    let text = report(&builds);
    assert!(
        text.contains("neither runs, because the change reaches no package"),
        "{text}"
    );
    assert!(DOC_TESTS_NOT_RUN.contains("neither the doc tests nor the feature lines ran"));

    let shared = merge(&["Cargo.lock"]);
    assert!(shared.any());
    assert_eq!(docs(&shared), Some(Vec::new()));
    assert_eq!(feature_cases(&shared), []);
}

/// (6) A path with no rule, and a change that cannot be computed, select every package's doc
/// tests and every feature line's `cpu` cases. (8) So does `./dev check-all`, whatever changed.
#[test]
fn touched_package_builds_take_the_whole_workspace_when_unsure_and_in_check_all() {
    let every_line = [
        (
            ENGINE_LINE.to_owned(),
            vec!["only_with_features".to_owned()],
        ),
        (CORE_LINE.to_owned(), vec!["core_with_extra".to_owned()]),
    ];
    let unknown = merge(&["crates/thrum/src/lib.rs", "mystery/input"]);
    // A change that cannot be computed, and `./dev check-all`, both take the whole selection.
    let uncomputed = CheckSelection::whole("the merge base cannot be found".into());
    let check_all = CheckSelection::whole("`./dev check-all` runs everything".into());
    for builds in [&unknown, &uncomputed.builds, &check_all.builds] {
        assert_eq!(builds, &Builds::Whole);
        assert_eq!(docs(builds), None);
        assert_eq!(feature_cases(builds), every_line);
        assert!(report(builds).contains("doc tests: every package's"));
    }
    // The doc tests step runs in both tiers whenever the change compiles Rust.
    let all = steps::Selection::All(String::new());
    assert!(all.runs_step_for(Step::DocTests, false));
    assert!(all.runs_step_for(Step::DocTests, true));
}
