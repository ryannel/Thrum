use super::*;
use crate::selection::Package;

#[test]
fn suite_inputs_follow_imports_and_checkout_paths_not_fixture_mentions() {
    // Use this test binary's own scratch directory, with no Python startup hooks/fixtures.
    let dir = std::env::temp_dir().join(format!("xtask-script-inputs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let result = script_input_fixture(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    let dependencies = result.unwrap();
    let root = "scripts/test_suite.py";
    let paths = dependencies[root].as_ref().unwrap();
    assert_eq!(
        paths.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "scripts/data.toml",
            "scripts/deleted.py",
            "scripts/forwarded.py",
            "scripts/local-copy.py",
            "scripts/nested-copy.py",
            "scripts/nested/__init__.py",
            "scripts/nested/paths.py",
            "scripts/nested/reader.py",
            "scripts/nested/relative.py",
            "scripts/nested/roots.py",
            "scripts/nested/shared.mjs",
            "scripts/nested/tool.mjs",
            "scripts/removed-copy.py",
            "scripts/returned.py",
            "scripts/runner.py",
            root,
        ]
    );
    assert_eq!(dependencies["scripts/broken.py"], None);
}

fn script_input_fixture(dir: &Path) -> Result<Dependencies, Box<dyn Error>> {
    let source = [
        (
            "scripts/test_suite.py",
            r#"import subprocess
from pathlib import Path
import nested.reader as entry
import nested.paths as paths
import nested.roots
from nested.paths import PROJECT as CHECKOUT
from scripts import runner
import deleted
# import unrelated
scratch.write("scripts/ignored.py", "import unrelated")
assert "python3 scripts/ignored.py" in plan
root = Path(temporary)
(root / "scripts/ignored.py").read_text()
Path(__file__).with_name("data.toml").read_text()

def copy():
    project = paths.PROJECT
    (scratch / "scripts/ignored.py").write_bytes((project / "scripts/local-copy.py").read_bytes())
    for leaf in ("removed-copy.py",):
        (CHECKOUT / "scripts" / leaf).read_bytes()
    (nested.roots.ROOT / "scripts/nested-copy.py").read_text()

def scratch_copy(paths):
    project = paths.PROJECT
    (project / "scripts/unrelated.py").read_bytes()

def launch(argv):
    subprocess.run(args=argv)

def program():
    return ["python3", "-B"]

class Consumer:
    def command(self):
        helper = "./scripts/returned.py"
        return program() + [helper, "scripts/ignored.py"]

    def run(self):
        argv = self.command()
        subprocess.Popen(argv)
        launch([*program(), "scripts/forwarded.py"])
        subprocess.run(["python", "-c", "scripts/ignored.py"])
        subprocess.run(["scripts/returned.py", "scripts/ignored.py"])
        subprocess.run(self.scratch(), cwd=scratch)

    def scratch(self):
        return ["python", "scripts/ignored.py"]

    def uncalled(self):
        return ["python", "scripts/unrelated.py"]
"#,
        ),
        ("scripts/nested/__init__.py", ""),
        (
            "scripts/nested/paths.py",
            "from .roots import ROOT as PROJECT",
        ),
        (
            "scripts/nested/roots.py",
            "from pathlib import Path\nROOT = Path(__file__).resolve().parents[2]",
        ),
        ("scripts/nested/reader.py", "from . import relative"),
        ("scripts/nested/relative.py", "from .. import runner"),
        ("scripts/ignored.py", ""),
        ("scripts/local-copy.py", ""),
        ("scripts/nested-copy.py", ""),
        ("scripts/unrelated.py", ""),
        ("scripts/forwarded.py", ""),
        ("scripts/returned.py", ""),
        (
            "scripts/runner.py",
            r#"import subprocess
from pathlib import Path
import nested.reader
ROOT = Path(__file__).resolve().parents[1]
subprocess.run(["node", str(ROOT / "scripts/nested/tool.mjs")], check=True)
subprocess.run(["python", "scripts/ignored.py"], cwd=scratch)
"#,
        ),
        ("scripts/nested/tool.mjs", "export {x} from './shared.mjs';"),
        ("scripts/nested/shared.mjs", ""),
        ("scripts/data.toml", ""),
        ("scripts/broken.py", "import ("),
    ];
    let mut candidates =
        BTreeSet::from(["scripts/deleted.py", "scripts/removed-copy.py"].map(str::to_owned));
    for (path, contents) in source {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(file, contents)?;
        candidates.insert(path.to_owned());
    }
    read_dependencies(
        dir,
        &candidates,
        &["scripts/test_suite.py".into(), "scripts/broken.py".into()],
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
        packages: vec![Package {
            name: "thrum".into(),
            folder: "crates/thrum".into(),
            dependencies: Vec::new(),
        }],
    };
    assert!(inputs.touched(&graph, &[".config/sim2d-profile/clippy.toml".into()]));
    assert!(!inputs.touched(&graph, &[".config/sim2d-profile/other.toml".into()]));
    assert!(inputs.touched(&graph, &["tools/thrum-cli/support/rules-rustc.rs".into()]));
    assert!(!inputs.touched(&graph, &["tools/thrum-cli/support/other.rs".into()]));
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
