use std::fs;

use serde_json::{Value, json};

use super::{Crates, Known, Path, Set, described, game_beside};

/// A folder that goes with the test.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("thrum-editor-{name}-{}", std::process::id()));
        let _old = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("deps")).unwrap();
        Self(folder)
    }

    fn file(&self, name: &str, text: &str) -> String {
        let file = self.0.join(name);
        fs::write(&file, text).unwrap();
        file.to_str().unwrap().to_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_engine_is_described_where_its_source_is() {
    let folder = Folder::new("engine");
    folder.file("deps/libthrum_derive-00aa.dylib", "");
    folder.file(
        "set.txt",
        "macros thrum_derive\ncrate thrum_core|2024|crates/thrum-core/src/lib.rs||\ncrate thrum_derive|2024|crates/thrum-derive/src/lib.rs||\ncrate thrum_engine|2024|crates/thrum/src/lib.rs|dev,play|thrum_core,thrum_derive\n",
    );
    let set = Set {
        folder: folder.0.clone(),
        mark: "0a".to_owned(),
    };
    let mut crates = Crates::default();
    crates.engine(Path::new("/engine"), &set, "aarch64-apple-darwin");
    let [_, macros, engine] = &crates.rows[..] else {
        panic!("{:?}", crates.rows)
    };
    assert_eq!(engine["root_module"], "/engine/crates/thrum/src/lib.rs");
    let cfg = ["feature=\"dev\"", "feature=\"play\"", "rust_analyzer"];
    assert_eq!(engine["cfg"], json!(cfg));
    let uses = json!([{"crate": 0, "name": "thrum_core"}, {"crate": 1, "name": "thrum_derive"}]);
    assert_eq!(engine["deps"], uses);
    // An editor runs the macros from the library the set has.
    let library = folder.0.join("deps/libthrum_derive-00aa.dylib");
    assert_eq!(macros["proc_macro_dylib_path"], json!(library));
}

/// What a build says of a crate's macros, and of what its build script told the compiler.
fn built(library: &str, out: &str) -> [Value; 2] {
    [
        json!({"reason": "compiler-artifact", "package_id": "marks",
            "target": {"kind": ["proc-macro"]}, "filenames": [library]}),
        json!({"reason": "build-script-executed", "package_id": "marks",
            "out_dir": out, "cfgs": ["fast"], "env": [["TABLE", "sine"]]}),
    ]
}

#[test]
fn what_a_build_said_stays_while_its_files_do() {
    let folder = Folder::new("known");
    let first = folder.file("libmarks-1.dylib", "");
    let second = folder.file("libmarks-2.dylib", "");
    let out = folder.0.to_str().unwrap();
    let mut known = Known::read(json!({"graph": "g", "crates": {"marks": {}}}));
    known.learn(&built(&first, out));
    // Another command builds in a folder of its own, and an editor is not started again for that.
    known.learn(&built(&second, "/elsewhere"));
    let marks = &known.crates["marks"];
    assert_eq!(
        (&marks["macros"], &marks["out"]),
        (&json!(first), &json!(out))
    );
    fs::remove_file(&first).unwrap();
    known.learn(&built(&second, "/elsewhere"));
    assert_eq!(known.crates["marks"]["macros"], json!(second));
    // Somebody else's crate in the same build is no part of this game.
    assert_eq!(known.crates.len(), 1);
}

#[test]
fn a_crate_is_described_as_cargo_compiles_it() {
    let package =
        json!({"name": "marks", "version": "1.2.3-beta", "manifest_path": "/marks/Cargo.toml"});
    let target = json!({"name": "marks-lib", "src_path": "/marks/src/lib.rs", "edition": "2021",
        "kind": ["lib"]});
    let node = json!({"features": ["std"]});
    let known = json!({"out": "/out", "cfg": ["fast"], "env": [["TABLE", "sine"]]});
    let row = |member| described(&node, &package, &target, (member, &[], "host"), &known);
    let used = row(false);
    assert_eq!(
        used["cfg"],
        json!(["feature=\"std\"", "debug_assertions", "fast"])
    );
    let env = &used["env"];
    assert_eq!(env["CARGO_CRATE_NAME"], "marks_lib");
    assert_eq!(
        (&env["TABLE"], &env["OUT_DIR"]),
        (&json!("sine"), &json!("/out"))
    );
    assert_eq!(env["CARGO_PKG_VERSION_PATCH"], "3");
    assert_eq!(used["source"]["include_dirs"], json!(["/marks", "/out"]));
    // An editor checks a crate of the game at each save, tests its tests, and tells the engine's
    // macros that it reads.
    let own = row(true);
    assert_eq!(own["build"]["label"], "marks");
    assert_eq!(own["env"]["THRUM_EDITOR"], "1");
    assert!(own["cfg"].as_array().unwrap().contains(&json!("test")));
    assert!(used.get("build").is_none() && used["env"].get("THRUM_EDITOR").is_none());
}

#[test]
fn a_workspace_is_checked_by_a_package_that_uses_the_engine() {
    let package = |name: &str, uses: Value| {
        let manifest = format!("/game/{name}/Cargo.toml");
        json!({"name": name, "manifest_path": manifest, "dependencies": uses})
    };
    let engine = json!({"name": "thrum", "optional": false});
    let bridge = json!({"name": "thrum", "optional": true});
    let workspace = json!({"packages": [
        package("tables", json!([{"name": "serde", "optional": false}])),
        package("shapes", json!([bridge])),
        package("coast", json!([engine])),
        package("harbour", json!([engine])),
    ]});
    let game = |directory: &str, saved| {
        let game = game_beside(&workspace, Path::new(directory), saved);
        game.and_then(Path::to_str)
    };
    // From the workspace's own folder, which here is no package.
    assert_eq!(game("/game", Some("harbour")), Some("/game/harbour"));
    for other in ["tables", "shapes", "renamed"] {
        assert_eq!(game("/game", Some(other)), Some("/game/coast"));
    }
    assert_eq!(game("/game", None), Some("/game/coast"));
    assert_eq!(game("/game/harbour", None), Some("/game/harbour"));
    let alone = json!({"packages": [workspace["packages"][1]]});
    let game = game_beside(&alone, Path::new("/game"), Some("shapes"));
    assert_eq!(game, Some(Path::new("/game/shapes")));
}
