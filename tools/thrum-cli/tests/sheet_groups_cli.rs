//! CLI tests for SDK sprite-sheet grouping and scene-slot reporting (GAME-SDK WP100).

use std::{fs, path::Path, process::Command};

use image::{Rgba, RgbaImage};

use super::version_match::Scratch;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const REVISION: &str = env!("THRUM_TOOL_REVISION");

struct ScratchGame(Scratch);

impl ScratchGame {
    fn new(_tag: &str) -> Self {
        let scratch = Scratch::new(VERSION, REVISION);
        // Remove the template ship sheet so each test controls its exact sheet set.
        drop(fs::remove_dir_all(scratch.0.join("assets/ship")));
        fs::write(scratch.0.join("src/lib.rs"), "mod art;\nmod rules {}\n")
            .expect("write src/lib.rs");
        Self(scratch)
    }

    fn write_sheet(&self, name: &str, grid: (u32, u32), cols: u32, ron: &str, seed: u8) {
        let folder = self.0.0.join("assets").join(name);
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
        let catalog = thrum_cli::asset_catalog(&self.0.0.join("assets")).expect("build catalog");
        fs::write(self.0.0.join("src/art.rs"), &catalog).expect("write src/art.rs");
        catalog
    }

    fn run_thrum(&self, args: &[&str]) -> (bool, String, String) {
        let root = &self.0.0;
        let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bin");
        let output = Command::new(env!("CARGO_BIN_EXE_thrum"))
            .args(args)
            .current_dir(root)
            .env("THRUM_FIXTURE", root)
            .env("THRUM_COUNT_CARGO", "1")
            .env("THRUM_HOME", root.join("thrum-home"))
            .env("PATH", &bin)
            .env("RUSTC", bin.join("rustc"))
            .output()
            .expect("run thrum");
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.success(), stdout, stderr)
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
        game.write_sheet(
            &name,
            grid,
            cols,
            &ron,
            u8::try_from(i + 1).expect("24 seeds fit u8"),
        );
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
    let png = game.0.0.join("assets/s00/s00.png");
    let mut img = image::open(&png).expect("open s00.png").into_rgba8();
    img.put_pixel(2, 2, Rgba([1, 2, 3, 255]));
    img.save(&png).expect("save s00.png");
    let after = thrum_cli::asset_catalog(&game.0.0.join("assets")).expect("catalog after edit");
    assert_eq!(before, after);
}

#[test]
fn over_slot_limit_refuses_check_run_shot_and_export_with_same_message() {
    let game = ScratchGame::new("over-limit");
    // 8 sheets with 8 distinct units -> 8 products > 7 scene slots.
    for i in 0_u8..8 {
        let name = format!("s{i:02}");
        let unit = 10 + i;
        let kind = if i < 6 { "Pixel" } else { "Smooth" };
        let ron =
            format!("Sheet(grid: (16, 16), unit: {unit}.0, kind: {kind}, frames: [\"idle\"])\n");
        game.write_sheet(&name, (16, 16), 1, &ron, i + 1);
    }
    game.write_catalog();

    let (ok, _, check_err) = game.run_thrum(&["check"]);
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
        game.run_thrum(&["check", "--message-format", "json"]);
    assert!(
        !ok_json,
        "thrum check json must refuse 8 slots: {json_stderr}"
    );
    let parsed: serde_json::Value = serde_json::from_str(&json_stdout).expect("parse refusal json");
    assert_eq!(parsed["error_code"].as_str(), Some("T0618"));
    assert_eq!(parsed["sheet_slots"]["used"].as_u64(), Some(8));
    assert_eq!(parsed["sheet_slots"]["limit"].as_u64(), Some(7));
    assert_eq!(
        parsed["sheet_slots"]["groups"].as_array().map(Vec::len),
        Some(8)
    );

    // thrum run, thrum shot and thrum export stop before launching with the same message.
    for (label, args) in [
        ("run", &["run"][..]),
        ("shot", &["shot", "out.png"][..]),
        ("export", &["export", "--mac"][..]),
    ] {
        let (ok, _, err) = game.run_thrum(args);
        assert!(!ok, "thrum {label} must refuse 8 slots before launch");
        assert!(
            !game.0.0.join("started-build").exists(),
            "thrum {label} started a build despite over-limit refusal"
        );
        assert_eq!(
            err, check_err,
            "thrum {label} must stop with the same refusal message as thrum check"
        );
    }
}

#[test]
fn check_within_slots_reports_slot_fill_in_text_and_json() {
    let game = ScratchGame::new("within-limit");
    fs::write(game.0.0.join("use-test-host"), b"1").expect("enable test host fixture");
    populate_24_sheets(&game);
    game.write_catalog();

    let (ok, stdout, stderr) = game.run_thrum(&["check"]);
    assert!(
        ok,
        "thrum check text failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("1 of 7 scene slots"),
        "expected slot summary in text output: {stdout}"
    );

    let (ok_json, json_stdout, json_stderr) =
        game.run_thrum(&["check", "--message-format", "json"]);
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
