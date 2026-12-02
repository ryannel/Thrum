use super::*;
use crate::selection::Package;

#[test]
fn suite_reaches_transitive_imports_and_invoked_scripts_but_not_unrelated_names() {
    let candidates = [
        "scripts/helper.py",
        "scripts/runner.py",
        "scripts/nested/tool.mjs",
        "scripts/nested/shared.mjs",
        "scripts/tool_extra.py",
    ]
    .map(str::to_owned)
    .into();
    let names = script_names(&candidates);
    let source = BTreeMap::from([
        ("scripts/test_suite.py", "from scripts.helper import method"),
        (
            "scripts/helper.py",
            "import runner; ignore = 'not-tool_extra.py'",
        ),
        (
            "scripts/runner.py",
            "import helper\n cmd = ['node', 'scripts/nested/tool.mjs']",
        ),
        (
            "scripts/nested/tool.mjs",
            "import {value} from './shared.mjs'",
        ),
        ("scripts/nested/shared.mjs", ""),
    ]);
    let mut cache = BTreeMap::new();
    for (changed, expected) in [
        ("scripts/test_suite.py", true),
        ("scripts/helper.py", true),
        ("scripts/nested/shared.mjs", true),
        ("scripts/tool_extra.py", false),
        ("tests/fixtures/new/example", false),
    ] {
        assert_eq!(
            reaches_change(
                "scripts/test_suite.py",
                &BTreeSet::from([changed]),
                &mut cache,
                |path| { source.get(path).map(|src| references(src, &names)) }
            ),
            expected,
            "{changed}"
        );
    }
    // A deleted helper stays in the inventory from the changed paths and counts as touched.
    assert!(reaches_change(
        "scripts/test_suite.py",
        &BTreeSet::from(["scripts/helper.py"]),
        &mut BTreeMap::new(),
        |path| (path == "scripts/test_suite.py").then(|| references(source[path], &names)),
    ));
}

#[test]
fn declared_suite_package_input_uses_forward_dependencies_not_dependants() {
    let package = |name: &str, dependencies: &[&str]| Package {
        name: name.into(),
        folder: format!("crates/{name}"),
        dependencies: dependencies.iter().map(|name| (*name).into()).collect(),
    };
    let graph = Graph {
        packages: vec![
            package("game", &["kit"]),
            package("kit", &["core"]),
            package("core", &[]),
            package("other", &["game"]),
        ],
    };
    let inputs = Inputs {
        paths: &["tests/fixtures/input/"],
        packages: &["game"],
    };
    for (path, expected) in [
        ("tests/fixtures/input/test.bin", true),
        ("tests/fixtures/input-peer/test.bin", false),
        ("crates/game/tests/it.rs", true),
        ("crates/core/src/lib.rs", true),
        ("crates/other/src/lib.rs", false),
    ] {
        assert_eq!(
            inputs.touched(&graph, &[path.to_owned()]),
            expected,
            "{path}"
        );
    }
}
