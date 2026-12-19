//! `thrum export`'s guards, which refuse before anything builds: a stale asset catalog, a failing
//! rules check and a game that turns the dev link on itself, each naming its fix; and the release
//! closure each of the four exports resolves, which never holds the SDK's `dev` feature.
//!
//! Building, scanning and measuring the four real exports is WP27's proof script, outside the
//! merge tier.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("locate checkout")
}

/// A game linked to this checkout in a folder of its own, removed afterwards.
struct Game(PathBuf);

impl Drop for Game {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

impl Game {
    fn new(case: &str, sdk_features: &str, lib: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("export-guards-{case}-{}", std::process::id()));
        drop(fs::remove_dir_all(&path));
        fs::create_dir_all(path.join("src")).expect("create game folder");
        let game = Self(path.canonicalize().expect("resolve the game folder"));
        let checkout = checkout();
        let quote = |path: PathBuf| serde_json::to_string(&path).expect("quote a path");
        let package = env!("THRUM_SDK_PACKAGE");
        fs::write(
            game.0.join("Cargo.toml"),
            format!(
                r#"[package]
name = "exported"
version = "0.1.0"
edition = "2024"

[workspace]

[features]
default = ["play"]
play = ["thrum/play", "thrum/ui", "thrum/sound"]

[[bin]]
name = "exported"
path = "src/main.rs"

[dependencies]
thrum = {{ package = "{package}", path = {sdk}, default-features = false, features = [{sdk_features}] }}

[patch.crates-io]
wgpu-core = {{ path = {core} }}
wgpu-hal = {{ path = {hal} }}
"#,
                sdk = quote(checkout.join("crates/thrum")),
                core = quote(checkout.join("vendor/wgpu-core-30.0.1")),
                hal = quote(checkout.join("vendor/wgpu-hal-30.0.1")),
            ),
        )
        .expect("write game manifest");
        fs::write(game.0.join("src/lib.rs"), lib).expect("write game library");
        fs::write(
            game.0.join("src/main.rs"),
            "fn main() { exported::game().run(); }\n",
        )
        .expect("write game program");
        // The checkout's own resolution, trimmed to the game offline, so every case resolves the
        // versions the checkout builds.
        fs::copy(checkout.join("Cargo.lock"), game.0.join("Cargo.lock"))
            .expect("seed the game's lockfile");
        let trimmed = game
            .cargo()
            .args(["metadata", "--offline", "--format-version", "1"])
            .output()
            .expect("resolve the game offline");
        assert!(
            trimmed.status.success(),
            "{}",
            String::from_utf8_lossy(&trimmed.stderr)
        );
        game
    }

    fn cargo(&self) -> Command {
        let mut cargo = Command::new("cargo");
        cargo
            .current_dir(&self.0)
            .env("CARGO_TARGET_DIR", self.0.join("target"));
        cargo
    }

    /// `thrum export <target>` from the game's folder, through the checkout's entry point in a
    /// child process, as the tool runs there.
    fn export(&self, target: &str) -> (bool, String) {
        let output = Command::new(std::env::current_exe().expect("locate the test program"))
            .args([
                "--ignored",
                "--exact",
                "export_guards::exported_game",
                "--nocapture",
            ])
            .current_dir(&self.0)
            .env("CARGO_TARGET_DIR", self.0.join("target"))
            .env("THRUM_TEST_EXPORT_TARGET", target)
            .output()
            .expect("run the export");
        assert!(
            !self.0.join("export").exists(),
            "a refused export left a folder"
        );
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    }
}

const GAME: &str = "pub fn game() -> thrum::Game { thrum::Game::new(\"Exported\") }\n";

/// The child process's side of [`Game::export`].
#[test]
#[ignore = "the child process of the export guards"]
fn exported_game() -> ExitCode {
    let Some(target) = std::env::var_os("THRUM_TEST_EXPORT_TARGET") else {
        return ExitCode::SUCCESS;
    };
    let target = target.into_string().expect("a target");
    thrum_cli::entry(
        ["export".to_owned(), target],
        Some(&checkout()),
        &thrum_cli::ProcessEnvironment::from_vars(std::env::vars_os()),
    )
}

/// A one-sample sound, enough for the catalog to list it.
fn sound() -> Vec<u8> {
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&38u32.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&48_000u32.to_le_bytes());
    wav.extend_from_slice(&96_000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&2u32.to_le_bytes());
    wav.extend_from_slice(&0i16.to_le_bytes());
    wav
}

#[test]
fn stale_catalog_refused() {
    let game = Game::new("catalog", "", GAME);
    fs::create_dir_all(game.0.join("assets/sounds")).expect("create sound folder");
    fs::write(game.0.join("assets/sounds/hum.wav"), sound()).expect("write a sound");
    let (exported, error) = game.export("--mac");
    assert!(!exported, "{error}");
    assert!(
        error.contains("thrum export refused") && error.contains("thrum run"),
        "{error}"
    );
}

#[test]
fn failing_rules_check_refused() {
    let game = Game::new(
        "rules",
        "",
        &format!("{GAME}pub static mut SCORE: u32 = 0;\n"),
    );
    let (exported, error) = game.export("--web");
    assert!(!exported, "{error}");
    assert!(
        error.contains("thrum export refused") && error.contains("thrum check"),
        "{error}"
    );
}

#[test]
fn dev_feature_refused() {
    let game = Game::new("dev", "\"multiplayer\", \"dev\"", GAME);
    for target in ["--mac", "--server"] {
        let (exported, error) = game.export(target);
        assert!(!exported, "{target}: {error}");
        assert!(
            error.contains("thrum export refused") && error.contains("Remove `dev`"),
            "{target}: {error}"
        );
    }
}

/// Every export's resolved SDK leaves `dev` off, and the same resolution sees it when a build
/// turns it on, as `thrum run` does.
#[test]
fn release_closure_has_no_dev() {
    let game = Game::new("closure", "\"multiplayer\"", GAME);
    let dev = ["--features".to_owned(), "thrum/dev".to_owned()];
    for target in ["mac", "web", "ios", "server"] {
        let release = thrum_cli::export_features(&game.0, &checkout(), target, &[])
            .unwrap_or_else(|error| panic!("{target}: {error}"));
        assert!(
            release.iter().any(|feature| feature == "multiplayer"),
            "{target}: {release:?}"
        );
        assert!(
            !release.iter().any(|feature| feature == "dev"),
            "{target}: {release:?}"
        );
        let developed = thrum_cli::export_features(&game.0, &checkout(), target, &dev)
            .unwrap_or_else(|error| panic!("{target} with dev: {error}"));
        assert!(
            developed.iter().any(|feature| feature == "dev"),
            "{target} with dev: {developed:?}"
        );
    }
}
