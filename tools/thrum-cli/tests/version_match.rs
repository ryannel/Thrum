use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

use serde_json::json;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const REVISION: &str = env!("THRUM_TOOL_REVISION");
const COMMANDS: &[&[&str]] = &[
    &["run"],
    &["run", "--web"],
    &["check"],
    &["shot", "frame.png"],
];
static NEXT: AtomicUsize = AtomicUsize::new(0);

#[test]
fn rejects_both_mismatches_before_cook_and_build() {
    if cfg!(windows) {
        return;
    }
    for args in COMMANDS {
        for (version, rev) in [
            (VERSION, "0000000000000000000000000000000000000000"),
            ("9.9.9", REVISION),
        ] {
            let game = Scratch::new(version, rev);
            let before = snapshot(&game.0);
            let result = game.dispatch(args);
            assert!(!result.status.success(), "{args:?}");
            let diagnostic = String::from_utf8_lossy(&result.stderr);
            assert!(
                diagnostic.contains(&format!("tool thrum {VERSION} at {REVISION}")),
                "{diagnostic}"
            );
            assert!(
                diagnostic.contains(&format!("game thrum {version} at {rev}")),
                "{diagnostic}"
            );
            assert!(diagnostic.contains(&format!("cargo install --locked --git https://example.invalid/Thrum --rev {rev} thrum-cli")), "{diagnostic}");
            assert_eq!(snapshot(&game.0), before, "{args:?} wrote a file");
        }
    }
}

#[test]
fn matching_identity_reaches_cook_then_build_for_each_dispatch() {
    if cfg!(windows) {
        return;
    }
    for args in COMMANDS {
        let game = Scratch::new(VERSION, REVISION);
        let result = game.dispatch(args);
        assert!(
            game.0.join("target/sdk/game/store/HEAD").is_file(),
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(
            game.0.join("started-build").is_file(),
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[test]
fn older_store_is_discarded_before_cooking() {
    if cfg!(windows) {
        return;
    }
    let game = Scratch::new(VERSION, REVISION);
    let store = game.0.join("target/sdk/game/store");
    let first = game.dispatch(&["check"]);
    assert!(
        store.join("HEAD").is_file(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let bytes = fs::read(store.join("HEAD")).expect("fresh HEAD");
    let mut previous = bytes.clone();
    previous[8..12].copy_from_slice(&0_u32.to_le_bytes());
    fs::write(store.join("HEAD"), previous).expect("old HEAD");
    fs::write(store.join("stale-product"), b"must not be carried").expect("stale file");
    let outcome = game.dispatch(&["check"]);
    assert!(
        !store.join("stale-product").exists(),
        "old store was reused: {}",
        String::from_utf8_lossy(&outcome.stderr)
    );
    assert_eq!(
        fs::read(store.join("HEAD")).expect("recooked HEAD")[8..12],
        bytes[8..12]
    );
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(version: &str, rev: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "thrum-dispatch-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).expect("fixture root");
        let game = Self(root.canonicalize().expect("canonical fixture root"));
        for folder in ["src", "target", "bin", "assets/ship"] {
            fs::create_dir_all(game.0.join(folder)).expect("fixture directory");
        }
        game.write(
            "Cargo.toml",
            b"[package]\nname=\"game\"\nversion=\"0.0.0\"\n",
        );
        game.write("src/lib.rs", b"mod rules {}\n");
        game.write("src/art.rs", include_bytes!("../templates/2d/art.rs.in"));
        game.write(
            "assets/ship/ship.sheet.ron",
            include_bytes!("../templates/2d/assets/ship/ship.sheet.ron"),
        );
        game.write(
            "assets/ship/ship.png",
            include_bytes!("../templates/2d/assets/ship/ship.png"),
        );
        game.write("target/keep", b"original build contents");
        game.write("Cargo.lock", b"original lock contents");
        let engine = format!("git+https://example.invalid/Thrum?rev={rev}#{rev}");
        let metadata = json!({
            "packages": [
                {"id": "game", "name": "game", "manifest_path": game.0.join("Cargo.toml"),
                    "targets": [{"name": "game", "kind": ["lib"], "src_path": game.0.join("src/lib.rs")}]},
                {"id": "engine", "name": "thrum", "version": version, "source": engine}
            ],
            "target_directory": game.0.join("target"),
            "resolve": {"nodes": [{"id": "game", "deps": [{"name": "thrum", "pkg": "engine"}]}]}
        });
        game.write("metadata.json", metadata.to_string().as_bytes());
        game.executable("cargo", b"#!/bin/sh\nif [ \"$1\" = metadata ]; then /bin/cat \"$THRUM_FIXTURE/metadata.json\"; else : > \"$THRUM_FIXTURE/started-build\"; exit 29; fi\n");
        game.executable("rustc", b"#!/bin/sh\necho \"$THRUM_FIXTURE\"\n");
        game.executable("wasm-bindgen", b"#!/bin/sh\nexit 0\n");
        game
    }

    fn write(&self, name: &str, data: &[u8]) {
        fs::write(self.0.join(name), data).expect("write fixture");
    }

    fn executable(&self, name: &str, data: &[u8]) {
        let name = format!("bin/{name}");
        self.write(&name, data);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(self.0.join(name), fs::Permissions::from_mode(0o755))
                .expect("test command is executable");
        }
    }

    fn dispatch(&self, args: &[&str]) -> Output {
        let root = &self.0;
        Command::new(env!("CARGO_BIN_EXE_thrum"))
            .args(args)
            .current_dir(root)
            .env("THRUM_FIXTURE", root)
            .env("PATH", root.join("bin"))
            .output()
            .expect("run installed entry")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut contents = Vec::new();
    for item in fs::read_dir(root).expect("read test tree") {
        let path = item.expect("test file").path();
        if path.is_dir() {
            contents.extend(snapshot(&path));
        } else {
            contents.push((path.clone(), fs::read(path).expect("fixture bytes")));
        }
    }
    contents.sort_unstable();
    contents
}
