//! The step selection on this checkout's own graph, guards and suites: each case is a change of
//! the paths given, as `./dev selection --paths` reads them.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use super::{BOOK_INPUTS, Part, Selection, book_changed, windows_type_check_runs};
use crate::{
    check_schedule::Step,
    selection::{Change, CheckSelection, Graph, SHARED_INPUTS, suites},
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
    CheckSelection::with_graph(&root(), checkout(), &paths, "a test change", || {
        suites::script_closures(&root(), &paths, &CheckSelection::script_roots())
            .map_err(|error| error.to_string())
    })
}

fn parts(selection: &CheckSelection) -> Vec<Part> {
    Part::ALL
        .into_iter()
        .filter(|part| selection.steps.runs(*part))
        .collect()
}

const ALWAYS: [Step; 3] = [Step::ExactBaseline, Step::RepoGuards, Step::UndeclaredReads];
const COMPILING: [Step; 6] = [
    Step::ClippyWorkspace,
    Step::ClippyWasm,
    Step::CheckWindows,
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
    // The shape fixture reads live DONE records, never the prose or log.
    let done = chosen(&["docs/plans/GATE-TIME/DONE.json"]);
    for suite in [
        "test_repo_check.py",
        "test_shape_rules.py",
        "test_shape_ratchet.py",
    ] {
        assert!(!selection.suites.includes(suite));
        assert_eq!(done.suites.includes(suite), suite == "test_shape_rules.py");
    }
    // The external rules suite is main's; the doc tests run in both tiers (GATE-TIME WP51).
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
    let selection = CheckSelection::for_checkout(&dir).expect("no pass entry outside Git");
    std::fs::remove_dir_all(&dir).unwrap();
    assert_every_step(&selection);
}

#[test]
fn step_selection_reads_the_registered_rule_packages() {
    let text = "[packages.a]\nmanifest = \"a/Cargo.toml\"\nrule_package = true # yes\n\n\
                [packages.b]\nrule_package = false\n[packages.c]\nrule_package=true\n[other]\nrule_package = true\n";
    assert_eq!(super::rule_packages(text), ["a", "c"]);
}

fn assert_dev_dep_reach(graph: &Graph) {
    use crate::selection::{Selection as RustSelection, package_inputs};

    let rust_packages = |path: &str| -> Vec<String> {
        match chosen(&[path]).rust {
            RustSelection::Packages(pkgs) => pkgs.into_keys().collect(),
            RustSelection::Whole(why) => {
                panic!("expected narrowed package selection for {path}, got whole: {why}")
            }
        }
    };

    for path in [
        "crates/thrum-cook/src/lib.rs",
        "crates/thrum-asset-gpu/src/lib.rs",
    ] {
        let pkgs = rust_packages(path);
        for excluded in [
            "thrum-core",
            "thrum-sim2d",
            "thrum-audio",
            "thrum-transport",
        ] {
            assert!(
                !pkgs.iter().any(|p| p == excluded),
                "{path} must not select {excluded}; selected {pkgs:?}"
            );
        }
    }

    // A coarse bound on top of the named exclusions below: each kit example built on `thrum`
    // and each crate whose tests use `thrum-test-support` is a dependant of thrum-render and
    // adds one (46 with LIGHT-BAKING WP1's thrum-lightbake and PLAY-REVIEW WP1's thrum-review,
    // which depends on thrum-engine with default-features = false). The exclusions carry the
    // narrowing; this catches a selection gone whole.
    let render_pkgs = rust_packages("crates/thrum-render/src/atmosphere/model.rs");
    assert!(
        render_pkgs.len() < 50,
        "thrum-render should select fewer than 50 packages, got {}: {render_pkgs:?}",
        render_pkgs.len()
    );
    for excluded in [
        "thrum-network",
        "thrum-matches",
        "thrum-nav",
        "thrum-npc",
        "thrum-sim3d",
    ] {
        assert!(
            !render_pkgs.iter().any(|p| p == excluded),
            "thrum-render must not select {excluded}; selected {render_pkgs:?}"
        );
    }

    let sea_inputs = package_inputs(graph, "thrum-sea");
    assert!(
        sea_inputs.packages.contains("thrum-render"),
        "thrum-sea must include thrum-render"
    );
    assert!(
        !sea_inputs.packages.contains("thrum-cook"),
        "thrum-sea must not cross thrum-render's dev-dep on thrum-cook"
    );
}

fn assert_feature_scoped_guards() {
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

fn assert_config_tier_lists() {
    use crate::selection::{Selection as RustSelection, long_tests_feature_packages};

    for config in [
        ".config/draw-probe-tests.txt",
        ".config/shared-gpu-checks.tsv",
        ".config/long-tests.txt",
    ] {
        assert!(
            !SHARED_INPUTS.iter().any(|(name, _)| *name == config),
            "{config} must not be in SHARED_INPUTS"
        );
        let sel = chosen(&[config]);
        let RustSelection::Packages(pkgs) = &sel.rust else {
            panic!("{config} must not trigger Selection::Whole: {:?}", sel.rust);
        };
        assert!(pkgs.contains_key("xtask"), "{config} must select xtask");
        assert!(
            sel.suites.includes("test_gpu_tests_schedule.py"),
            "{config} must select test_gpu_tests_schedule.py"
        );
    }

    let long_tests_text =
        std::fs::read_to_string(root().join(".config/long-tests.txt")).expect("read long-tests");
    let expected_feature_pkgs = long_tests_feature_packages(&long_tests_text);
    assert!(!expected_feature_pkgs.is_empty());
    let long_sel = chosen(&[".config/long-tests.txt"]);
    let RustSelection::Packages(long_pkgs) = &long_sel.rust else {
        panic!(".config/long-tests.txt must not trigger Selection::Whole");
    };
    for pkg in &expected_feature_pkgs {
        assert!(
            long_pkgs.contains_key(pkg),
            ".config/long-tests.txt must select feature-line package {pkg}; got {long_pkgs:?}"
        );
    }
    assert!(
        long_sel.suites.includes("test_repo_check.py"),
        ".config/long-tests.txt must select test_repo_check.py"
    );
}

fn assert_proof_reuse_narrow_reach() {
    use crate::device_tests::{
        CaseOutcome, CaseVerdict, DispatchManifest, TestCase,
        proof::{ProofTiming, check_proof_record, write_proof_record},
    };
    use std::{collections::BTreeMap, process::Command};

    // Minimal graph with the exact workspace dev-dep shape: thrum-sea -> thrum-render ->dev thrum-cook.
    let metadata = r#"{"workspace_root": "/w", "packages": [
        {"name": "thrum-cook", "manifest_path": "/w/crates/thrum-cook/Cargo.toml", "dependencies": []},
        {"name": "thrum-render", "manifest_path": "/w/crates/thrum-render/Cargo.toml", "dependencies": [
            {"name": "thrum-cook", "kind": "dev", "path": "/w/crates/thrum-cook"}
        ]},
        {"name": "thrum-sea", "manifest_path": "/w/crates/thrum-sea/Cargo.toml", "dependencies": [
            {"name": "thrum-render", "kind": null, "path": "/w/crates/thrum-render"}
        ]}
    ]}"#;
    let graph = Graph::from_metadata(metadata).unwrap();

    let temp =
        std::env::temp_dir().join(format!("thrum-narrow-merge-reach-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&temp));
    for rel in [
        "crates/thrum-sea/src",
        "crates/thrum-render/src",
        "crates/thrum-cook/src",
        ".config",
    ] {
        std::fs::create_dir_all(temp.join(rel)).unwrap();
    }
    for (rel, body) in [
        ("crates/thrum-sea/src/lib.rs", "pub fn sea() {}\n"),
        ("crates/thrum-render/src/lib.rs", "pub fn render() {}\n"),
        ("crates/thrum-cook/src/lib.rs", "pub fn cook() {}\n"),
        (".config/device-tests.tsv", "v1\n"),
        (".config/draw-probe-tests.txt", "v1\n"),
        (".config/shared-gpu-checks.tsv", "v1\n"),
        (".config/long-tests.txt", "v1\n"),
    ] {
        std::fs::write(temp.join(rel), body).unwrap();
    }
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .arg("-C")
            .arg(&temp)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?} failed");
    };
    git(&["init", "-q"]);
    git(&["config", "user.name", "Test"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "initial"]);

    let case = TestCase {
        binary: "thrum-sea::it".into(),
        name: "draws_sea".into(),
    };
    let manifest = DispatchManifest {
        scope: "changed".into(),
        short_mode: false,
        packages: Some(BTreeMap::from([("thrum-sea".into(), "touched".into())])),
        short_reasons: BTreeMap::new(),
        workspace: vec![case.clone()],
        draw_probe: vec![],
        ignored_sdk_sprite: vec![],
    };
    let verdicts = vec![CaseVerdict {
        variant: "workspace",
        case,
        outcome: CaseOutcome::Pass,
        seconds: Some(0.1),
    }];
    let timing = ProofTiming {
        admission: 0.0,
        build: 0.2,
        setup: 0.0,
        execution: 0.1,
        wall: 0.3,
    };
    let record_path = temp.join("proof.json");
    write_proof_record(
        &temp,
        &graph,
        &record_path,
        Some("SEA"),
        &["SEA WP1: sea proof".into()],
        &manifest,
        &verdicts,
        timing,
        true,
    )
    .unwrap();

    // Verify all three .config/ tier lists and thrum-render are hashed while thrum-cook is not.
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record_path).unwrap()).unwrap();
    let hashes = saved["input_hashes"].as_object().unwrap();
    for expected in [
        "crates/thrum-sea/src/lib.rs",
        "crates/thrum-render/src/lib.rs",
        ".config/device-tests.tsv",
        ".config/draw-probe-tests.txt",
        ".config/shared-gpu-checks.tsv",
        ".config/long-tests.txt",
    ] {
        assert!(
            hashes.contains_key(expected),
            "proof record must hash {expected}"
        );
    }
    assert!(
        !hashes.contains_key("crates/thrum-cook/src/lib.rs"),
        "proof record for thrum-sea must not hash thrum-cook"
    );

    // Editing thrum-cook keeps thrum-sea's proof reusable.
    std::fs::write(
        temp.join("crates/thrum-cook/src/lib.rs"),
        "pub fn cook() -> u32 { 2 }\n",
    )
    .unwrap();
    assert_eq!(check_proof_record(&temp, &graph, &record_path).unwrap(), 0);

    // Editing thrum-render invalidates thrum-sea's proof.
    std::fs::write(
        temp.join("crates/thrum-render/src/lib.rs"),
        "pub fn render() -> u32 { 1 }\n",
    )
    .unwrap();
    assert_eq!(check_proof_record(&temp, &graph, &record_path).unwrap(), 1);

    drop(std::fs::remove_dir_all(&temp));
}

#[test]
fn narrow_merge_reach_on_workspace_graph_and_proof_reuse() {
    let graph = checkout();
    assert_dev_dep_reach(graph);
    assert_feature_scoped_guards();
    assert_config_tier_lists();
    assert_proof_reuse_narrow_reach();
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
        "docs/plans/GATE-TIME/LOG.md",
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
        "tools/thrum-cli/templates/platformer/rules.rs.in",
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
