use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

use serde_json::json;
use thrum_asset::{AssetError, AssetStore, ContentHash, Head, Profile};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const REVISION: &str = env!("THRUM_TOOL_REVISION");
const COMMANDS: &[&[&str]] = &[
    &["run"],
    &["run", "--web"],
    &["check"],
    &["shot", "frame.png"],
];
static NEXT: AtomicUsize = AtomicUsize::new(0);

// Each command has its own nextest deadline. The check still launches the real
// binary for every case, but one case no longer pays for four command pipelines.
macro_rules! version_match_cases {
    ($module:ident, $($arg:literal),+) => {
        mod $module {
            const ARGS: &[&str] = &[$($arg),+];

            #[test]
            fn refuses_version_and_revision_mismatches_before_cook_and_build() {
                super::rejects_both_mismatches(ARGS);
            }

            #[test]
            fn matching_identity_reaches_cook_then_build() {
                super::matching_identity_reaches_cook_then_build(ARGS);
            }

            #[test]
            fn stale_and_absent_locks_are_resolved_without_writes() {
                super::refuses_stale_and_absent_locks(ARGS);
            }
        }
    };
}

version_match_cases!(run, "run");
version_match_cases!(web, "run", "--web");
version_match_cases!(check, "check");
version_match_cases!(shot, "shot", "frame.png");

fn rejects_both_mismatches(args: &[&str]) {
    if cfg!(windows) {
        return;
    }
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
        assert!(
            diagnostic.contains(&format!(
                "cargo install --locked --git https://example.invalid/Thrum --rev {rev} thrum-cli"
            )),
            "{diagnostic}"
        );
        assert_eq!(snapshot(&game.0), before, "{args:?} wrote a file");
    }
}

fn matching_identity_reaches_cook_then_build(args: &[&str]) {
    if cfg!(windows) {
        return;
    }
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

fn refuses_stale_and_absent_locks(args: &[&str]) {
    if cfg!(windows) {
        return;
    }
    let revision = "0000000000000000000000000000000000000000";
    let game = Scratch::new(VERSION, revision);
    game.write("stale-lock", b"old manifest resolution");
    let before = snapshot(&game.0);
    let refused = game.dispatch(args);
    assert!(!refused.status.success(), "{args:?}");
    let message = String::from_utf8_lossy(&refused.stderr);
    assert!(
        message.contains(&format!("tool thrum {VERSION} at {REVISION}")),
        "{message}"
    );
    assert!(
        message.contains(&format!("game thrum {VERSION} at {revision}")),
        "{message}"
    );
    assert!(
        message.contains(&format!(
            "cargo install --locked --git https://example.invalid/Thrum --rev {revision} thrum-cli"
        )),
        "{message}"
    );
    assert_eq!(snapshot(&game.0), before);
    fs::remove_file(game.0.join("stale-lock")).expect("remove the stale-lock marker");
    let before = snapshot(&game.0);
    let refused = game.dispatch(args);
    assert!(!refused.status.success());
    assert_eq!(refused.stderr, message.as_bytes());
    assert_eq!(snapshot(&game.0), before);
}

#[test]
fn stale_workspace_lock_resolves_inherited_and_sibling_paths_without_writes() {
    workspace_with_sibling(true);
}

#[test]
fn missing_workspace_lock_resolves_inherited_and_sibling_paths_without_writes() {
    workspace_with_sibling(false);
}

fn workspace_with_sibling(stale_lock: bool) {
    if cfg!(windows) {
        return;
    }
    let fixture = Scratch::new(VERSION, REVISION);
    let engine = fixture.0.join("engine");
    let root = fixture.0.join("workspace");
    let game = root.join("games/ship");
    let helper = root.join("helper");
    let sibling = fixture.0.join("ship-rules");
    // The only non-path dependency is the local Git fixture. Use its own
    // Cargo cache so an unrelated install cannot serialize these dispatches.
    let cargo_home = fixture.0.join("cargo-home");
    for package in [&engine, &game, &helper, &sibling] {
        fs::create_dir_all(package.join("src")).expect("create fixture package");
        fs::write(package.join("src/lib.rs"), "").expect("write fixture library");
    }
    fs::write(
        engine.join("Cargo.toml"),
        "[package]\nname = \"thrum\"\nversion = \"9.9.9\"\n",
    )
    .expect("write engine manifest");
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "user.name=Thrum",
                "-c",
                "user.email=fixture@example.invalid",
            ])
            .args(args)
            .current_dir(&engine)
            .output()
            .expect("run fixture Git command");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .expect("Git writes a text ref")
            .trim()
            .to_owned()
    };
    git(&["init"]);
    git(&["add", "."]);
    git(&["commit", "-m", "original thrum"]);
    let original = git(&["rev-parse", "HEAD"]);
    git(&["commit", "--allow-empty", "-m", "repinned thrum"]);
    let repinned = git(&["rev-parse", "HEAD"]);
    fs::write(
        game.join("Cargo.toml"),
        r#"
[package]
name = "ship"
version.workspace = true
edition.workspace = true
[dependencies]
thrum.workspace = true
helper.workspace = true
ship-rules = { path = "../../../ship-rules" }
"#,
    )
    .expect("write game manifest");
    fs::write(
        sibling.join("Cargo.toml"),
        r#"
[package]
name = "ship-rules"
version = "0.1.0"
edition = "2024"
[package.metadata.thrum]
rules = true
"#,
    )
    .expect("write sibling rules manifest");
    fs::write(
        helper.join("Cargo.toml"),
        r#"
[package]
name = "helper"
version.workspace = true
edition.workspace = true
"#,
    )
    .expect("write inherited helper manifest");
    let url = format!("file://{}", engine.display());
    let workspace_manifest = |revision: &str| {
        format!(
            r#"
[workspace]
members = ["games/*", "helper"]
resolver = "3"
[workspace.package]
version = "0.1.0"
edition = "2024"
[workspace.dependencies]
thrum = {{ git = "{url}", rev = "{revision}" }}
helper = {{ path = "helper" }}
"#
        )
    };
    fs::write(root.join("Cargo.toml"), workspace_manifest(&original))
        .expect("write original workspace pins");
    fs::create_dir(root.join("target")).expect("create original build directory");
    fs::write(root.join("target/keep"), "original build files")
        .expect("write original build files");
    let update = Command::new("cargo")
        .args(["generate-lockfile"])
        .current_dir(&game)
        .env("CARGO_HOME", &cargo_home)
        .output()
        .expect("resolve the original workspace");
    assert!(
        update.status.success(),
        "{}",
        String::from_utf8_lossy(&update.stderr)
    );
    fs::write(root.join("Cargo.toml"), workspace_manifest(&repinned))
        .expect("write updated workspace pins");
    if !stale_lock {
        fs::remove_file(root.join("Cargo.lock"))
            .expect("remove original lock for absent-lock case");
    }
    let before = (snapshot(&root), snapshot(&sibling));
    for args in COMMANDS {
        let refused = Command::new(env!("CARGO_BIN_EXE_thrum"))
            .args(*args)
            .current_dir(&game)
            .env("CARGO_HOME", &cargo_home)
            .env("CARGO_TARGET_DIR", root.join("target"))
            .output()
            .expect("run installed dispatch against the workspace");
        let message = String::from_utf8_lossy(&refused.stderr);
        assert!(!refused.status.success(), "{args:?}");
        assert!(
            message.contains(&format!("tool thrum {VERSION} at {REVISION}")),
            "{message}"
        );
        assert!(
            message.contains(&format!("game thrum 9.9.9 at {repinned}")),
            "{message}"
        );
        assert!(
            message.contains(&format!(
                "cargo install --locked --git {url} --rev {repinned} thrum-cli"
            )),
            "{message}"
        );
        assert!(
            (snapshot(&root), snapshot(&sibling)) == before,
            "{args:?} wrote game, workspace or rules files"
        );
    }
}

#[test]
fn older_store_is_discarded_before_cooking() {
    if cfg!(windows) {
        return;
    }
    let game = Scratch::new(VERSION, REVISION);
    let path = game.0.join("target/sdk/game/store");
    fs::create_dir_all(&path).expect("create the old store");
    let mut previous = Head {
        epoch: 1,
        generation: 1,
        manifest: ContentHash::of(b"old manifest"),
    }
    .encode();
    previous[8..12].copy_from_slice(&0_u32.to_le_bytes());
    assert!(matches!(
        Head::decode(&previous),
        Err(AssetError::UnsupportedVersion(0))
    ));
    fs::write(path.join("HEAD"), previous).expect("old HEAD");
    fs::write(path.join("stale-product"), b"must not be carried").expect("stale file");
    let outcome = game.dispatch(&["check"]);
    assert!(
        !path.join("stale-product").exists(),
        "old store was reused: {}",
        String::from_utf8_lossy(&outcome.stderr)
    );
    let store = AssetStore::new(&path);
    let head = store
        .read_head()
        .expect("current format")
        .expect("recooked HEAD");
    let manifest = store.load_manifest(&head).expect("recooked manifest");
    let product = manifest
        .entries()
        .find(|entry| entry.name.starts_with("__sdk_sheets/"))
        .map(|entry| entry.name)
        .expect("recooked SDK sheet group");
    assert!(manifest.resolve(product, &[Profile::Portable]).is_some());
}

pub(super) struct Scratch(pub(super) PathBuf);

impl Scratch {
    pub(super) fn new(version: &str, rev: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "thrum-dispatch-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).expect("fixture root");
        let game = Self(root.canonicalize().expect("canonical fixture root"));
        for folder in ["src", "target", "assets/ship"] {
            fs::create_dir_all(game.0.join(folder)).expect("fixture directory");
        }
        game.write(
            "Cargo.toml",
            b"[package]\nname=\"game\"\nversion=\"0.0.0\"\n",
        );
        game.write("src/lib.rs", b"mod rules {}\n");
        game.write("src/art.rs", include_bytes!("../templates/2d/src/art.rs"));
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
        // The checkout Cargo made of the engine, with as much as the tool asks it for.
        let checkout = game.0.join("engine");
        for (file, text) in [
            (".cargo-ok", ""),
            ("crates/thrum/Cargo.toml", ""),
            ("crates/sdk/Cargo.toml", ""),
            ("crates/thrum-audio/web/audio.mjs", ""),
            ("crates/thrum-audio/web/port.mjs", ""),
            ("crates/thrum-audio/web/worklet.mjs", ""),
            (
                "Cargo.lock",
                "[[package]]\nname = \"wasm-bindgen\"\nversion = \"0.2.130\"\n",
            ),
        ] {
            let file = checkout.join(file);
            fs::create_dir_all(file.parent().expect("a folder")).expect("the engine's folders");
            fs::write(file, text).expect("the engine's files");
        }
        let engine = format!("git+https://example.invalid/Thrum?rev={rev}#{rev}");
        let metadata = json!({
            "packages": [
                {"id": "game", "name": "game", "manifest_path": game.0.join("Cargo.toml"),
                    "targets": [{"name": "game", "kind": ["lib"], "src_path": game.0.join("src/lib.rs")}]},
                {"id": "engine", "name": "thrum", "version": version, "source": engine,
                    "manifest_path": checkout.join("crates/sdk/Cargo.toml")},
            ],
            "target_directory": game.0.join("target"),
            "resolve": {"nodes": [
                {"id": "game", "deps": [{"name": "thrum", "pkg": "engine"}]},
                {"id": "engine", "deps": []}
            ]}
        });
        game.write("metadata.json", format!("{metadata}\n").as_bytes());
        let relocated = metadata
            .to_string()
            .replace(&game.0.display().to_string(), "@@game@@");
        let (prefix, rest) = relocated
            .split_once("@@game@@")
            .expect("game path in metadata");
        // Only the package root must match the directory issuing the dry resolve.
        assert!(prefix.ends_with("\"manifest_path\":\""));
        game.write("metadata-prefix", format!("{prefix}\n").as_bytes());
        game.write(
            "metadata-suffix",
            format!(
                "{}\n",
                rest.replace("@@game@@", &game.0.display().to_string())
            )
            .as_bytes(),
        );
        game
    }

    fn write(&self, name: &str, data: &[u8]) {
        fs::write(self.0.join(name), data).expect("write fixture");
    }

    fn dispatch(&self, args: &[&str]) -> Output {
        let root = &self.0;
        // Reuse the same executables in every case. Launching a file created in
        // each scratch game stalls in the macOS loader under concurrent load.
        let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bin");
        Command::new(env!("CARGO_BIN_EXE_thrum"))
            .args(args)
            .current_dir(root)
            .env("THRUM_FIXTURE", root)
            .env("THRUM_HOME", root.join("thrum-home"))
            .env("PATH", &bin)
            .env("RUSTC", bin.join("rustc"))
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
