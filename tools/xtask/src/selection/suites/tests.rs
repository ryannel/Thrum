use super::*;
use crate::selection::Package;

#[test]
fn suite_inputs_follow_imports_and_spelled_filenames_with_transitive_declared_links() {
    let dir = std::env::temp_dir().join(format!("xtask-script-inputs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let result = script_input_fixture(&dir, false);
    let fallback = script_input_fixture(&dir, true);
    std::fs::remove_dir_all(&dir).unwrap();
    let dependencies = result.unwrap();
    assert_eq!(dependencies, fallback.unwrap());
    let root = "scripts/test_suite.py";
    let paths = dependencies[root].as_ref().unwrap();
    assert_eq!(
        paths.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "scripts/declared.py",
            "scripts/declared_child.sh",
            "scripts/deleted.py",
            "scripts/dotted/__init__.py",
            "scripts/dotted/reader.py",
            "scripts/dotted/sibling.py",
            "scripts/from_import.py",
            "scripts/mentioned.py",
            "scripts/plain.py",
            root,
        ]
    );
    assert_eq!(dependencies["scripts/broken.py"], None);
}

fn script_input_fixture(dir: &Path, punctuation: bool) -> Result<Dependencies, Box<dyn Error>> {
    let source = [
        (
            "scripts/test_suite.py",
            r#"import plain
import dotted.reader as entry
from scripts import from_import
# The scratch fixture writes mentioned.py.
Path("scratch").joinpath("deleted.py")
Path("scripts") / ("assembled" + ".py")
importlib.import_module("loaded")
assert "not_more.py and more.py.bak and .more.py and more.py..bak" in message
"#,
        ),
        ("scripts/plain.py", "import test_suite"),
        ("scripts/dotted/__init__.py", ""),
        ("scripts/dotted/reader.py", "from . import sibling"),
        ("scripts/dotted/sibling.py", ""),
        ("scripts/from_import.py", ""),
        ("scripts/mentioned.py", ""),
        ("scripts/deleted.py", ""),
        ("scripts/assembled.py", ""),
        ("scripts/loaded.py", ""),
        ("scripts/more.py", ""),
        ("scripts/declared.py", "# declared_child.sh"),
        ("scripts/declared_child.sh", ""),
        ("scripts/broken.py", "import ("),
    ];
    let mut candidates = BTreeSet::new();
    for (path, contents) in source {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(file, contents)?;
        candidates.insert(path.to_owned());
    }
    if punctuation {
        candidates.insert("scripts/name with spaces.py".to_owned());
    }
    std::fs::remove_file(dir.join("scripts/deleted.py"))?;
    read_dependencies(
        dir,
        &candidates,
        &["scripts/test_suite.py".into(), "scripts/broken.py".into()],
        &[("scripts/dotted/sibling.py", &["scripts/declared.py"])],
    )
}

#[test]
fn game_rules_selects_the_clippy_profile_and_rustc_wrapper() {
    let (_, inputs) = DECLARED_INPUTS
        .iter()
        .find(|(suite, _)| *suite == crate::GAME_RULES_SUITE)
        .unwrap();
    // The test only needs the declaration, not Cargo metadata or a checkout.
    let graph = Graph {
        packages: vec![Package::simple("thrum-engine", "crates/thrum", &[])],
    };
    assert!(inputs.touched(&graph, &[".config/sim2d-profile/clippy.toml".into()]));
    assert!(!inputs.touched(&graph, &[".config/sim2d-profile/other.toml".into()]));
    assert!(inputs.touched(&graph, &["tools/thrum-cli/support/rules-rustc.rs".into()]));
    assert!(inputs.touched(&graph, &["tools/thrum-cli/support/rules-rustdoc.rs".into()]));
    assert!(!inputs.touched(&graph, &["tools/thrum-cli/support/other.rs".into()]));
}

#[test]
fn declared_suite_package_input_uses_forward_dependencies_not_dependants() {
    let package = |name: &str, dependencies: &[&str]| {
        Package::simple(name, format!("crates/{name}"), dependencies)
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
        packages: &[PackageSpec {
            package: "game",
            default_features: true,
            features: &[],
        }],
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
