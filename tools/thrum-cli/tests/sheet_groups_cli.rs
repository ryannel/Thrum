//! CLI tests for SDK sprite-sheet grouping and scene-slot reporting (GAME-SDK WP100).

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    sync::atomic::{AtomicUsize, Ordering},
};

use image::{Rgba, RgbaImage};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("locate checkout")
}

struct ScratchGame(PathBuf);

impl ScratchGame {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "thrum-sheet-groups-cli-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        drop(fs::remove_dir_all(&path));
        fs::create_dir_all(path.join("src")).expect("create src");
        fs::create_dir_all(path.join("assets")).expect("create assets");
        let sdk = serde_json::to_string(&checkout().join("crates/thrum")).expect("quote SDK path");
        let package = env!("THRUM_SDK_PACKAGE");
        fs::write(
            path.join("Cargo.toml"),
            format!(
                r#"[workspace]
[package]
name = "sheet-groups-example"
version = "0.1.0"
edition = "2024"

[dependencies]
thrum = {{ package = "{package}", path = {sdk}, default-features = false }}
"#
            ),
        )
        .expect("write Cargo.toml");
        fs::write(path.join("src/rules.rs"), "pub fn tick() {}\n").expect("write src/rules.rs");
        fs::write(
            path.join("src/lib.rs"),
            r#"mod art;
mod rules;
use thrum::Rules;

pub fn game() -> thrum::Game {
    let _ = art::S00;
    thrum::Game::new("SheetGroups")
        .add(thrum::rules_module!(crate::rules))
        .scene(|scene: &mut thrum::Scene| scene.rules(rules::tick))
}
"#,
        )
        .expect("write src/lib.rs");
        Self(path)
    }

    fn write_sheet(&self, name: &str, grid: (u32, u32), cols: u32, ron: &str, seed: u8) {
        let folder = self.0.join("assets").join(name);
        fs::create_dir_all(&folder).expect("create sheet folder");
        let stem = Path::new(name)
            .file_name()
            .and_then(|s| s.to_str())
            .expect("stem");
        fs::write(folder.join(format!("{stem}.sheet.ron")), ron).expect("write sheet.ron");
        let mut img = RgbaImage::new(grid.0 * cols, grid.1);
        for y in 0..grid.1 {
            for x in 0..(grid.0 * cols) {
                img.put_pixel(x, y, Rgba([seed.wrapping_mul(17), 120, 200, 255]));
            }
        }
        img.save(folder.join(format!("{stem}.png")))
            .expect("write sheet png");
    }

    fn write_catalog(&self) -> String {
        let catalog = thrum_cli::asset_catalog(&self.0.join("assets")).expect("build catalog");
        fs::write(self.0.join("src/art.rs"), &catalog).expect("write src/art.rs");
        catalog
    }

    fn generate_lockfile(&self) {
        fs::copy(checkout().join("Cargo.lock"), self.0.join("Cargo.lock"))
            .expect("seed game lockfile");
        let output = Command::new("cargo")
            .args(["metadata", "--offline", "--format-version", "1"])
            .current_dir(&self.0)
            .output()
            .expect("resolve offline");
        assert!(
            output.status.success(),
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn run_thrum(&self, args: &[&str]) -> (bool, String, String) {
        let encoded = serde_json::to_string(args).expect("encode args");
        let out_file = self.0.join("cli-stdout.txt");
        let err_file = self.0.join("cli-stderr.txt");
        drop(fs::remove_file(&out_file));
        drop(fs::remove_file(&err_file));
        let output = Command::new(std::env::current_exe().expect("locate test binary"))
            .args(["--exact", "sheet_groups_cli::cli_child", "--nocapture"])
            .current_dir(&self.0)
            .env("THRUM_TEST_SHEET_GROUPS_ARGS", encoded)
            .env("THRUM_TEST_SHEET_GROUPS_OUT", &out_file)
            .env("THRUM_TEST_SHEET_GROUPS_ERR", &err_file)
            .env("CARGO_TARGET_DIR", checkout().join("target"))
            .env("CARGO_PROFILE_DEV_DEBUG", "0")
            .env("CARGO_INCREMENTAL", "0")
            .output()
            .expect("run thrum child");
        let stdout = fs::read_to_string(&out_file).unwrap_or_default();
        let stderr = fs::read_to_string(&err_file).unwrap_or_default();
        (output.status.success(), stdout, stderr)
    }
}

/// Child-process entry point for [`ScratchGame::run_thrum`]; does nothing when run directly.
#[test]
fn cli_child() -> ExitCode {
    let Some(raw) = std::env::var_os("THRUM_TEST_SHEET_GROUPS_ARGS") else {
        return ExitCode::SUCCESS;
    };
    let args: Vec<String> =
        serde_json::from_str(&raw.into_string().expect("utf8 args")).expect("decode args");
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = thrum_cli::entry_with_table(
        thrum_cli::command_table::CommandTable::default_table(),
        args,
        Some(&checkout()),
        &thrum_cli::ProcessEnvironment::from_vars(std::env::vars_os()),
        &mut stdout,
        &mut stderr,
    );
    if let Some(path) = std::env::var_os("THRUM_TEST_SHEET_GROUPS_OUT") {
        drop(fs::write(path, &stdout));
    }
    if let Some(path) = std::env::var_os("THRUM_TEST_SHEET_GROUPS_ERR") {
        drop(fs::write(path, &stderr));
    }
    code
}

impl Drop for ScratchGame {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn populate_24_sheets(game: &ScratchGame) {
    let sizes = [
        (16, 16),
        (16, 32),
        (64, 64),
        (256, 32),
        (320, 180),
        (16, 16),
    ];
    let origins = ["Center", "BottomCenter", "TopLeft"];
    for i in 0..24 {
        let name = format!("s{i:02}");
        let grid = sizes[i % sizes.len()];
        let origin = origins[i % origins.len()];
        let is_tile = i % 6 == 5;
        let is_clip = !is_tile && i % 4 == 1;
        let (cols, ron) = if is_tile {
            (
                2,
                format!(
                    "Sheet(grid: ({}, {}), unit: 16.0, origin: {origin}, tiles: {{\"brick\": Tile(fill: 0, top: 1)}})\n",
                    grid.0, grid.1
                ),
            )
        } else if is_clip {
            (
                2,
                format!(
                    "Sheet(grid: ({}, {}), unit: 16.0, origin: {origin}, frames: [\"a\", \"b\"], clips: {{\"walk\": Clip(frames: [\"a\", \"b\"], fps: 8.0)}})\n",
                    grid.0, grid.1
                ),
            )
        } else {
            (
                1,
                format!(
                    "Sheet(grid: ({}, {}), unit: 16.0, origin: {origin}, frames: [\"idle\"])\n",
                    grid.0, grid.1
                ),
            )
        };
        game.write_sheet(&name, grid, cols, &ron, (i + 1) as u8);
    }
}

#[test]
fn catalog_matches_pre_grouping_names_and_stays_unchanged_on_image_edit() {
    let game = ScratchGame::new("catalog");
    populate_24_sheets(&game);
    let before = game.write_catalog();
    for i in 0..24 {
        let upper = format!("S{i:02}");
        let lower = format!("s{i:02}");
        assert!(
            before.contains(&format!(
                "pub const {upper}: ::thrum::TilesAsset = ::thrum::TilesAsset::new(\"{lower}\");"
            )),
            "missing TilesAsset for {lower}"
        );
        if i % 6 == 5 {
            assert!(
                before.contains(&format!(
                    "pub const BRICK: ::thrum::TileAsset = ::thrum::TileAsset::new(\"{lower}/brick\");"
                )),
                "missing TileAsset for {lower}"
            );
        } else if i % 4 == 1 {
            assert!(
                before.contains(&format!(
                    "pub const WALK: ::thrum::ClipAsset = ::thrum::ClipAsset::new(\"{lower}/walk\");"
                )),
                "missing ClipAsset for {lower}"
            );
        } else {
            assert!(
                before.contains(&format!(
                    "pub const IDLE: ::thrum::SpriteAsset = ::thrum::SpriteAsset::new(\"{lower}/idle\");"
                )),
                "missing SpriteAsset for {lower}"
            );
        }
    }

    // Editing one sheet's PNG leaves the generated catalog byte-for-byte identical.
    let png = game.0.join("assets/s00/s00.png");
    let mut img = image::open(&png).expect("open s00.png").into_rgba8();
    img.put_pixel(2, 2, Rgba([1, 2, 3, 255]));
    img.save(&png).expect("save s00.png");
    let after = thrum_cli::asset_catalog(&game.0.join("assets")).expect("catalog after edit");
    assert_eq!(before, after);
}

#[test]
fn over_slot_limit_refuses_check_run_shot_and_export_with_same_message() {
    let game = ScratchGame::new("over-limit");
    // 8 sheets with 8 distinct units -> 8 products > 7 scene slots.
    for i in 0..8 {
        let name = format!("s{i:02}");
        let unit = 10 + i;
        let kind = if i < 6 { "Pixel" } else { "Smooth" };
        let ron =
            format!("Sheet(grid: (16, 16), unit: {unit}.0, kind: {kind}, frames: [\"idle\"])\n");
        game.write_sheet(&name, (16, 16), 1, &ron, (i + 1) as u8);
    }
    game.write_catalog();
    game.generate_lockfile();

    let (ok, _, check_err) = game.run_thrum(&["--check"]);
    assert!(!ok, "thrum check must refuse 8 slots");
    assert!(check_err.contains("T0618"), "missing T0618: {check_err}");
    assert!(
        check_err.contains("8 of 7"),
        "missing count against slots: {check_err}"
    );
    for i in 0..8 {
        let name = format!("s{i:02}");
        let unit = format!("unit {}", 10 + i);
        let kind = if i < 6 { "pixel" } else { "smooth" };
        assert!(
            check_err.contains(&name),
            "missing sheet {name}: {check_err}"
        );
        assert!(check_err.contains(&unit), "missing {unit}: {check_err}");
        assert!(check_err.contains(kind), "missing kind {kind}: {check_err}");
    }

    let (ok_json, json_stdout, json_stderr) =
        game.run_thrum(&["--check", "--message-format", "json"]);
    assert!(
        !ok_json,
        "thrum check json must refuse 8 slots: {json_stderr}"
    );
    let parsed: serde_json::Value = serde_json::from_str(&json_stdout).expect("parse refusal json");
    assert_eq!(parsed["code"].as_str(), Some("T0618"));
    assert_eq!(parsed["sheet_slots"]["used"].as_u64(), Some(8));
    assert_eq!(parsed["sheet_slots"]["limit"].as_u64(), Some(7));
    assert_eq!(
        parsed["sheet_slots"]["groups"].as_array().map(Vec::len),
        Some(8)
    );

    // thrum run, thrum shot and thrum export stop before launching with the same message.
    for (label, args) in [
        ("run", &[][..]),
        ("shot", &["--shot", "out.png"][..]),
        ("export", &["export", "--mac"][..]),
    ] {
        let (ok, _, err) = game.run_thrum(args);
        assert!(!ok, "thrum {label} must refuse 8 slots before launch");
        assert_eq!(
            err, check_err,
            "thrum {label} must stop with the same refusal message as thrum check"
        );
    }
}

#[test]
fn check_within_slots_reports_slot_fill_in_text_and_json() {
    let game = ScratchGame::new("within-limit");
    populate_24_sheets(&game);
    game.write_catalog();
    game.generate_lockfile();

    let (ok, stdout, stderr) = game.run_thrum(&["--check"]);
    assert!(
        ok,
        "thrum check text failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("1 of 7 scene slots"),
        "expected slot summary in text output: {stdout}"
    );

    let (ok_json, json_stdout, json_stderr) =
        game.run_thrum(&["--check", "--message-format", "json"]);
    assert!(
        ok_json,
        "thrum check json failed:\nstdout: {json_stdout}\nstderr: {json_stderr}"
    );
    let parsed: serde_json::Value = serde_json::from_str(&json_stdout).expect("parse check json");
    assert_eq!(parsed["success"].as_bool(), Some(true));
    assert_eq!(parsed["sheet_slots"]["used"].as_u64(), Some(1));
    assert_eq!(parsed["sheet_slots"]["limit"].as_u64(), Some(7));
    let groups = parsed["sheet_slots"]["groups"]
        .as_array()
        .expect("groups array");
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["kind"].as_str(), Some("pixel"));
    assert_eq!(groups[0]["unit"].as_f64(), Some(16.0));
    assert_eq!(groups[0]["sheets"].as_array().map(Vec::len), Some(24));
}
