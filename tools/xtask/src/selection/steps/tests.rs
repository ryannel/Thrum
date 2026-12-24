//! The step selection on this checkout's own graph, guards and suites: each case is a change of
//! the paths given, as `./dev selection --paths` reads them.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use super::{BOOK_INPUTS, Part, Selection, book_changed, windows_type_check_runs};
use crate::{
    check_schedule::Step,
    selection::{Change, CheckSelection, Graph, SHARED_INPUTS, package_inputs, suites},
};

const GAME_RULES: &str = "test_game_rules.py";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The graph is stable for the simulated changes. Compute each change's
/// script inputs just as the real selection does, including deleted paths.
fn checkout() -> &'static Graph {
    static GRAPH: OnceLock<Graph> = OnceLock::new();
    GRAPH.get_or_init(|| Graph::read().expect("cargo metadata"))
}

fn chosen(paths: &[&str]) -> CheckSelection {
    let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
    CheckSelection::with_graph(
        &root(),
        checkout(),
        &paths,
        "a test change",
        BTreeSet::new(),
    )
}

fn parts(selection: &CheckSelection) -> Vec<Part> {
    Part::ALL
        .into_iter()
        .filter(|part| selection.steps.runs(*part))
        .collect()
}

const ALWAYS: [Step; 2] = [Step::RepoGuards, Step::UndeclaredReads];
const COMPILING: [Step; 7] = [
    Step::ClippyWorkspace,
    Step::ClippyWasm,
    Step::CheckWindows,
    Step::ClippyFeatureTests,
    Step::BuildFeatureTests,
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
        &["docs/plans/ROADMAP.md".to_owned()],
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
    for suite in ["test_repo_check.py", "test_shape_rules.py"] {
        assert!(!selection.suites.includes(suite));
    }
    // The external rules suite waits for ./dev check-all; the doc tests run in both.
    assert!(!Selection::All(String::new()).runs_step_for(Step::GameRulesSuite, false));
    for run_controls in [false, true] {
        assert!(Selection::All(String::new()).runs_step_for(Step::DocTests, run_controls));
    }
    assert!(Selection::All(String::new()).runs_step_for(Step::GameRulesSuite, true));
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
    let wrapper = chosen(&["tools/thrum-cli/support/rules-rustdoc.rs"]);
    assert!(wrapper.steps.runs(Part::SdkSurfaceCheck));
    assert!(wrapper.steps.runs(Part::Profile2dCheck));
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
        assert_every_step(&chosen(&[&path, "docs/plans/ROADMAP.md"]));
    }
}

#[test]
fn step_selection_runs_every_step_for_a_path_with_no_rule() {
    assert_every_step(&chosen(&["a-new-top-level-folder/notes.txt"]));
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

#[test]
fn a_check_of_the_engine_steps_the_worlds_whose_timelines_are_kept() {
    let tested = |path: &str| {
        let selection = chosen(&[path]);
        selection.packages.expect("a change with an owner")
    };
    let world = tested("crates/thrum/src/scene.rs");
    for game in ["bodies3d-sdk", "course-3d", "crowd-sdk", "walkers3d-sdk"] {
        assert!(world.contains(game), "{game} is not in {world:?}");
    }
    assert!(tested("crates/thrum-dynamics3d/src/lib.rs").contains("bodies3d-sdk"));
    assert!(!tested("crates/thrum-cook/src/lib.rs").contains("bodies3d-sdk"));
}

#[test]
fn a_guard_follows_only_the_features_it_builds_with() {
    for path in [
        "crates/thrum-render/src/lib.rs",
        "crates/thrum-cook/src/lib.rs",
        "crates/thrum-asset/src/lib.rs",
        "crates/thrum-asset-gpu/src/lib.rs",
        "crates/thrum-app/src/lib.rs",
        "crates/thrum-ui/src/lib.rs",
    ] {
        let sel = chosen(&[path]);
        assert!(
            !sel.steps.runs(Part::Profile2dCheck),
            "{path} must not select 2D profile guard check: {:?}",
            sel.steps
        );
        assert!(
            !sel.suites.includes(GAME_RULES),
            "{path} must not select {GAME_RULES}: {:?}",
            sel.suites
        );
        // The book compiles against the SDK with `play` and `ui` and reads the tool's surface,
        // so the drawing, asset and cooking crates beneath them reach its guard.
        assert!(
            sel.steps.runs(Part::SdkGuidesCheck),
            "{path} must select the book's guard: {:?}",
            sel.steps
        );
    }

    for path in [
        "crates/thrum-audio/src/lib.rs",
        "crates/thrum-network/src/lib.rs",
        "crates/thrum-transport/src/lib.rs",
    ] {
        let sel = chosen(&[path]);
        assert!(
            sel.steps.runs(Part::SdkGuidesCheck),
            "{path} must select SDK guide examples: {:?}",
            sel.steps
        );
        assert!(
            !sel.steps.runs(Part::Profile2dCheck),
            "{path} must not select 2D profile guard check: {:?}",
            sel.steps
        );
        assert!(
            !sel.suites.includes(GAME_RULES),
            "{path} must not select {GAME_RULES}: {:?}",
            sel.suites
        );
    }

    for path in [
        "crates/thrum/src/lib.rs",
        "crates/thrum-core/src/lib.rs",
        "crates/thrum-sim2d/src/lib.rs",
        "crates/thrum-controls/src/lib.rs",
        "crates/thrum-derive/src/lib.rs",
    ] {
        let sel = chosen(&[path]);
        assert!(
            sel.steps.runs(Part::Profile2dCheck),
            "{path} must select 2D profile guard check: {:?}",
            sel.steps
        );
        assert!(
            sel.suites.includes(GAME_RULES),
            "{path} must select {GAME_RULES}: {:?}",
            sel.suites
        );
    }

    let skylark = chosen(&["examples/skylark/src/lib.rs"]);
    assert!(
        skylark.steps.runs(Part::Profile2dCheck),
        "examples/skylark must select 2D profile guard check: {:?}",
        skylark.steps
    );
}

#[test]
fn a_list_the_runner_reads_selects_the_runner() {
    for config in [".config/shared-gpu-checks.tsv", ".config/long-tests.txt"] {
        let packages = chosen(&[config]).packages.expect(config);
        assert!(packages.contains("xtask"), "{config}");
    }
    // A dependency's own dev-dependencies are not a test's inputs.
    let sea = package_inputs(checkout(), "thrum-sea").packages;
    assert!(sea.contains("thrum-render"));
    assert!(!sea.contains("thrum-cook"));
}

#[test]
fn windows_type_check_runs_on_macos_when_the_change_compiles_rust() {
    assert!(windows_type_check_runs(true, true));
    assert!(!windows_type_check_runs(true, false));
    assert!(!windows_type_check_runs(false, true));
    assert!(!windows_type_check_runs(false, false));
    // This tool's tests run on the Mac, where a Rust change selects it and a docs-only,
    // plans-only or script-only change does not.
    let rust = chosen(&["crates/thrum-core/src/lib.rs"]);
    assert_eq!(
        rust.steps.runs_step_for(Step::CheckWindows, false),
        cfg!(target_os = "macos")
    );
    for path in [
        "docs/plans/ROADMAP.md",
        "docs/CAPTURE.md",
        "scripts/display_host.py",
    ] {
        let selection = chosen(&[path]);
        assert!(!selection.steps.runs(Part::Compile), "{path}");
        assert!(
            !selection.steps.runs_step_for(Step::CheckWindows, false),
            "{path}"
        );
        assert!(
            !selection.steps.runs_step_for(Step::CheckWindows, true),
            "{path}"
        );
    }
}

#[test]
fn check_docs_compiles_the_book_only_for_a_change_to_what_its_examples_read() {
    for input in BOOK_INPUTS {
        assert!(root().join(input).exists(), "{input} is gone");
    }
    let differs = |path: &str| {
        Ok(Change::Differs {
            base: String::new(),
            paths: vec!["docs/CAPTURE.md".to_owned(), path.to_owned()],
        })
    };
    for path in [
        "docs/sdk/effects.md",
        "crates/thrum/src/lib.rs",
        "crates/thrum-derive/src/lib.rs",
        "tools/thrum-cli/templates/platformer/src/rules.rs",
        "scripts/test_sdk_guides.py",
    ] {
        let why = book_changed(&differs(path)).expect(path);
        assert!(why.starts_with(path), "{why}");
    }
    for path in ["docs/SOUND.md", "crates/thrum-core/src/lib.rs", "README.md"] {
        assert_eq!(book_changed(&differs(path)), None, "{path}");
    }
    let equal = Ok(Change::Equal {
        base: String::new(),
    });
    assert_eq!(book_changed(&equal), None);
    let unknown = Err("this checkout has no merge base".to_owned());
    assert!(book_changed(&unknown).is_some());
}
