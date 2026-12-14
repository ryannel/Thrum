//! The step selection on this checkout's own graph, guards and suites: each case is a change of
//! the paths given, as `./dev selection --paths` reads them.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use super::{Part, Selection};
use crate::{
    check_schedule::Step,
    selection::{CheckSelection, Graph, SHARED_INPUTS, suites},
};

const GAME_RULES: &str = "test_game_rules.py";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// This checkout's graph and what its suites and guards reach by name, read once per test: a
/// change of existing files does not alter either.
fn checkout() -> &'static (Graph, Result<suites::Dependencies, String>) {
    static CHECKOUT: OnceLock<(Graph, Result<suites::Dependencies, String>)> = OnceLock::new();
    CHECKOUT.get_or_init(|| {
        let graph = Graph::read().expect("cargo metadata");
        let closures = suites::script_closures(&root(), &[], &CheckSelection::script_roots())
            .map_err(|error| error.to_string());
        (graph, closures)
    })
}

fn chosen(paths: &[&str]) -> CheckSelection {
    let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
    let (graph, closures) = checkout();
    CheckSelection::with_graph(&root(), graph, &paths, "a test change", || closures.clone())
}

fn parts(selection: &CheckSelection) -> Vec<Part> {
    Part::ALL
        .into_iter()
        .filter(|part| selection.steps.runs(*part))
        .collect()
}

const ALWAYS: [Step; 3] = [Step::ExactBaseline, Step::RepoGuards, Step::UndeclaredReads];
const COMPILING: [Step; 5] = [
    Step::ClippyWorkspace,
    Step::ClippyWasm,
    Step::ClippyFeatureTests,
    Step::WorkspaceTests,
    Step::DocTests,
];

fn assert_every_step(selection: &CheckSelection) {
    assert!(
        matches!(selection.steps, Selection::All(_)),
        "{:?}",
        selection.steps
    );
    assert_eq!(parts(selection), Part::ALL);
    assert!(matches!(selection.suites, suites::Selection::All(_)));
    for step in ALWAYS.into_iter().chain(COMPILING) {
        assert!(selection.steps.runs_step(step), "{step:?}");
    }
}

#[test]
fn step_selection_of_a_plans_file_runs_the_guards_and_docs_checks_and_compiles_nothing() {
    // Through the whole selection, as `./dev selection --paths` reads it.
    let selection = CheckSelection::for_paths(
        &root(),
        &["docs/plans/GATE-TIME/LOG.md".to_owned()],
        "a test change",
    );
    for step in ALWAYS {
        assert!(selection.steps.runs_step(step), "{step:?}");
    }
    assert_eq!(parts(&selection), [], "{:?}", selection.steps);
    for step in [
        Step::Format,
        Step::Profile2d,
        Step::SdkSurface,
        Step::SdkGuides,
    ]
    .into_iter()
    .chain(COMPILING)
    {
        assert!(!selection.steps.runs_step(step), "{step:?}");
    }
    // The suites that read the plans run; the external game rules suite does not.
    assert!(selection.suites.includes("test_repo_check.py"));
    assert!(selection.suites.includes("test_shape_rules.py"));
    assert!(!selection.suites.includes(GAME_RULES));
}

#[test]
fn step_selection_of_a_rust_file_no_guard_reads_compiles_whole_and_runs_no_guard() {
    // Nothing depends on the lighthouse scene, and no guard reads it.
    let selection = chosen(&["examples/lighthouse/src/main.rs"]);
    assert_eq!(parts(&selection), [Part::Format, Part::Compile]);
    for step in COMPILING {
        assert!(selection.steps.runs_step(step), "{step:?}");
    }
    assert!(!selection.steps.runs(Part::Profile2dControls));
    assert!(!selection.steps.runs_step(Step::Profile2d));
}

#[test]
fn step_selection_of_a_rust_file_the_profile_guard_reads_runs_its_check_alone() {
    // A registered rule package.
    let selection = chosen(&["crates/thrum-npc/src/lib.rs"]);
    assert!(selection.steps.runs(Part::Profile2dCheck));
    assert!(!selection.steps.runs(Part::Profile2dControls));
    assert!(selection.steps.runs_step(Step::Profile2d));
    // And a crate every rule package may depend on.
    let selection = chosen(&["crates/thrum-core/src/lib.rs"]);
    assert!(selection.steps.runs(Part::Profile2dCheck));
}

#[test]
fn step_selection_of_the_profile_guard_script_or_configuration_runs_check_and_controls_and_no_clippy()
 {
    for path in [
        "scripts/sim2d_profile.py",
        ".config/sim2d-profile/fixtures.toml",
    ] {
        let selection = chosen(&[path]);
        assert!(selection.steps.runs(Part::Profile2dCheck), "{path}");
        assert!(selection.steps.runs(Part::Profile2dControls), "{path}");
        assert!(!selection.steps.runs(Part::Compile), "{path}");
        for step in COMPILING {
            assert!(!selection.steps.runs_step(step), "{path}: {step:?}");
        }
    }
    // `.config/sim2d-profile/clippy.toml` is also read by `thrum-cli`'s `rules_refusal` test
    // through a declared edge, so it runs the profile guard and compiles to run `thrum-cli`.
    let clippy_selection = chosen(&[".config/sim2d-profile/clippy.toml"]);
    assert!(clippy_selection.steps.runs(Part::Profile2dCheck));
    assert!(clippy_selection.steps.runs(Part::Profile2dControls));
    assert!(clippy_selection.steps.runs(Part::Compile));
}

#[test]
fn step_selection_of_the_sdk_surface_script_runs_its_check_and_controls() {
    let selection = chosen(&["scripts/sdk_surface.py"]);
    assert!(selection.steps.runs(Part::SdkSurfaceCheck));
    assert!(selection.steps.runs(Part::SdkSurfaceControls));
    assert!(!selection.steps.runs(Part::Compile));
    // And the SDK guides guard for a guide.
    let selection = chosen(&["docs/sdk/rules.md"]);
    assert!(selection.steps.runs(Part::SdkGuidesCheck));
    assert!(!selection.steps.runs(Part::SdkSurfaceCheck));
}

#[test]
fn step_selection_runs_every_step_for_each_shared_input() {
    for (path, _) in SHARED_INPUTS {
        let path = match path.strip_suffix('/') {
            Some(folder) => format!("{folder}/config.toml"),
            None => (*path).to_owned(),
        };
        assert_every_step(&chosen(&[&path, "docs/plans/GATE-TIME/LOG.md"]));
    }
}

#[test]
fn step_selection_runs_every_step_for_a_path_with_no_rule() {
    assert_every_step(&chosen(&["a-new-top-level-folder/notes.txt"]));
    assert_every_step(&chosen(&[concat!("docs/", "evidence/", "a.png")]));
}

#[test]
fn step_selection_runs_every_step_when_the_change_cannot_be_computed() {
    // A folder that is no Git checkout has no merge base with main.
    let dir = std::env::temp_dir().join(format!("xtask-step-selection-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let selection = CheckSelection::for_checkout(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_every_step(&selection);
}

#[test]
fn step_selection_reads_the_registered_rule_packages() {
    let text = "[packages.a]\nmanifest = \"a/Cargo.toml\"\nrule_package = true # yes\n\n\
                [packages.b]\nrule_package = false\n[packages.c]\nrule_package=true\n[other]\nrule_package = true\n";
    assert_eq!(super::rule_packages(text), ["a", "c"]);
}
